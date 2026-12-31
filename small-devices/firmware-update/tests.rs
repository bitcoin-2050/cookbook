use bitcoin2050_zstd::DecodeError;

use super::*;
use sealed::Refusal;
use server::sign;

struct Case {
    device: Device,
    newer: Vec<u8>,
    server: Server,
    flash: Flash,
}

impl Case {
    fn new() -> Self {
        let secret_key = secret_key_of(&[1; SEED_BYTES]).unwrap();
        let (older, newer) = two_versions(1);
        let (running, newer) = (numbered(&older, 2), numbered(&newer, 3));
        let mut server = Server::new(release(&running, &newer, HALF_BYTES, &secret_key).unwrap());
        let pairing_key = pairing_key().unwrap();
        server.pair(DEVICE, pairing_key.clone());
        let public_key = secret_key.public_key();
        let device = Device { running, pairing_key, public_key };
        Self { device, newer, server, flash: Flash::erased() }
    }

    fn talk(&mut self) -> End {
        talk(&self.device, &mut self.flash, &mut self.server, &mut Simulated::new(1)).unwrap()
    }
}

impl Flash {
    /// How many blocks are there.
    fn written(&self) -> usize {
        self.marks.iter().map(|mark| usize::from(*mark == 0)).sum()
    }
}

impl Device {
    fn updater<'a>(&'a self, flash: &'a mut Flash) -> Updater<'a, &'a mut Flash> {
        Updater::new(&self.running, flash, self.pairing_key.clone(), self.public_key)
    }
}

/// The messages of the server up to the first blocks, with a radio that loses nothing.
fn first_blocks(updater: &mut Updater<&mut Flash>, server: &mut Server) -> Vec<Vec<u8>> {
    let mut to_say = call(updater).unwrap();
    for _ in 0..2 {
        let answer = server.receive(DEVICE, &to_say).unwrap().remove(0);
        let Next::Say(message) = updater.hear(&answer).unwrap() else { panic!("nothing to say") };
        to_say = message;
    }
    server.receive(DEVICE, &to_say).unwrap()
}

#[test]
fn passing_the_device_starts_after_losses_and_cuts_of_power() {
    let mut case = Case::new();
    let mut cuts = 0;
    let end = loop {
        match case.talk() {
            End::PowerCut => cuts += 1,
            end => break end,
        }
    };
    assert_eq!(end, End::Starts);
    assert!(cuts > 1 && case.flash.spare.starts_with(&case.newer));
}

#[test]
fn breaking_a_changed_or_repeated_block_is_not_written() {
    let mut case = Case::new();
    let mut updater = case.device.updater(&mut case.flash);
    let blocks = first_blocks(&mut updater, &mut case.server);
    let mut changed = blocks[0].clone();
    *changed.last_mut().unwrap() ^= 1;
    let refused = updater.hear(&changed);
    assert!(matches!(refused, Err(NotTaken::Refused(Refusal::WrongSeal))), "{refused:?}");
    assert_eq!(updater.hear(&blocks[0]).unwrap(), Next::Wait);
    let refused = updater.hear(&blocks[0]);
    assert!(matches!(refused, Err(NotTaken::Refused(Refusal::AlreadySeen))), "{refused:?}");
    drop(updater);
    assert_eq!(case.flash.written(), 1);
    assert!(case.flash.spare[BLOCK_BYTES..].iter().all(|byte| *byte == 0xFF));
}

#[test]
fn breaking_only_a_newer_version_of_yours_starts() {
    let case = Case::new();
    let secret_key = secret_key_of(&[1; SEED_BYTES]).unwrap();
    let told = a_stranger_tries(&case.device, &secret_key).unwrap();
    let ends: Vec<&str> = told.iter().map(|line| line.rsplit(": ").next().unwrap()).collect();
    assert_eq!(
        ends,
        [
            "the device calls, and gets no answer",
            "refused, it is not signed by you",
            "refused, it is not newer than the version that runs",
            "refused, it is not signed by you",
        ]
    );
}

