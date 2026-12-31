//! A lender, a borrower, and those who would harm them. The calls are true ones, on this machine.

use std::error::Error;
use std::fs;
use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;
use std::thread;

use bitcoin2050_block_files::NodeChain;
use bitcoin2050_consensus::ChainParameters;
use bitcoin2050_private_line::{
    Caller, Door, OwnKey, PeopleInFolder, Person, new_key_files, read_person, serve,
};
use bitcoin2050_swiftsync::SpentCoinsMessage;

use crate::checking::{Checked, check};
use crate::lending::{PURPOSE, borrow, lend};

/// What a lender changes in an answer that was true.
type Lie = fn(&mut SpentCoinsMessage);

/// What the borrower reads in each case, a line for each.
pub fn play(
    chain: NodeChain,
    parameters: &ChainParameters,
    hints: &[u8],
) -> Result<Vec<String>, Box<dyn Error>> {
    let folder = std::env::temp_dir().join(format!("lent-coins-{:016x}", getrandom::u64()?));
    fs::create_dir_all(folder.join("borrowers"))?;
    let told = play_in(&folder, chain, parameters, hints);
    fs::remove_dir_all(&folder)?;
    told
}

fn play_in(
    folder: &Path,
    chain: NodeChain,
    parameters: &ChainParameters,
    hints: &[u8],
) -> Result<Vec<String>, Box<dyn Error>> {
    for name in ["lender", "ana", "ben", "stranger"] {
        new_key_files(folder.join(name).display().to_string())?;
    }
    fs::copy(folder.join("ana.public"), folder.join("borrowers/ana.public"))?;
    let secret_of = |name: &str| folder.join(format!("{name}.secret"));
    let person = |name: &str| read_person(folder.join(format!("{name}.public")));

    let chain = Arc::new(chain);
    let people = PeopleInFolder::new(folder.join("borrowers"))?;
    let door = Arc::new(Door::new(PURPOSE, OwnKey::from_file(secret_of("lender"))?, people)?);
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?.to_string();
    let lent = Arc::clone(&chain);
    thread::spawn(move || {
        serve(&listener, &door, move |_, borrower| {
            // Whoever is not let in, or leaves, is no trouble here.
            let _ = borrower.map(|mut borrower| lend(&mut borrower, &lent).map_err(|_| ()));
        })
    });

    let check_as = |name: &str, lender: &Person, lie: Lie| -> Result<Checked, Box<dyn Error>> {
        let mut lender =
            Caller::new(PURPOSE, OwnKey::from_file(secret_of(name))?).call(&address, lender)?;
        let checked = check(&chain, parameters, hints, |request| {
            let mut answer = borrow(&mut lender, request)?;
            lie(&mut answer);
            Ok(answer)
        });
        lender.hang_up()?;
        checked
    };
    let (lender, ben) = (person("lender")?, person("ben")?);
    let cases: [(&str, &str, &Person, Lie); 6] = [
        ("the lender tells the truth", "ana", &lender, |_| ()),
        ("one satoshi more in a coin", "ana", &lender, |answer| {
            answer.coins.iter_mut().take(1).for_each(|coin| coin.coin.amount_sats += 1);
        }),
        ("a coin that is not there", "ana", &lender, |answer| _ = answer.coins.pop()),
        ("the coins of another block", "ana", &lender, |answer| {
            answer.block_hash = bitcoin2050_primitives::BlockHash::default();
        }),
        ("a stranger wants to borrow", "stranger", &lender, |_| ()),
        ("another one answers", "ana", &ben, |_| ()),
    ];
    let mut told = Vec::new();
    for (what, borrower, lender, lie) in cases {
        let verdict = match check_as(borrower, lender, lie) {
            Ok(Checked { blocks, unspent }) => {
                format!("{blocks} blocks are right, {unspent} coins unspent")
            }
            Err(refusal) => refusal.to_string(),
        };
        told.push(format!("{what:<28}{verdict}"));
    }
    Ok(told)
}
