//! A shop that watches the chain does so day and night: nobody has to look at what it prints.

use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::process::{Command, Stdio};

#[path = "../../zstd/shared/test_folder.rs"]
mod test_folder;
use test_folder::{TestFolder, nobody_reads};

/// Its first line had no reader any more, and it ended with a 0: no payment was seen from then on, and nothing told it.
#[test]
fn passing_a_shop_goes_on_watching_when_nobody_reads_it() {
    let folder = TestFolder::new("shop-alone");
    let order = "order-17 bcrt1qjy4eldg62rj0sdh42sykakh0hw9u06wcdycesa 1.75\n";
    folder.write("orders", order.as_bytes());
    let nobody = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
    let mut watch = Command::new(env!("CARGO_BIN_EXE_shop-watch"));
    watch.args(["watch", &nobody, "regtest"]).arg(&*folder);
    let mut watch = watch.stdout(nobody_reads()).stderr(Stdio::piped()).spawn().unwrap();
    let mut said = String::new();
    BufReader::new(watch.stderr.take().unwrap()).read_line(&mut said).unwrap();
    let ended = watch.try_wait().unwrap();
    watch.kill().unwrap();
    watch.wait().unwrap();
    assert!(said.starts_with(&nobody), "it calls, and says that nobody answers: {said:?}");
    assert_eq!(ended, None, "it calls again");
}
