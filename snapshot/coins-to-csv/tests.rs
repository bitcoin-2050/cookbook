use std::io::Write;

use super::*;

const SNAPSHOT: &[u8] = include_bytes!("../../sample/utxo.dat");

fn table_above(smallest_sats: u64) -> Vec<String> {
    let mut table = Vec::new();
    write_table(SNAPSHOT, smallest_sats, &mut table).unwrap();
    String::from_utf8(table).unwrap().lines().map(str::to_owned).collect()
}

fn field(row: &str, position: usize) -> &str {
    row.split(',').nth(position).unwrap()
}

/// Writes nothing: whoever read us is gone.
struct Closed;

impl Write for Closed {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::ErrorKind::BrokenPipe.into())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A coin that the recipe `is-it-spent` shows too.
#[test]
fn passing_a_coin_has_its_row() {
    let expected = "22ca7ea347ee7ec0707a3c44ce5b247b75ab50e0a77f6acb705e69eae182d9bd,0,114,no,0.50000000,bcrt1";
    let rows = table_above(0);
    assert_eq!(rows.iter().filter(|row| row.starts_with(expected)).count(), 1);
}

#[test]
fn breaking_a_file_cut_short_is_an_error_with_its_place() {
    let cut = &SNAPSHOT[..SNAPSHOT.len() - 1];
    let error = write_table(cut, 0, &mut Vec::new()).unwrap_err().to_string();
    assert_eq!(error, "snapshot, byte 8961: it ends inside a value");
    let error = write_table(SNAPSHOT, 0, &mut Closed).unwrap_err();
    let error = error.downcast_ref::<io::Error>().unwrap();
    assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
}

#[test]
fn neutral_every_row_has_the_fields_of_the_titles() {
    let table = table_above(0);
    assert!(table.len() > 1, "titles alone");
    for row in table {
        assert_eq!(row.matches(',').count(), 5, "{row}");
    }
}

#[test]
fn inverse_the_amounts_add_up_to_what_the_node_counts() {
    let amounts = table_above(0).into_iter().skip(1);
    let sats: i64 = amounts.map(|row| field(&row, 4).parse::<SerializedAmount>().unwrap().0).sum();
    let counted = format!("\"total_amount\": {},", SerializedAmount(sats).to_decimal());
    assert!(include_str!("../../sample/coins.json").contains(&counted), "{counted}");
}

#[test]
fn derived_the_smallest_amount_is_kept_and_those_below_are_not() {
    let half_a_coin = 50_000_000;
    let (at, above) = (table_above(half_a_coin), table_above(half_a_coin + 1));
    assert!(at.len() > above.len());
    assert!(at.iter().skip(1).any(|row| field(row, 4) == "0.50000000"));
    assert!(above.iter().skip(1).all(|row| field(row, 4) != "0.50000000"));
}
