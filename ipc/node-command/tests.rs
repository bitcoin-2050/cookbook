use std::time::Instant;

use serde_json::{Value, json};

use super::*;
use fake_node::{FakeNode, connect};

#[path = "../fake-node.rs"]
mod fake_node;

/// What a node gives, as it writes it: small amounts, and its fields in its own order.
const BALANCES: &str = r#"{"result":{"mine":{"trusted":0.00000100,"total":150.00000000},"empty":{},
    "list":[ ],"names":["a, \"b\": {c}","\\"],"last":true},"error":null,"id":1}"#;

/// A wallet whose name has quotes, with what ends a line between them.
const WALLETS: &str = r#"{"result":["my \"big, old\" wallet: {1}"],"error":null,"id":1}"#;

/// The answer of a node that knows four commands, with the address and the request that it received.
fn answer_to(words: &[&str]) -> (Result<String, String>, (String, Value)) {
    let node = FakeNode::changed(|node| {
        node.commands = vec![
            ("getblockcount", r#"{"result":113,"error":null,"id":1}"#.to_owned()),
            ("getbestblockhash", r#"{"result":"00ab","error":null,"id":1}"#.to_owned()),
            ("getbalances", BALANCES.to_owned()),
            ("listwallets", WALLETS.to_owned()),
        ];
    });
    let commands = connect(&node).make_rpc().unwrap();
    let answer = Command::read(words).unwrap().give_to(&commands);
    let (address, request) = node.commanded.lock().unwrap().pop().unwrap();
    let answer = answer.map_err(|error| error.to_string());
    (answer, (address, serde_json::from_str(&request).unwrap()))
}

#[test]
fn passing_the_answer_is_shown_as_a_script_wants_it() {
    assert_eq!(answer_to(&["getblockcount"]).0, Ok("113".to_owned()));
    assert_eq!(answer_to(&["getbestblockhash"]).0, Ok("00ab".to_owned()));
}

#[test]
fn breaking_what_the_node_refuses_ends_with_its_words() {
    let (answer, _) = answer_to(&["getblokcount"]);
    assert_eq!(answer, Err("the node refuses: Method not found".to_owned()));
    let error = Command::read(&["-wallet=savings"]).unwrap_err();
    assert_eq!(error, "give a command, such as getblockcount");
}

#[test]
fn neutral_without_a_wallet_the_node_is_asked_at_its_first_address() {
    let address = |words: &[&str]| answer_to(words).1.0;
    assert_eq!(address(&["getblockcount"]), "/");
    assert_eq!(address(&["-wallet=savings", "getblockcount"]), "/wallet/savings");
    assert_eq!(address(&["-wallet=a%41 é/", "getblockcount"]), "/wallet/a%2541%20%C3%A9%2F");
}

#[test]
fn neutral_a_name_with_quotes_stays_on_its_line() {
    let shown = answer_to(&["listwallets"]).0.unwrap();
    let expected = r#"[
  "my \"big, old\" wallet: {1}"
]"#;
    assert_eq!(shown, expected);
}

#[test]
fn inverse_the_arguments_arrive_as_they_were_meant() {
    let words = ["getblockcount", "6", "true", "bcrt1qaddress", r#"["a", 0.5]"#, "00ab", "-1"];
    let (_, (_, request)) = answer_to(&words);
    assert_eq!(request["params"], json!([6, true, "bcrt1qaddress", ["a", 0.5], "00ab", -1]));
}

/// An amount read as a number would come out as `1e-6`, and a script would take it for something else.
#[test]
fn derived_a_long_answer_is_on_several_lines_digit_for_digit() {
    let shown = answer_to(&["getbalances"]).0.unwrap();
    let expected = r#"{
  "mine": {
    "trusted": 0.00000100,
    "total": 150.00000000
  },
  "empty": {},
  "list": [],
  "names": [
    "a, \"b\": {c}",
    "\\"
  ],
  "last": true
}"#;
    assert_eq!(shown, expected);
}

/// A node that wants a text for the label, as a true one says it, and takes the command once it has one.
#[test]
fn passing_a_label_that_looks_like_a_number_is_sent_again_as_text() {
    let refusal = r#"{"result":null,"error":{"code":-3,"message":"Wrong type passed:\n{\n    \"Position 2 (label)\": \"JSON value of type number is not of expected type string\"\n}"},"id":1}"#;
    let node = FakeNode::changed(|node| {
        node.commands = vec![
            // The first of these that the request holds gives the answer.
            ("2026.50", r#"{"result":null,"error":null,"id":1}"#.to_owned()),
            ("setlabel", refusal.to_owned()),
        ];
    });
    let commands = connect(&node).make_rpc().unwrap();
    let command = Command::read(&["setlabel", "6", "2026.50"]).unwrap();
    assert_eq!(command.give_to(&commands).unwrap(), "null");
    let commanded = node.commanded.lock().unwrap();
    let sent = commanded.iter().map(|(_, request)| serde_json::from_str(request).unwrap());
    let sent: Vec<Value> = sent.map(|request: Value| request["params"].clone()).collect();
    assert_eq!(sent, [json!([6, 2026.50]), json!([6, "2026.50"])]);
}

/// Another refusal is told as it is: a command that was done once is never sent twice.
#[test]
fn breaking_any_other_refusal_is_not_asked_again() {
    let refusal = r#"{"error":{"code":-8,"message":"Block height out of range"}}"#;
    let node = FakeNode::changed(|node| {
        node.commands = vec![("getblockhash", refusal.to_owned())];
    });
    let commands = connect(&node).make_rpc().unwrap();
    let command = Command::read(&["getblockhash", "9"]).unwrap();
    let refused = command.give_to(&commands).unwrap_err().to_string();
    assert_eq!(refused, "the node refuses: Block height out of range");
    assert_eq!(node.commanded.lock().unwrap().len(), 1);
}

/// A node that is frozen takes the call, and never answers.
#[test]
fn breaking_a_node_that_is_frozen_is_told_soon() {
    // A path to a socket takes 104 bytes at most.
    let socket = std::path::PathBuf::from(format!("/tmp/frozen-{}", std::process::id()));
    let _frozen = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    let started = Instant::now();
    let refused = ask(&socket.to_string_lossy(), &["getblockcount"]).unwrap_err().to_string();
    std::fs::remove_file(&socket).unwrap();
    assert!(refused.starts_with(&format!("{}: ", socket.display())), "{refused}");
    assert!(started.elapsed() < 2 * PATIENCE_FOR_A_HELLO);
}
