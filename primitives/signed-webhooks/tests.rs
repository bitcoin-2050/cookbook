use std::io::{self, BufRead, BufReader};
use std::net::{Shutdown, TcpStream};
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_primitives::{HmacSha256, hex};
use server::MAX_BODY_BYTES;
use webhooks::{Refusal, TOLERANCE_SECONDS};

use super::*;

#[cfg(unix)]
#[path = "../../zstd/shared/starting.rs"]
mod starting;

/// The example of Standard Webhooks: its secret, its message, and the signature that every library gives.
const SECRET: &str = "whsec_MfKQ9r8GKYqrTwjUPD8ILPZIo2LaLaSw";
const OTHER_SECRET: &str = "whsec_AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=";
const ID: &str = "msg_p5jXN8AQM9LWM0D4loKWxJek";
const TIME: u64 = 1_614_265_330;
const BODY: &[u8] = br#"{"test": 2432232314}"#;
const SIGNATURE: &str = "v1,g0hM9SsE+OTPJTGt/tmIKtSyZlE3uFJELVlNIOLJ1OE=";

fn secrets(text: &str) -> Secrets {
    Secrets::from_text(text).unwrap()
}

fn signed() -> Headers {
    secrets(SECRET).sign(ID, BODY, TIME)
}

/// A server that listens, with a folder of its own, removed at the end.
struct Shop {
    folder: PathBuf,
    address: SocketAddr,
}

impl Shop {
    fn new(test: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("signed-webhooks-{}-{test}", std::process::id()));
        let inbox = Inbox::open(&folder).unwrap();
        let receiver = Arc::new(Receiver { secrets: secrets(SECRET), inbox });
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        thread::spawn(move || serve(&listener, &receiver, |_| ()));
        Self { folder, address }
    }

    fn send(&self, headers: &str, body: &[u8]) -> String {
        let mut client = TcpStream::connect(self.address).unwrap();
        let request = format!("POST / HTTP/1.1\r\n{}\r\n\r\n", headers.replace('\n', "\r\n"));
        client.write_all(&[request.as_bytes(), body].concat()).unwrap();
        client.shutdown(Shutdown::Write).unwrap();
        let mut answer = String::new();
        BufReader::new(client).read_line(&mut answer).unwrap();
        answer.trim_end().trim_start_matches("HTTP/1.1 ").to_owned()
    }

    fn kept(&self) -> Vec<Vec<u8>> {
        let files = fs::read_dir(&self.folder).unwrap().map(|entry| entry.unwrap().path());
        let messages = files.filter(|path| path.extension().is_some_and(|end| end == "message"));
        messages.map(|path| fs::read(path).unwrap()).collect()
    }
}

