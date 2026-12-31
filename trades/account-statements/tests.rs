use super::clock::seconds_of;
use super::statement::Line;
use super::*;

const YEAR: &str = include_str!("sample/2027.csv");
const TITLES: &str = "date,label,amount,balance\n";

fn packed(table: &str) -> Vec<u8> {
    Statement::read(table).unwrap().pack().unwrap()
}

fn given_back(table: &str) -> String {
    Statement::unpack(&packed(table)).unwrap().to_string()
}

fn refusal(lines: &str) -> String {
    Statement::read(&format!("{TITLES}{lines}")).unwrap_err()
}

/// A folder of our own, that goes away at the end.
struct Folder(std::path::PathBuf);

impl Folder {
    fn new(test: &str) -> Self {
        let name = format!("account-statements-{test}-{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok(); // a test that failed has said why already
    }
}

#[test]
fn passing_a_month_is_shown_with_its_totals() {
    let table = format!(
        "{TITLES}2027-01-31,RENT,-845.00,155.00\n2027-02-01,SALARY,2314.80,2469.80\n\
         2027-02-09,BREAD,-3.05,2466.75\n2027-02-28,BOOKS,-20.00,2446.75\n"
    );
    let statement = Statement::unpack(&packed(&table)).unwrap();
    assert_eq!(statement.opening, 100_000);
    assert_eq!(
        statement.month("2027-02").unwrap(),
        "2027-02-01,SALARY,2314.80,2469.80\n2027-02-09,BREAD,-3.05,2466.75\n\
         2027-02-28,BOOKS,-20.00,2446.75\nin 2314.80, out -23.05, left 2446.75"
    );
    assert_eq!([statement.month("2027-03"), statement.month("2027")], [None, None]);
}

/// An amount that somebody changed, a line that they took out, or one that they put elsewhere.
#[test]
fn breaking_a_table_that_does_not_add_up_is_refused_at_its_line() {
    let rent = "2027-01-04,RENT,-845.00,155.00\n";
    let bread = "2027-01-05,BREAD,-3.05,151.95\n";
    let books = "2027-01-05,BOOKS,-20.00,131.95\n";
    assert!(Statement::read(&[TITLES, rent, bread, books].concat()).is_ok());
    let taken_out = "line 3: 155.00 and -20.00 do not make 131.95";
    assert_eq!(refusal(&[rent, books].concat()), taken_out);
    let changed = bread.replace("-3.05", "-3.06");
    let is_changed = "line 3: 155.00 and -3.06 do not make 151.95";
    assert_eq!(refusal(&[rent, &changed, books].concat()), is_changed);
    let before = bread.replace("2027-01-05", "2027-01-03");
    assert_eq!(refusal(&[rent, &before].concat()), "line 3: 2027-01-03 comes after 2027-01-04");
}

/// Each of these would come back in another form, or could be read in two ways.
#[test]
fn breaking_what_could_not_come_back_as_it_is_is_refused() {
    for amount in ["-845", "-845.0", "-0845.00", "+845.00", "-845.000", "-.50", "-0.00", "845.00-"]
    {
        let expected = format!("line 2: `{amount}`: an amount is written -845.00");
        assert_eq!(refusal(&format!("2027-01-04,RENT,{amount},1.00\n")), expected);
    }
    for day in ["2027-1-4", "2027-02-30", "04/01/2027", "2027-01-04 09:00", ""] {
        let expected = format!("line 2: `{day}`: a day is written 2027-01-04");
        assert_eq!(refusal(&format!("{day},RENT,-845.00,1.00\n")), expected);
    }
    assert_eq!(
        refusal("2027-01-04,RENT,-845.00\n"),
        "line 2: a date, a label and two amounts are expected"
    );
    assert_eq!(refusal(""), "line 2: there is no line under the titles");
    assert_eq!(refusal("2027-01-04,RENT,-1.00,1.00"), "the last line has no end: the file is cut");
    let mixed = "date,label,amount,balance\r\n2027-01-04,A\rB,-1.00,1.00\r\n";
    let refused = Statement::read(mixed).unwrap_err();
    assert_eq!(refused, "line 2: the ends of the lines are not all alike");
    assert_eq!(
        Statement::read("day,amount\n").unwrap_err(),
        "line 1: four titles are expected: date, label, amount, balance"
    );
}

#[test]
fn breaking_amounts_that_cannot_be_counted_are_refused() {
    let most = "92233720368547758.07";
    assert_eq!(
        refusal(&format!("2027-01-04,A,-0.01,{most}\n")),
        "line 2: the balance is out of reach"
    );
    assert_eq!(
        refusal(&format!("2027-01-04,A,0.00,{most}\n2027-01-04,B,0.01,-{most}\n")),
        format!("line 3: {most} and 0.01 do not make -{most}")
    );
}

/// Whatever bit a disk changes, nobody reads a false amount.
#[test]
fn breaking_a_damaged_file_never_gives_another_table() {
    let good = packed(YEAR);
    let mut refused = 0;
    for place in 0..good.len() {
        let mut damaged = good.clone();
        damaged[place] ^= 1 << (place % 8);
        match Statement::unpack(&damaged) {
            Ok(statement) => assert_eq!(statement.to_string(), YEAR, "byte {place}"),
            Err(_) => refused += 1,
        }
        assert!(Statement::unpack(&good[..place]).is_err(), "cut at {place}");
    }
    // A few bits say nothing that is read, the room to keep for example. The table is then the true one.
    assert!(refused * 100 > good.len() * 99, "{refused} of {}", good.len());
}

#[test]
fn breaking_a_file_that_is_there_is_never_written_over() {
    let folder = Folder::new("over");
    let [table, file] = ["2027.csv", "2027.statement"].map(|name| folder.0.join(name));
    fs::write(&table, YEAR).unwrap();
    pack(&table, &file).unwrap();
    let before = fs::read(&file).unwrap();
    let refusal = pack(&table, &file).unwrap_err();
    assert_eq!(refusal, format!("{}: there is something of this name already", file.display()));
    assert_eq!(fs::read(&file).unwrap(), before);
}

/// A label may hold what parts the cells, quotes and any alphabet. It is not touched.
#[test]
fn neutral_a_label_is_kept_as_the_bank_wrote_it() {
    let label = "\"RENT, 1ST FLOOR\", É. O'NEIL;  Зарплата ";
    let table = format!("{TITLES}2027-01-04,{label},-845.00,155.00\n2027-01-04,,1.00,156.00\n");
    assert_eq!(given_back(&table), table);
    let statement = Statement::unpack(&packed(&table)).unwrap();
    let day = seconds_of("2027-01-04").unwrap() / clock::SECONDS_IN_A_DAY;
    let expected = Line { day, label: label.to_owned(), cents: -84_500, balance: 15_500 };
    assert_eq!(statement.lines[0], expected);
}

#[test]
fn inverse_a_year_comes_back_letter_for_letter() {
    assert_eq!(given_back(YEAR), YEAR);
    let windows = YEAR.replace('\n', "\r\n");
    assert_eq!(given_back(&windows), windows);
}

/// In much of Europe the comma is for the cents, and `;` parts the cells.
#[test]
fn inverse_a_table_with_commas_for_the_cents_comes_back_too() {
    let table =
        "Datum;Text;Betrag;Saldo\n2027-01-04;MIETE;-845,00;-12,05\n2027-01-04;A;0,07;-11,98\n";
    assert_eq!(given_back(table), table);
    let refused = Statement::read(&table.replace("-845,00", "-845.00")).unwrap_err();
    assert_eq!(refused, "line 2: `-845.00`: an amount is written -845,00");
}

/// The balances are not in the file, and each label is there once: compression alone, at the same level, takes twice as much.
#[test]
fn derived_a_year_takes_less_than_half_of_what_compression_alone_gives() {
    use bitcoin2050_zstd::{CompressionLevel, EncoderOptions, compress};
    let level = CompressionLevel::new(19).unwrap();
    let alone = compress(YEAR.as_bytes(), &EncoderOptions::new(level)).len();
    let ours = packed(YEAR).len();
    assert!(ours * 2 < alone, "{ours} and {alone}");
}
