use super::*;

const MODULE_START: &[u8] = b"\0asm\x01\0\0\0";
const IMPORT_SECTION: u8 = 2;
const EXPORT_SECTION: u8 = 7;

/// A module of one section, whose size takes the shortest form.
fn module(section: u8, content: &[u8]) -> Vec<u8> {
    let size = u8::try_from(content.len()).unwrap();
    assert!(size < 128);
    [MODULE_START, &[section, size], content].concat()
}

fn refusal(module: &[u8]) -> String {
    describe(module).unwrap_err().to_string()
}

#[test]
fn passing_what_the_example_needs_and_offers_is_said() {
    assert_eq!(
        describe(EXAMPLE).unwrap(),
        [
            "needs function \"log\" from \"env\"",
            "needs function \"path_open\" from \"wasi_snapshot_preview1\"",
            "needs memory \"memory\" from \"env\"",
            "offers function \"run\"",
        ]
    );
}

#[test]
fn breaking_other_files_and_cut_modules_are_refused() {
    assert_eq!(refusal(b"day,orders\n"), "this is not a WebAssembly module");
    assert_eq!(refusal(b""), "this is not a WebAssembly module");
    let component = refusal(b"\0asm\x0d\0\x01\0");
    assert_eq!(component, "this is a component, a box with modules inside: take them out first");
    assert_eq!(refusal(&EXAMPLE[..EXAMPLE.len() - 1]), "stream \"module\": 8 bytes needed, 7 left");
    assert_eq!(
        refusal(&module(EXPORT_SECTION, b"\x01\x01a\x09\x00")),
        "it holds something of an unknown kind, 9"
    );
    // A list that announces four billion things and holds none.
    let liar = module(IMPORT_SECTION, b"\xff\xff\xff\xff\x0f");
    assert_eq!(refusal(&liar), "stream \"section\": a number ends early");
}

#[test]
fn neutral_what_is_neither_asked_nor_offered_is_passed_over() {
    assert_eq!(describe(MODULE_START).unwrap(), [""; 0]);
    assert_eq!(describe(&module(0, b"\x04name anything")).unwrap(), [""; 0]);
}

/// The same size, in one byte or in five: the same module.
#[test]
fn inverse_a_short_size_and_a_padded_one_are_read_the_same() {
    let content = b"\x01\x03run\x00\x02";
    let padded = [MODULE_START, b"\x07\x87\x80\x80\x80\x00".as_slice(), content].concat();
    let short = module(EXPORT_SECTION, content);
    assert_eq!(describe(&short).unwrap(), ["offers function \"run\""]);
    assert_eq!(describe(&padded).unwrap(), describe(&short).unwrap());
}

/// Every kind of thing that a module may ask for, one after the other: a wrong size for one would spoil the next.
#[test]
fn derived_every_kind_of_import_is_read_to_its_end() {
    let content = [
        &b"\x0a"[..],
        b"\x01m\x01a\x01\x70\x01\x01\x02", // a table, with its two limits
        b"\x01m\x01b\x02\x00\x01",         // a memory, without the largest
        b"\x01m\x01c\x02\x03\x01\x02",     // one that threads share
        b"\x01m\x01d\x03\x7f\x00",         // a global
        b"\x01m\x01e\x04\x00\x00",         // a tag
        b"\x01m\x01f\x04\x00\x80\x01",     // a tag whose type is number 128
        b"\x01m\x01g\x01\x63\x80\x01\x00\x01", // a table of references to type 128
        b"\x01m\x01h\x03\x64\x05\x01",     // a global that refers to type 5
        b"\x01m\x01i\x03\x63\xf0\xff\xff\xff\x7f\x01", // one that refers to any function, type -16 on five bytes
        b"\x01m\x01j\x00\x05",                         // a function
    ];
    let lines = describe(&module(IMPORT_SECTION, &content.concat())).unwrap();
    let kinds: Vec<&str> = lines.iter().map(|line| line.split(' ').nth(1).unwrap()).collect();
    assert_eq!(
        kinds,
        [
            "table", "memory", "memory", "global", "tag", "tag", "table", "global", "global",
            "function"
        ]
    );
}

#[test]
fn passing_a_module_that_asks_for_nothing_says_so() {
    let offers = module(EXPORT_SECTION, b"\x01\x03run\x00\x02");
    for (module, expected) in [
        (MODULE_START.to_vec(), vec!["needs nothing"]),
        (offers, vec!["needs nothing", "offers function \"run\""]),
    ] {
        assert_eq!(with_its_needs(describe(&module).unwrap()), expected);
    }
    let example = describe(EXAMPLE).unwrap();
    assert_eq!(with_its_needs(example.clone()), example);
}

/// A module may name a function that runs when it is loaded, before anybody calls anything.
#[test]
fn breaking_a_function_that_runs_by_itself_is_told() {
    let start = b"\x82\x80\x00"; // the number 2, longer than it needs, as compilers write it
    assert_eq!(
        describe(&module(8, start)).unwrap(),
        ["runs its function 2 as soon as it is loaded"]
    );
    assert_eq!(refusal(&module(8, b"")), "stream \"section\": a number ends early");
}