#[test]
fn breaking_a_version_that_was_refused_leaves_nothing_behind() {
    let mut case = Case::new();
    let strange = numbered(&two_versions(2).1, 3);
    let their_key = secret_key_of(&[9; SEED_BYTES]).unwrap();
    let mut server =
        Server::new(release(&case.device.running, &strange, HALF_BYTES, &their_key).unwrap());
    server.pair(DEVICE, case.device.pairing_key.clone());
    let mut end = End::PowerCut;
    while end == End::PowerCut {
        end = talk(&case.device, &mut case.flash, &mut server, &mut Simulated::new(1)).unwrap();
    }
    assert_eq!(end, End::Refused("it is not signed by you".to_owned()));
    assert!(case.flash.version.is_none() && case.flash.spare.iter().all(|byte| *byte == 0xFF));
    // The true version 3 has the same number, and takes nothing of the false one.
    while end != End::Starts {
        end = case.talk();
    }
    assert!(case.flash.spare.starts_with(&case.newer));
}

#[test]
fn breaking_a_device_with_another_version_gets_nothing() {
    let mut case = Case::new();
    case.device.running = numbered(&two_versions(3).0, 1);
    let mut updater = case.device.updater(&mut case.flash);
    let message = call(&mut updater).unwrap();
    assert!(case.server.receive(DEVICE, &message).unwrap().is_empty());

    // The number is that of the version, and the program another one: the checksum of the first block tells.
    case.device.running = numbered(&two_versions(3).0, 2);
    let mut updater = case.device.updater(&mut case.flash);
    let blocks = first_blocks(&mut updater, &mut case.server);
    let refused = updater.hear(&blocks[0]);
    assert!(matches!(refused, Err(NotTaken::Damaged(DecodeError::ChecksumMismatch { .. }))));
}

#[test]
fn breaking_a_block_that_the_version_does_not_have_is_not_written() {
    let mut case = Case::new();
    let secret_key = secret_key_of(&[1; SEED_BYTES]).unwrap();
    let mut wrong = release(&case.device.running, &case.newer, HALF_BYTES, &secret_key).unwrap();
    // The length of one block, that you signed by mistake, and the sixth block in the place of the first.
    let mut offer = wrong.offer[..OFFER_BYTES].to_vec();
    offer[4..8].copy_from_slice(&(BLOCK_BYTES as u32).to_be_bytes());
    wrong.offer = sign(&offer, &secret_key).unwrap();
    wrong.blocks.swap(0, 5);
    let mut server = Server::new(wrong);
    server.pair(DEVICE, case.device.pairing_key.clone());
    let mut updater = case.device.updater(&mut case.flash);
    let blocks = first_blocks(&mut updater, &mut server);
    let refused = updater.hear(&blocks[0]);
    assert!(matches!(refused, Err(NotTaken::NotExpected)), "{refused:?}");
    drop(updater);
    assert!(case.flash.spare.iter().all(|byte| *byte == 0xFF));
}

#[test]
fn breaking_a_release_that_is_not_newer_is_not_made() {
    let secret_key = secret_key_of(&[1; SEED_BYTES]).unwrap();
    let error = release(&numbered(b"a", 3), &numbered(b"b", 3), 100, &secret_key).err();
    assert_eq!(error.unwrap().to_string(), "version 3 is not newer than 3");
}

/// Somebody copied the pairing key, and announces a version longer than the half of the flash: the blocks that go over it would erase what is
/// behind, the key of the device for example. Then a version of yours that is too long.
#[test]
fn breaking_a_version_that_does_not_fit_erases_nothing() {
    let mut case = Case::new();
    let secret_key = secret_key_of(&[1; SEED_BYTES]).unwrap();
    let long = numbered(&vec![7; HALF_BYTES], 9);
    let error = release(&case.device.running, &long, HALF_BYTES, &secret_key).err().unwrap();
    let expected = "version 9 has 524292 bytes, and a device has room for 524288";
    assert_eq!(error.to_string(), expected);

    let yours = release(&case.device.running, &long, long.len(), &secret_key).unwrap();
    let mut theirs = yours.offer.clone();
    theirs[OFFER_BYTES..].fill(0);
    let (blocks, length, older_version) = (yours.blocks.clone(), yours.length, 2);
    let theirs = Release { older_version, offer: theirs, blocks, length };
    for (release, reason) in
        [(theirs, "it is not signed by you"), (yours, "it is too long for this device")]
    {
        let mut server = Server::new(release);
        server.pair(DEVICE, case.device.pairing_key.clone());
        let mut end = End::PowerCut;
        while end == End::PowerCut {
            end = talk(&case.device, &mut case.flash, &mut server, &mut Simulated::new(1)).unwrap();
        }
        assert_eq!(end, End::Refused(reason.to_owned()));
        assert!(case.flash.version.is_none() && case.flash.written() == 0);
    }
}

