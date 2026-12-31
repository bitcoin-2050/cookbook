//! Any command of a Bitcoin node, through its local socket. The answer is the text of the node, digit for digit.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::Write;

use bitcoin2050_ipc::node_client::RpcClient;
use serde_json::value::RawValue;
use serde_json::{Value, json};

/// How the refusal of a node starts when an argument is a number and a text was expected. It has done nothing then.
const WRONG_TYPE: &str = "Wrong type passed:";

#[derive(Debug, PartialEq)]
pub struct Command {
    /// The name of a wallet, for the commands that need one.
    pub wallet: Option<String>,
    pub name: String,
    /// As they were typed.
    pub arguments: Vec<String>,
}

impl Command {
    /// Reads `-wallet=savings getbalance` or `getblockhash 113`.
    pub fn read(words: &[&str]) -> Result<Self, String> {
        let (wallet, words) = match words {
            [first, words @ ..] if first.starts_with("-wallet=") => {
                (first.strip_prefix("-wallet=").map(str::to_owned), words)
            }
            words => (None, words),
        };
        let [name, arguments @ ..] = words else {
            return Err("give a command, such as getblockcount".to_owned());
        };
        let arguments = arguments.iter().map(|word| (*word).to_owned()).collect();
        Ok(Self { wallet, name: (*name).to_owned(), arguments })
    }

    /// Gives it to the node, and shows the answer: text without its quotes, ready for a script, and the rest on several lines.
    pub fn give_to(&self, node: &RpcClient) -> Result<String, Box<dyn Error>> {
        let mut arguments: Vec<Value> = self.arguments.iter().map(|word| argument(word)).collect();
        let answer = match self.ask(node, &arguments)? {
            Err(refusal) if refusal.starts_with(WRONG_TYPE) => {
                // A label or a password may look like a number, `2026`. The node says which: they are sent again as text.
                for place in expected_as_text(&refusal) {
                    if let Some(word) = self.arguments.get(place) {
                        arguments[place] = Value::from(word.as_str());
                    }
                }
                self.ask(node, &arguments)?
            }
            answer => answer,
        };
        Ok(answer.map_err(|reason| format!("the node refuses: {reason}"))?)
    }

    /// The answer, or why the node refuses.
    fn ask(
        &self,
        node: &RpcClient,
        arguments: &[Value],
    ) -> Result<Result<String, String>, Box<dyn Error>> {
        let request = json!({
            "jsonrpc": "2.0", "id": 1, "method": self.name, "params": arguments,
        });
        let address = match &self.wallet {
            Some(wallet) => format!("/wallet/{}", in_an_address(wallet)),
            None => "/".to_owned(),
        };
        let text = node.execute(&request.to_string(), &address, "")?;
        // The parts of the answer stay as text: read as a number, `0.00000100` would become `1e-6`.
        let answer: BTreeMap<String, Box<RawValue>> = serde_json::from_str(&text)?;
        let part = |name: &str| answer.get(name).map_or("null", |part| part.get());
        let refusal: Value = serde_json::from_str(part("error"))?;
        if !refusal.is_null() {
            return Ok(Err(refusal["message"].as_str().unwrap_or("without a reason").to_owned()));
        }
        let result = part("result");
        Ok(Ok(serde_json::from_str(result).unwrap_or_else(|_| on_several_lines(result))))
    }
}

/// The places, from 0, that the node names so: `"Position 2 (label)": "JSON value of type number is not of expected type string"`.
fn expected_as_text(refusal: &str) -> Vec<usize> {
    let lines = refusal.lines().filter(|line| line.contains("is not of expected type string"));
    let places = lines.filter_map(|line| {
        let (number, _) = line.trim_start().strip_prefix("\"Position ")?.split_once(' ')?;
        number.parse::<usize>().ok()?.checked_sub(1)
    });
    places.collect()
}

/// `6`, `true` and `["a"]` are what they look like. The rest is text, without the quotes that a shell would take.
fn argument(word: &str) -> Value {
    serde_json::from_str(word).unwrap_or_else(|_| Value::from(word))
}

/// A wallet may be called `a%41` or `my savings`.
fn in_an_address(name: &str) -> String {
    let mut written = String::new();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            written.push(byte.into());
        } else {
            let _ = write!(written, "%{byte:02X}"); // it never fails for a text
        }
    }
    written
}

/// The same JSON, with a line for each field. Nothing is read, so nothing changes.
fn on_several_lines(json: &str) -> String {
    let (mut shown, mut depth) = (String::new(), 0_usize);
    let (mut is_in_text, mut is_escaped) = (false, false);
    let mut letters = json.chars().peekable();
    let new_line = |shown: &mut String, depth: usize| {
        shown.push('\n');
        shown.push_str(&"  ".repeat(depth));
    };
    while let Some(letter) = letters.next() {
        if is_in_text {
            shown.push(letter);
            is_in_text = letter != '"' || is_escaped;
            is_escaped = letter == '\\' && !is_escaped;
            continue;
        }
        match letter {
            '{' | '[' => {
                shown.push(letter);
                while letters.next_if(|next| next.is_whitespace()).is_some() {}
                if let Some(end) = letters.next_if(|next| matches!(next, '}' | ']')) {
                    shown.push(end);
                } else {
                    depth += 1;
                    new_line(&mut shown, depth);
                }
            }
            '}' | ']' => {
                depth = depth.saturating_sub(1);
                new_line(&mut shown, depth);
                shown.push(letter);
            }
            ',' => {
                shown.push(letter);
                new_line(&mut shown, depth);
            }
            ':' => shown.push_str(": "),
            letter if letter.is_whitespace() => {}
            letter => {
                is_in_text = letter == '"';
                shown.push(letter);
            }
        }
    }
    shown
}