impl Drop for Shop {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// The headers of a message signed now, as `signed-webhooks sign` prints them.
fn headers_of(body: &[u8]) -> String {
    let signed = sign(&secrets(SECRET), body).unwrap();
    format!("{signed}\nContent-Length: {}", body.len())
}

#[test]
fn passing_a_signed_message_is_taken_and_kept() {
    let shop = Shop::new("passing");
    assert_eq!(shop.send(&headers_of(BODY), BODY), "200 taken");
    assert_eq!(shop.kept(), [BODY]);
}

#[test]
fn breaking_a_message_without_the_right_signature_is_refused() {
    let refused = |headers: &Headers, body: &[u8]| secrets(SECRET).check(headers, body, TIME);
    let bare = SIGNATURE.trim_start_matches("v1,");
    let cut = SIGNATURE.trim_end_matches("E=");
    let two = &format!("v1,AAAA {bare}");
    let other = &secrets(OTHER_SECRET).sign(ID, BODY, TIME).signature;
    for signature in ["", "v1,", "v1,zz", "v2,", bare, cut, two, other] {
        let headers = Headers { signature: signature.to_owned(), ..signed() };
        assert_eq!(refused(&headers, BODY), Err(Refusal::WrongSignature), "{signature:?}");
    }
    let another_id = Headers { id: "msg_2".to_owned(), ..signed() };
    let another_time = Headers { time: (TIME + 1).to_string(), ..signed() };
    assert_eq!(refused(&another_id, BODY), Err(Refusal::WrongSignature));
    assert_eq!(refused(&another_time, BODY), Err(Refusal::WrongSignature));
    assert_eq!(refused(&signed(), br#"{"test": 2432232315}"#), Err(Refusal::WrongSignature));

    let shop = Shop::new("breaking");
    let length = format!("Content-Length: {}", BODY.len());
    assert_eq!(shop.send(&length, BODY), "401 the signature is not right");
    assert_eq!(shop.kept(), [b""; 0]);
}

/// Whoever may write in the folder leads what we write over another file of ours.
#[cfg(unix)]
#[test]
fn breaking_a_link_in_the_folder_is_not_followed() {
    use std::os::unix::fs::symlink;
    let shop = Shop::new("link");
    let folder = shop.folder.join("orders");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("letter"), "of ours").unwrap();
    symlink("letter", folder.join("unfinished")).unwrap();
    // A lock that is a link would make a file where somebody else wants one.
    symlink("nowhere", folder.join("inbox.lock")).unwrap();
    let refusal = Inbox::open(&folder).err().unwrap().to_string();
    assert_eq!(refusal, format!("{}: a link is in the place of this file", folder.display()));
    assert!(!folder.join("nowhere").exists());
    fs::remove_file(folder.join("inbox.lock")).unwrap();
    let receiver = Receiver { secrets: secrets(SECRET), inbox: Inbox::open(&folder).unwrap() };
    let headers = secrets(SECRET).sign("msg_1", BODY, now().unwrap());
    assert_eq!(receiver.take(&headers, BODY), "200 taken");
    assert_eq!(fs::read_to_string(folder.join("letter")).unwrap(), "of ours");
    assert_eq!(fs::read(folder.join("id-msg_1.message")).unwrap(), BODY);
}

#[test]
fn breaking_a_message_sent_again_is_done_once() {
    let shop = Shop::new("again");
    let recorded = headers_of(BODY);
    assert_eq!(shop.send(&recorded, BODY), "200 taken");
    assert_eq!(shop.send(&recorded, BODY), "200 here already, nothing is done twice");
    assert_eq!(shop.kept().len(), 1);
}

/// On a disk that takes `Order` and `order` for one name, the second message would be lost, with a `200`. Windows gives `nul` to no file.
#[test]
fn breaking_two_numbers_that_look_alike_are_two_messages() {
    let shop = Shop::new("capitals");
    let ids = ["Order-A", "order-a", "ORDER-A", "nul", "Con"];
    let now = now().unwrap();
    for id in ids {
        let Headers { id, time, signature } = secrets(SECRET).sign(id, BODY, now);
        let headers = format!(
            "{ID_HEADER}: {id}\n{TIME_HEADER}: {time}\n{SIGNATURE_HEADER}: {signature}\nContent-Length: {}",
            BODY.len()
        );
        assert_eq!(shop.send(&headers, BODY), "200 taken", "{id}");
        assert_eq!(shop.send(&headers, BODY), "200 here already, nothing is done twice", "{id}");
    }
    assert_eq!(shop.kept().len(), ids.len());
    assert!(shop.folder.join("id-+Order-+A.message").exists());
}

/// The setting was forgotten on the day of the opening: the door was open to everybody.
#[test]
fn breaking_an_empty_secret_makes_no_message_good() {
    for secret in ["", " ", "\n"] {
        let sealed = |parts: &[&[u8]]| {
            let mut hmac = HmacSha256::new(secret.as_bytes());
            for part in parts {
                hmac.update(part);
            }
            hex::encode(&hmac.finalize())
        };
        let github = format!("sha256={}", sealed(&[BODY]));
        assert!(!is_from_github(secret, &github, BODY), "{secret:?}");
        let stripe = format!("t={TIME},v1={}", sealed(&[format!("{TIME}.").as_bytes(), BODY]));
        assert!(!is_from_stripe(secret, &stripe, BODY, TIME), "{secret:?}");
    }
}

/// The example of the documentation of GitHub.
#[test]
fn derived_the_signature_of_github_is_that_of_its_documentation() {
    let (secret, body) = ("It's a Secret to Everybody", b"Hello, World!");
    let signature = "sha256=757107ea0eb2509fc211221cce984b8a37570b6d7586c22c46f4379c8b043e17";
    assert!(is_from_github(secret, signature, body));
    assert!(!is_from_github(secret, signature, b"Hello, World?"));
    assert!(!is_from_github("another secret", signature, body));
    for wrong in ["", "sha256=", &signature[7..], &signature[..70], "sha256=zz"] {
        assert!(!is_from_github(secret, wrong, body), "{wrong}");
    }
}

/// The signature is that of the `hmac` of Python, over the time, a full stop and the body.
#[test]
fn derived_the_signature_of_stripe_covers_the_time_and_the_body() {
    let secret = "whsec_test_secret";
    let right = "10c96c6fd3f320fcfc264cdc4f476c15060ede8e8a08404cea2ddf3b72544a9c";
    let header = format!("t={TIME},v1={right},v0=00");
    let two = format!("t={TIME},v1={},v1={right}", "00".repeat(32));
    for good in [&header, &two] {
        assert!(is_from_stripe(secret, good, BODY, TIME + TOLERANCE_SECONDS), "{good}");
    }
    assert!(!is_from_stripe(secret, &header, BODY, TIME + TOLERANCE_SECONDS + 1));
    assert!(!is_from_stripe(secret, &header, b"{}", TIME));
    assert!(!is_from_stripe("test_secret", &header, BODY, TIME));
    let new_date = format!("t={},v1={right}", TIME + 1);
    let as_v0 = format!("t={TIME},v0={right}");
    for wrong in ["", "t=", &format!("v1={right}"), &new_date, &as_v0] {
        assert!(!is_from_stripe(secret, wrong, BODY, TIME), "{wrong}");
    }
}

#[test]
fn breaking_a_message_kept_for_later_is_refused() {
    let secrets = secrets(SECRET);
    for now in [TIME - TOLERANCE_SECONDS, TIME, TIME + TOLERANCE_SECONDS] {
        assert_eq!(secrets.check(&signed(), BODY, now), Ok(()));
    }
    for now in [TIME - TOLERANCE_SECONDS - 1, TIME + TOLERANCE_SECONDS + 1, 0, u64::MAX] {
        assert_eq!(secrets.check(&signed(), BODY, now), Err(Refusal::AnotherTime));
    }
}

/// The number of a message becomes the name of a file: one that climbs out of the folder is refused, even from who has the secret.
#[test]
fn breaking_a_number_that_is_no_name_is_refused() {
    let secrets = secrets(SECRET);
    for id in ["", "../../profile", "a.b", "msg 1", &"m".repeat(101)] {
        let headers = secrets.sign(id, BODY, TIME);
        assert_eq!(secrets.check(&headers, BODY, TIME), Err(Refusal::OddId), "{id:?}");
    }
    let words = "the number of a message is 1 to 100 letters, digits, - and _";
    assert_eq!(Refusal::OddId.to_string(), words);
}

/// A letter now and then: it is let go when its time is up, and nobody waits for it.
#[test]
fn breaking_a_slow_client_holds_nobody_and_is_let_go() {
    let shop = Shop::new("slow");
    let mut slow = TcpStream::connect(shop.address).unwrap();
    slow.write_all(b"POST / HTTP/1.1\r\n").unwrap();
    let started = Instant::now();
    assert_eq!(shop.send(&headers_of(BODY), BODY), "200 taken");
    assert!(started.elapsed() < Duration::from_secs(5));

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut slow = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (server_side, _) = listener.accept().unwrap();
    let inbox = Inbox::open(&shop.folder.join("another")).unwrap();
    let receiver = Receiver { secrets: secrets(SECRET), inbox };
    let patience = Duration::from_millis(300);
    let answering = thread::spawn(move || receiver.answer(&server_side, patience));
    while !answering.is_finished() {
        assert!(started.elapsed() < Duration::from_secs(20), "it still waits");
        let _ = slow.write_all(b"X");
        thread::sleep(Duration::from_millis(30));
    }
    let kind = answering.join().unwrap().unwrap_err().kind();
    assert!(matches!(kind, io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock), "{kind}");
}

#[test]
fn breaking_an_address_that_others_can_reach_is_refused() {
    assert!(private("127.0.0.1:8080").is_ok() && private("[::1]:8080").is_ok());
    for open in ["0.0.0.0:8080", "192.168.1.7:8080", "[::]:8080"] {
        let refusal = private(open).unwrap_err();
        assert!(refusal.starts_with(&format!("{open}: anybody on the way")), "{refusal}");
    }
    assert_eq!(private("8080"), Err("8080: give 127.0.0.1:8080".to_owned()));
}

#[test]
fn breaking_two_servers_do_not_share_a_folder() {
    let shop = Shop::new("two-servers");
    let refusal = Inbox::open(&shop.folder).err().unwrap().to_string();
    assert_eq!(refusal, format!("{}: another server has this folder", shop.folder.display()));
}

/// The day that the secret changes, both are good, and the first one signs.
#[test]
fn neutral_two_secrets_are_good_while_one_takes_the_place_of_the_other() {
    let both = secrets(&format!("{OTHER_SECRET}\n\n{SECRET}\n"));
    assert_eq!(both.check(&signed(), BODY, TIME), Ok(()));
    let new = secrets(OTHER_SECRET);
    assert_eq!(new.check(&both.sign(ID, BODY, TIME), BODY, TIME), Ok(()));
    assert_eq!(new.check(&signed(), BODY, TIME), Err(Refusal::WrongSignature));

    let two_signatures = format!("{} {}", new.sign(ID, BODY, TIME).signature, SIGNATURE);
    let headers = Headers { signature: two_signatures, ..signed() };
    assert_eq!(new.check(&headers, BODY, TIME), Ok(()));
    assert_eq!(secrets(SECRET).check(&headers, BODY, TIME), Ok(()));
}

#[test]
fn inverse_a_message_too_long_is_told_so_before_it_is_read() {
    let shop = Shop::new("inverse");
    let headers = format!("Content-Length: {}", MAX_BODY_BYTES + 1);
    assert_eq!(shop.send(&headers, b""), "413 this message is too long");
    assert_eq!(shop.send("Host: shop", b""), "411 the length of the message is missing");
}

/// It sends the whole message before it looks at the answer, as most do.
#[test]
fn breaking_a_client_that_sends_too_much_still_reads_why_it_is_refused() {
    let shop = Shop::new("too-much");
    let body = vec![b'7'; 5 * usize::try_from(MAX_BODY_BYTES).unwrap()];
    assert_eq!(shop.send(&headers_of(&body), &body), "413 this message is too long");
}

/// The line of the sender falls in the middle: its message is good, and nobody tells it that the signature is wrong.
#[test]
fn breaking_a_message_that_was_cut_is_no_wrong_signature() {
    let shop = Shop::new("cut");
    let headers = headers_of(BODY);
    for end in [0, 1, BODY.len() - 1] {
        assert_eq!(shop.send(&headers, &BODY[..end]), "", "{end}");
    }
    let cookie = format!("Cookie: {}\n{headers}", "c".repeat(20_000));
    assert_eq!(shop.send(&cookie, BODY), "431 the headers of this message are too long");
    assert_eq!(shop.kept(), [b""; 0]);
    assert_eq!(shop.send(&headers, BODY), "200 taken");
}

#[test]
fn inverse_a_new_secret_is_read_back_and_a_wrong_one_is_refused() {
    assert!(Secrets::from_text(&new_secret().unwrap()).is_ok());
    let words = "a secret is whsec_, then 32 letters or more";
    let short = &SECRET[..SECRET.len() - 4];
    for wrong in [short, "whsec_", "swordfish", &SECRET.replace('9', "!")] {
        let refusal = Secrets::from_text(wrong).err().unwrap();
        assert_eq!(refusal, format!("line 1: {words}"), "{wrong}");
    }
    assert_eq!(Secrets::from_text("\n").err().unwrap(), "there is no secret");
}

#[test]
fn derived_the_signature_is_that_of_the_specification() {
    assert_eq!(signed().signature, SIGNATURE);
    assert_eq!(secrets(SECRET).check(&signed(), BODY, TIME), Ok(()));
}

#[test]
fn derived_the_thief_of_the_page_gets_nothing() {
    let told = attacks::play().unwrap();
    let answers: Vec<&str> = told.iter().map(|line| &line[34..]).collect();
    assert_eq!(
        answers,
        [
            "200 taken",
            "200 here already, nothing is done twice",
            "401 the signature is not right",
            "401 the signature is not right",
            "401 this message is from another time",
            "401 the signature is not right",
            "200 taken",
        ]
    );
}

/// Another thread starts programs, and each has a copy of our lock for an instant: the folder that we had just closed was said to be that of another server.
#[cfg(unix)]
#[test]
fn neutral_a_folder_that_was_let_go_is_free_while_programs_start() {
    let folder = std::env::temp_dir().join(format!("webhooks-{}-starting", std::process::id()));
    let refusals: Vec<String> = starting::while_programs_start(|| {
        let opened = (0..2_000).map(|_| Inbox::open(&folder));
        opened.filter_map(|inbox| Some(inbox.err()?.to_string())).collect()
    });
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!(refusals, Vec::<String>::new());
}