/// They send the true offer, that everybody can record, and blocks of their own behind it.
#[test]
fn breaking_other_blocks_under_a_true_offer_do_not_start() {
    let mut case = Case::new();
    let secret_key = secret_key_of(&[1; SEED_BYTES]).unwrap();
    let mut release = release(&case.device.running, &case.newer, HALF_BYTES, &secret_key).unwrap();
    // As long as the true one, and with its number.
    let mut theirs = case.newer.clone();
    theirs[100_000] ^= 1;
    release.blocks = blocks(&case.device.running, &theirs).unwrap();
    let mut server = Server::new(release);
    server.pair(DEVICE, case.device.pairing_key.clone());
    let end = loop {
        match talk(&case.device, &mut case.flash, &mut server, &mut Simulated::new(1)).unwrap() {
            End::PowerCut => {}
            end => break end,
        }
    };
    assert_eq!(end, End::Refused("the blocks do not give what you signed".to_owned()));
    assert_eq!(case.flash.written(), 0);
    let mut end = End::PowerCut;
    while end == End::PowerCut {
        end = case.talk();
    }
    assert!(end == End::Starts && case.flash.spare.starts_with(&case.newer));
}

#[test]
fn breaking_a_forgotten_device_gets_nothing() {
    let mut case = Case::new();
    case.server.forget(DEVICE);
    assert_eq!(case.talk(), End::NoAnswer);
}

#[test]
fn neutral_the_version_that_runs_is_only_read() {
    let mut case = Case::new();
    let before = case.device.running.clone();
    while case.talk() == End::PowerCut {}
    assert!(case.device.running == before);
}

#[test]
fn inverse_after_a_cut_of_power_only_the_rest_is_asked() {
    let mut case = Case::new();
    assert_eq!(case.talk(), End::PowerCut);
    let written = case.flash.written();
    assert!(written > 10);
    let mut updater = case.device.updater(&mut case.flash);
    let blocks = first_blocks(&mut updater, &mut case.server);
    let Next::Wait = updater.hear(&blocks[0]).unwrap() else { panic!("one block was enough") };
    drop(updater);
    assert_eq!(case.flash.written(), written + 1);
}

/// The computer of the server starts again in the middle. The device asks, hears nothing, and calls: it gets the rest.
#[test]
fn inverse_a_server_that_starts_again_gives_the_rest() {
    let mut case = Case::new();
    let mut updater = case.device.updater(&mut case.flash);
    let blocks = first_blocks(&mut updater, &mut case.server);
    updater.hear(&blocks[0]).unwrap();
    let secret_key = secret_key_of(&[1; SEED_BYTES]).unwrap();
    let release = release(&case.device.running, &case.newer, HALF_BYTES, &secret_key).unwrap();
    let mut restarted = Server::new(release);
    restarted.pair(DEVICE, case.device.pairing_key.clone());
    let Next::Say(asks) = updater.ask_again().unwrap() else { panic!("nothing to ask") };
    let refused = restarted.receive(DEVICE, &asks).unwrap_err();
    assert_eq!(refused.downcast_ref(), Some(&Refusal::WrongSeal));
    let blocks = first_blocks(&mut updater, &mut restarted);
    assert_eq!(updater.hear(&blocks[0]).unwrap(), Next::Wait);
    drop(updater);
    assert_eq!(case.flash.written(), 2);
}

