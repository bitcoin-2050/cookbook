//! An answer that is a list, as the page shows it: written by the side that answers, read by the side that asks.

use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::thread;

use bitcoin2050_ipc::rpc::ExceptionInfo;
use bitcoin2050_ipc::rpc::client::{ClientConnection, ClientError, RemoteCapability};
use bitcoin2050_ipc::rpc::server::{Capability, IncomingCall, ServerSettings, serve_connection};
use bitcoin2050_ipc::schema::{Execution, InterfaceId, Method};
use bitcoin2050_ipc::wire::reader::PointerReader;
use bitcoin2050_ipc::wire::{DataField, PointerField, StructSize, WireError};

const NOTES: InterfaceId = InterfaceId(0xb7c1_04d2_5e88_0101);
const NOTES_OF: Method =
    Method { interface: NOTES, ordinal: 0, name: "notes_of", execution: Execution::OnEventLoop };
/// The same notes back: a question holds a list as an answer does.
const BACK: Method =
    Method { interface: NOTES, ordinal: 1, name: "back", execution: Execution::OnEventLoop };

/// One number, and one thing: the name of somebody, or their notes.
const MESSAGE: StructSize = StructSize::new(1, 1);
const COUNT: DataField<u64> = DataField::<u64>::new(0, 0);
const NAME: PointerField = PointerField::new(0);
const LIST: PointerField = PointerField::new(0);

struct Notebook;

impl Capability for Notebook {
    fn interface(&self) -> InterfaceId {
        NOTES
    }

    fn method(&self, ordinal: u16) -> Option<Method> {
        [NOTES_OF, BACK].into_iter().find(|method| method.ordinal == ordinal)
    }

    fn call(&self, call: &mut IncomingCall<'_>) -> Result<(), ExceptionInfo> {
        if call.method() == BACK {
            let notes = list_in(&call.params().pointer(LIST))?;
            let root = call.results().init_root(MESSAGE)?;
            return Ok(call.results().set_data_list(root, LIST, &notes)?);
        }
        let notes: Vec<Vec<u8>> = match call.params().pointer(NAME).text()? {
            "ana" => vec![b"call Ben".to_vec(), Vec::new(), "le caf\u{e9}".into()],
            "ben" => vec![b"\xff\x00".to_vec()],
            "eve" => Vec::new(),
            // An answer without a list.
            _ => {
                call.results().init_root(MESSAGE)?;
                return Ok(());
            }
        };
        let root = call.results().init_root(MESSAGE)?;
        call.results().set(root, COUNT, notes.len() as u64)?;
        Ok(call.results().set_data_list(root, LIST, &notes)?)
    }
}

/// The items of a list, each as the bytes that it holds.
fn list_in(pointer: &PointerReader<'_>) -> Result<Vec<Vec<u8>>, WireError> {
    let mut items = Vec::new();
    // None when the other side wrote no list. An empty one is a list.
    if let Some(list) = pointer.pointer_list()? {
        for item in (0..list.len()).filter_map(|place| list.get(place)) {
            items.push(item.data()?.unwrap_or_default().to_vec());
        }
    }
    Ok(items)
}

/// What the notebook answers about somebody: how many notes, then the notes.
fn notes_of(service: &RemoteCapability, name: &str) -> Result<(u64, Vec<Vec<u8>>), ClientError> {
    let answer = service.call(NOTES_OF, |params| {
        let root = params.init_root(MESSAGE)?;
        params.set_text(root, NAME, name)
    })?;
    answer.read(|results| Ok((results.get(COUNT), list_in(&results.pointer(LIST))?)))
}

/// A notebook on the other end of a line, and what `work` makes of it.
fn with_a_notebook(work: impl FnOnce(&RemoteCapability)) {
    let (service, caller) = UnixStream::pair().unwrap();
    let settings = ServerSettings::new("notebook");
    let answering = thread::spawn(|| serve_connection(service, Arc::new(Notebook), settings));
    let connection = ClientConnection::over(caller).unwrap();
    let answer = connection.bootstrap().unwrap().wait().unwrap();
    let notebook = answer.content_capability().unwrap().unwrap();
    work(&notebook);
    drop((notebook, answer, connection));
    answering.join().unwrap().unwrap();
}

#[test]
fn passing_a_list_comes_whole_and_in_its_order() {
    with_a_notebook(|notebook| {
        let notes = [&b"call Ben"[..], b"", "le caf\u{e9}".as_bytes()].map(<[u8]>::to_vec);
        assert_eq!(notes_of(notebook, "ana").unwrap(), (3, notes.to_vec()));
    });
}

/// Bytes are not text: a note may hold any of them, a zero included.
#[test]
fn neutral_any_bytes_are_a_note() {
    with_a_notebook(|notebook| {
        assert_eq!(notes_of(notebook, "ben").unwrap(), (1, vec![b"\xff\x00".to_vec()]));
    });
}

#[test]
fn derived_no_list_reads_as_one_with_nothing_in_it() {
    with_a_notebook(|notebook| {
        assert_eq!(notes_of(notebook, "eve").unwrap(), (0, Vec::new()));
        assert_eq!(notes_of(notebook, "somebody else").unwrap(), (0, Vec::new()));
    });
}

/// Read as another kind of thing than it is, a list is an error for whoever asked, and the line goes on.
#[test]
fn breaking_a_list_read_as_a_text_is_an_error_and_the_line_goes_on() {
    with_a_notebook(|notebook| {
        let answer = notebook.call(NOTES_OF, |params| {
            let root = params.init_root(MESSAGE)?;
            params.set_text(root, NAME, "ana")
        });
        let read = answer.unwrap().read(|results| Ok(results.pointer(LIST).text()?.to_owned()));
        assert!(matches!(read, Err(ClientError::Wire(_))), "{read:?}");
        assert_eq!(notes_of(notebook, "ana").unwrap().0, 3);
    });
}

/// There and back, a list is the same.
#[test]
fn inverse_a_list_in_a_question_is_read_as_that_of_an_answer() {
    with_a_notebook(|notebook| {
        let notes: Vec<Vec<u8>> = (0..=255).map(|byte| vec![byte; usize::from(byte)]).collect();
        let answer = notebook.call(BACK, |params| {
            let root = params.init_root(MESSAGE)?;
            params.set_data_list(root, LIST, &notes)
        });
        let read = answer.unwrap().read(|results| list_in(&results.pointer(LIST)));
        assert_eq!(read.unwrap(), notes);
    });
}
