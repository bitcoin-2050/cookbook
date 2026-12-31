//! Questions and answers in JSON over HTTP, as nodes have them.

use std::io::{self, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::http_message::{Message, NotRead, Until, let_them_read};
use crate::node::{Node, Parameters, RpcError, UNKNOWN_METHOD, failure};

/// A transaction as large as a block, in hexadecimal, and what goes around it.
const MAX_REQUEST_BYTES: u64 = 9_000_000;
/// What a client has for its whole question, however slowly it sends.
pub const PATIENCE: Duration = Duration::from_secs(10);
/// The system refuses a call when too many files are open: it goes better a moment later.
const PAUSE_AFTER_A_FAILED_CALL: Duration = Duration::from_millis(100);
pub const NOT_JSON: i32 = -32700;
const NO_QUESTION: i32 = -32600;

const DONE: &str = "200 OK";
const NOTHING_TO_SAY: &str = "204 No Content";

/// Answers for ever, one question after the other: two of them never see the chain in the middle of a change.
pub fn serve(listener: &TcpListener, node: Node, patience: Duration) -> ! {
    let node = Arc::new(Mutex::new(node));
    loop {
        let Ok((connection, _address)) = listener.accept() else {
            thread::sleep(PAUSE_AFTER_A_FAILED_CALL);
            continue;
        };
        let node = Arc::clone(&node);
        // Each client has its thread: a slow one makes nobody wait.
        thread::spawn(move || {
            if let Err(error) = answer(&connection, &node, patience) {
                writeln!(io::stderr(), "a client left: {error}").ok(); // nobody may be there to read it
            }
        });
    }
}

/// Reads one question and answers it.
fn answer(client: &TcpStream, node: &Mutex<Node>, patience: Duration) -> io::Result<()> {
    client.set_write_timeout(Some(PATIENCE))?;
    let mut source = BufReader::new(Until { client, end: Instant::now() + patience });
    let question = match Message::read(&mut source, MAX_REQUEST_BYTES) {
        Ok(message) => message.body,
        Err(NotRead::Gone(error)) => return Err(error),
        Err(NotRead::Refused { status, reason }) => {
            let (_, answer) = in_the_old_form(Err(failure(NOT_JSON, reason)), &Value::Null);
            write_answer(client, status, answer.as_ref())?;
            let_them_read(client, &mut source);
            return Ok(());
        }
    };
    let (status, answer) = answer_to(&question, node);
    write_answer(client, status, answer.as_ref())
}

fn write_answer(mut client: &TcpStream, status: &str, answer: Option<&Value>) -> io::Result<()> {
    let answer = answer.map_or_else(String::new, |answer| format!("{answer}\n"));
    write!(client, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\n")?;
    write!(client, "Content-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len())
}

/// Answers a question, or a list of them, with the status of HTTP. Nothing when nobody waits for an answer.
pub fn answer_to(question: &[u8], node: &Mutex<Node>) -> (&'static str, Option<Value>) {
    let question = match serde_json::from_slice(question) {
        Ok(question) => question,
        Err(error) => return in_the_old_form(Err(failure(NOT_JSON, error)), &Value::Null),
    };
    let Value::Array(questions) = &question else { return answer_one(&question, node) };
    // Each has its own answer in the list, and a mistake in one is not one of the whole.
    let answers: Vec<Value> =
        questions.iter().filter_map(|question| answer_one(question, node).1).collect();
    if answers.is_empty() && !questions.is_empty() {
        return (NOTHING_TO_SAY, None);
    }
    (DONE, Some(json!(answers)))
}

/// In the form of the question: that of JSON-RPC 2.0, or the one before, which many programs still have.
fn answer_one(question: &Value, node: &Mutex<Node>) -> (&'static str, Option<Value>) {
    let outcome = outcome_of(question, node);
    if question["jsonrpc"] != "2.0" {
        return in_the_old_form(outcome, &question["id"]);
    }
    // Without a number, it asks for no answer.
    let Some(id) = question.get("id") else { return (NOTHING_TO_SAY, None) };
    let answer = match outcome {
        Ok(result) => json!({ "jsonrpc": "2.0", "result": result, "id": id }),
        Err(RpcError { code, message }) => {
            json!({ "jsonrpc": "2.0", "error": { "code": code, "message": message }, "id": id })
        }
    };
    (DONE, Some(answer))
}

fn outcome_of(question: &Value, node: &Mutex<Node>) -> Result<Value, RpcError> {
    let method = question["method"].as_str();
    let method = method.ok_or_else(|| failure(NO_QUESTION, "Missing method"))?;
    let parameters = Parameters::of(method, &question["params"])?;
    node.lock().unwrap_or_else(PoisonError::into_inner).answer(method, &parameters)
}

/// The result and the error are both there, one of them empty, and an error is one of HTTP too.
fn in_the_old_form(outcome: Result<Value, RpcError>, id: &Value) -> (&'static str, Option<Value>) {
    let RpcError { code, message } = match outcome {
        Ok(result) => {
            return (DONE, Some(json!({ "result": result, "error": null, "id": id })));
        }
        Err(error) => error,
    };
    let status = match code {
        NO_QUESTION => "400 Bad Request",
        UNKNOWN_METHOD => "404 Not Found",
        _ => "500 Internal Server Error",
    };
    let error = json!({ "code": code, "message": message });
    (status, Some(json!({ "result": null, "error": error, "id": id })))
}