#[test]
fn derived_an_update_is_ten_times_smaller_than_the_version() {
    let case = Case::new();
    let blocks_bytes: usize = blocks(&case.device.running, &case.newer).unwrap().concat().len();
    assert!(blocks_bytes * 10 < case.newer.len(), "{blocks_bytes} of {}", case.newer.len());
    // Without a change, the blocks only say that nothing moved.
    let same = blocks(&case.device.running, &case.device.running).unwrap();
    assert!(same.iter().all(|block| block.len() < 40));
}

/// Over a radio that loses nothing, all that the server says is what `told_of_the_update` counts, and its answer to the call.
#[test]
fn derived_the_size_that_is_told_is_all_that_the_server_says() {
    const ANSWER_BYTES: usize = 32 + ADDED_BYTES;
    let mut case = Case::new();
    let mut updater = case.device.updater(&mut case.flash);
    let mut to_say = call(&mut updater).unwrap();
    let (mut said_by_the_server, mut said_by_the_device) = (0, 0);
    loop {
        said_by_the_device += to_say.len();
        let answers = case.server.receive(DEVICE, &std::mem::take(&mut to_say)).unwrap();
        let mut is_over = false;
        for answer in answers {
            said_by_the_server += answer.len();
            match updater.hear(&answer).unwrap() {
                Next::Say(message) => to_say = message,
                Next::Start => is_over = true,
                Next::Wait => {}
            }
        }
        if is_over {
            break;
        }
    }
    let changes = blocks(&case.device.running, &case.newer).unwrap();
    let told = told_of_the_update(OFFER_BYTES + LONGEST_SIGNATURE_BYTES, &changes);
    let expected = format!("the update: {} bytes in", said_by_the_server - ANSWER_BYTES);
    assert!(told[0].starts_with(&expected), "{told:?} for {said_by_the_server}");
    assert_eq!(told, EXPECTED_OF_A_BOARD[..2]);
    assert!(said_by_the_device < 500, "{said_by_the_device}");
}

