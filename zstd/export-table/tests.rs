use bitcoin2050_zstd::stream::{decode_all, encode_all, refusal_of};
use bitcoin2050_zstd::{CompressionLevel, DecodeError};

use super::*;
use test_folder::{TestFolder, refusal};

#[path = "../shared/test_folder.rs"]
mod test_folder;

fn table(rows: u64) -> Vec<u8> {
    export((0..rows).map(order_from_the_database), Vec::new()).unwrap()
}

fn packed(text: &str) -> Vec<u8> {
    encode_all(text.as_bytes(), CompressionLevel::DEFAULT).unwrap()
}

#[test]
fn passing_every_row_is_counted_and_added() {
    let expected: u64 = (0..50_000).map(|number| order_from_the_database(number).cents).sum();
    assert_eq!(total(table(50_000).as_slice()).unwrap(), (50_000, expected));
}

#[test]
fn breaking_a_missing_end_and_a_wrong_row_are_told() {
    let mut cut = table(50_000);
    cut.truncate(cut.len() / 2);
    let error = total(cut.as_slice()).unwrap_err();
    assert!(matches!(refusal_of(&error), Some(DecodeError::Truncated { .. })), "{error}");

    let wrong = packed("order,city,cents\n1,Lyon,250\n2,Lyon,free\n");
    assert_eq!(refusal(total(wrong.as_slice())), "row 2 is not an order");
    let other = packed("name,age\n");
    assert_eq!(refusal(total(other.as_slice())), "this is not a table of orders");
}

/// What a customer writes in a form ends up in the spreadsheet of the accountant.
#[test]
fn breaking_a_city_chosen_by_a_stranger_stays_in_its_cell() {
    let cities = ["Paris, France", "the \"old\" town", "two\nlines", "=HYPERLINK(\"http://x\")"];
    let orders = cities.map(|city| Order { number: 1, city: city.to_owned(), cents: 250 });
    let file = export(orders, Vec::new()).unwrap();
    let text = String::from_utf8(decode_all(file.as_slice()).unwrap()).unwrap();
    let rows: Vec<&str> = text.lines().skip(1).collect();
    assert_eq!(
        rows,
        [
            "1,\"Paris, France\",250",
            "1,\"the \"\"old\"\" town\",250",
            "1,\"two lines\",250",
            "1,\"'=HYPERLINK(\"\"http://x\"\")\",250",
        ]
    );
    assert_eq!(total(file.as_slice()).unwrap(), (4, 1_000));
}

#[test]
fn neutral_an_empty_table_is_whole() {
    assert_eq!(total(table(0).as_slice()).unwrap(), (0, 0));
}

#[test]
fn inverse_the_rows_read_are_the_rows_written() {
    let text = decode_all(table(3).as_slice()).unwrap();
    let expected: String = (0..3)
        .map(order_from_the_database)
        .map(|order| format!("{},{},{}\n", order.number, order.city, order.cents))
        .collect();
    assert_eq!(String::from_utf8(text).unwrap(), format!("order,city,cents\n{expected}"));
}

#[test]
fn derived_an_export_that_fails_leaves_no_file() {
    let folder = TestFolder::new("table-derived");
    let path = folder.join("orders.csv.zst");
    let stopped = |number| {
        assert!(number < 10, "the database is gone");
        order_from_the_database(number)
    };
    let file = NewFile::create(&path).unwrap();
    let failed = std::panic::catch_unwind(|| export((0..20).map(stopped), file).map(|_| ()));
    assert!(failed.is_err());
    assert!(folder.names().is_empty());
}