#[test]
fn breaking_a_half_that_no_device_has_is_refused_in_words() {
    let folder = std::env::temp_dir().join(format!("firmware-update-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let [program, half] = ["program.bin", "half.bin"].map(|name| folder.join(name));
    std::fs::write(&program, b"twelve bytes").unwrap();
    let (program, half) = (program.to_str().unwrap(), half.to_str().unwrap());
    let fill = |bytes: &str| {
        on_a_board::fill_a_half(program, bytes, "2", half).map_err(|error| error.to_string())
    };
    let too_long = |bytes: &str| Err(format!("{bytes} bytes: a version has 268431360 at most"));
    assert_eq!(fill("99999999999999"), too_long("99999999999999"));
    assert_eq!(fill("268431361"), too_long("268431361"));
    assert_eq!(fill("many"), Err("many: not a number of bytes".to_owned()));
    assert_eq!(fill("3"), Err("a half holds more than four bytes".to_owned()));
    assert_eq!(fill("15"), Err(format!("{program}: 12 bytes do not fit in 15")));
    assert_eq!(fill("16"), Ok(vec![format!("{half}: version 2, 16 bytes")]));
    assert_eq!(std::fs::read(half).unwrap(), b"twelve bytes\0\0\0\x02");
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn derived_a_board_has_the_public_half_of_the_example_key() {
    let secret_key = secret_key_of(&on_a_board::EXAMPLE_SEED).unwrap();
    assert_eq!(include_bytes!("example.public"), &secret_key.public_key().to_bytes());
}

const EXPECTED_OF_A_BOARD: [&str; 7] = [
    "the update: 26411 bytes in 73 messages, sealed",
    "of which 5837 are the offer, with your signature, and 20574 what changed",
    "a stranger offers a program, without the key: the device calls, and gets no answer",
    "the same, by one who copied the pairing key: refused, it is not signed by you",
    "they offer your version 1, that you signed: refused, it is not newer than the version that runs",
    "they say that it is version 9: refused, it is not signed by you",
    "you offer your version 3: the device starts on it",
];

fn board(steps_between_cuts: Option<u32>) -> String {
    board_in_a_thread::board(100, steps_between_cuts, |cable, flash| {
        let running = numbered(&two_versions(1).0, 2);
        let in_place = |start, length| {
            let start = start as usize;
            Box::leak(flash.borrow().bytes[start..start + length].to_vec().into_boxed_slice())
                as &'static [u8]
        };
        let (start, marks_start, length) = (4096 * 2, 4096, 4096 * 98);
        let spare = firmware::SpareHalf { flash, start, length, marks_start, in_place };
        let public_key = PublicKey::from_bytes(firmware::PUBLIC_KEY).unwrap();
        let halves = firmware::Halves { running: &running, spare, public_key, says: "a leak" };
        let random = |bytes: &mut [u8]| getrandom::fill(bytes).unwrap();
        firmware::run(cable, flash, 0, halves, random, || ())
    })
}

/// What the emulators do on the processor of a chip.
#[test]
fn inverse_the_program_of_a_board_says_the_same_as_the_computer() {
    let told = on_a_board::play(&board(None)).unwrap();
    assert_eq!(told, EXPECTED_OF_A_BOARD, "{}", told.join("\n"));
}

/// The places of the nRF52840: the half that does not run, then the marks, then the keys. A version of yours that is one block too long does not
/// reach them, and one that fills the half does not either.
#[test]
fn neutral_a_version_as_long_as_the_flash_leaves_the_keys_alone() {
    use embedded_storage::nor_flash::NorFlash;
    const BLOCKS: usize = 20;
    let secret_key = secret_key_of(&[1; SEED_BYTES]).unwrap();
    let case = Case::new();
    let running = case.device.running.as_slice();
    for (length, fits) in [(BLOCKS * BLOCK_BYTES, true), (BLOCKS * BLOCK_BYTES + 1, false)] {
        let flash = std::cell::RefCell::new(cut_flash::CutFlash::new(BLOCKS + 2));
        let keys_start = (BLOCKS + 1) * BLOCK_BYTES;
        flash.borrow_mut().write(keys_start as u32, case.device.pairing_key.bytes()).unwrap();
        let in_place = |start: u32, length: usize| {
            let start = start as usize;
            &*Box::leak(flash.borrow().bytes[start..start + length].to_vec().into_boxed_slice())
        };
        let marks_start = (BLOCKS * BLOCK_BYTES) as u32;
        let spare = firmware::SpareHalf {
            flash: &flash,
            start: 0,
            length: BLOCKS * BLOCK_BYTES,
            marks_start,
            in_place,
        };
        let newer = numbered(&vec![7; length - 4], 3);
        let mut server = Server::new(release(running, &newer, length, &secret_key).unwrap());
        server.pair(DEVICE, case.device.pairing_key.clone());
        let mut updater =
            Updater::new(running, spare, case.device.pairing_key.clone(), case.device.public_key);
        let mut to_say = updater.call(Random::new(random_bytes().unwrap()).unwrap()).unwrap();
        let mut end = Ok(Next::Wait);
        while !to_say.is_empty() {
            let answers = server.receive(DEVICE, &to_say).unwrap();
            to_say.clear();
            for answer in answers {
                end = updater.hear(&answer);
                if let Ok(Next::Say(message)) = &end {
                    to_say.clone_from(message);
                }
            }
        }
        let is_expected = match end {
            Ok(Next::Start) => fits,
            Err(NotTaken::TooLong) => !fits,
            _ => false,
        };
        assert!(is_expected, "{length} bytes");
        assert!(flash.borrow().bytes[keys_start..].starts_with(case.device.pairing_key.bytes()));
    }
}

/// The power goes while a block is erased, while it is written, while it is marked.
#[test]
fn passing_a_board_whose_power_is_cut_starts_on_the_same_version() {
    let told = on_a_board::play(&board(Some(20_000))).unwrap();
    assert_eq!(told, EXPECTED_OF_A_BOARD, "{}", told.join("\n"));
}
