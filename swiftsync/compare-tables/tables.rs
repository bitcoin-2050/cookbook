//! Whether two copies of a table hold the same rows, in any order, and those that differ. It sorts nothing.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeMap;
use std::error::Error;
use std::fs::File;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, BufRead, BufReader, Read};
use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crate::copy::{ReadFrom, copy_of};
use crate::lists::{Printer, Sum, Sums};
use crate::rows::{Columns, Form, Refusal, RowReader, Separators};

/// The rows are shared out in drawers, each with its sums: only the rows of the drawers that differ are looked at again.
const DRAWER_COUNT: u64 = 16_384;
/// What a thread takes at once.
const PART_BYTES: u64 = 1 << 18;
/// The first bytes of a file in UTF-16, where an end of line may be half of a letter.
const MARKS_OF_UTF_16: [[u8; 2]; 2] = [[0xff, 0xfe], [0xfe, 0xff]];

/// An error that a thread can give back.
type Failure = Box<dyn Error + Send + Sync>;

/// The rows that differ, with how many more the first table has: 1 for a row of the first alone, -1 for one of the second.
pub type Differences = BTreeMap<Vec<u8>, i64>;

/// A table that can be read twice, by several threads.
pub struct Table {
    /// As it was called, for the errors.
    name: String,
    file: File,
    form: Form,
    columns: Columns,
    /// What each thread takes: rows that are whole, one after the other.
    parts: Vec<Range<u64>>,
}

impl Table {
    /// Finds where its rows end, and refuses a table that may be read in two ways. What comes through a pipe is gone once read, so it is first
    /// copied to a file, which goes with this value.
    pub fn open(name: &str, form: Form) -> Result<Self, String> {
        let named = |error: io::Error| format!("{name}: {error}");
        let mut file = File::open(name).map_err(named)?;
        if !file.metadata().map_err(named)?.is_file() {
            file = copy_of(&mut file).map_err(named)?;
        }
        let mut mark = Vec::new();
        ReadFrom { file: &file, place: 0 }.take(2).read_to_end(&mut mark).map_err(named)?;
        // Some programs write no mark: then half of the first letter is zero.
        if MARKS_OF_UTF_16.iter().any(|known| mark == known) || mark.contains(&0) {
            let advice = "save it in UTF-8, or compare what `iconv -f UTF-16 -t UTF-8` makes of it";
            return Err(format!("{name}: this table is in UTF-16: {advice}"));
        }
        let name = name.to_owned();
        let mut table = Self { name, file, form, columns: Columns::default(), parts: Vec::new() };
        table.parts = table.find_the_rows().map_err(|refusal| table.in_words(&refusal))?;
        Ok(table)
    }

    /// Not even a line of titles: the command that was to give it has failed, perhaps.
    pub fn is_empty(&self) -> bool {
        self.parts.iter().all(Range::is_empty)
    }

    fn find_the_rows(&mut self) -> Result<Vec<Range<u64>>, Refusal> {
        if self.form == Form::Csv {
            self.columns = Columns::of(&self.file)?;
        }
        let length = self.file.metadata()?.len();
        let starts = (0..length.div_ceil(PART_BYTES)).map(|number| number * PART_BYTES);
        let cuts: Vec<Range<u64>> =
            starts.map(|start| start..length.min(start + PART_BYTES)).collect();

        // Each part is read as if a row started after its first line. The part before says whether it is so: a cell of several lines may go on there, and
        // that part is then read again, from where the row ends.
        let readings = on_every_thread(&cuts, Vec::new, |cut, readings| {
            readings.push((cut.start, self.read_part(None, cut)));
            Ok(())
        });
        let mut readings: Vec<_> =
            readings.map_err(io::Error::other)?.into_iter().flatten().collect();
        readings.sort_unstable_by_key(|(cut_start, _)| *cut_start);
        let (mut parts, mut start) = (Vec::new(), 0);
        let mut separators = self.columns.separators();
        for ((_, reading), cut) in readings.into_iter().zip(cuts) {
            let is_right = reading.as_ref().is_ok_and(|(rows, _)| rows.start == start);
            let reading = if is_right { reading } else { self.read_part(Some(start), &cut) };
            let (rows, of_this_part) = reading?;
            start = rows.end;
            parts.push(rows);
            separators.keep(of_this_part);
        }
        if separators.are_none() && !self.columns.is_one() {
            // Each part has the cells of the first row, but not by the same separator: read in one go, the first row that has not is found.
            self.read_part(Some(0), &(0..length))?;
        }
        Ok(parts)
    }

    /// The rows that start in this part, from the place given or after its first line, and the separators that all of them have.
    fn read_part(
        &self,
        start: Option<u64>,
        cut: &Range<u64>,
    ) -> Result<(Range<u64>, Separators), Refusal> {
        let start = match start {
            Some(start) => start,
            None => self.line_after(cut.start)?,
        };
        if self.form == Form::Lines {
            return Ok((start..self.line_after(cut.end)?.max(start), self.columns.separators()));
        }
        let (next, separators) = self.columns.check(&self.file, start..cut.end)?;
        Ok((start..next, separators))
    }

    /// The start of the first line that starts here or after.
    fn line_after(&self, place: u64) -> io::Result<u64> {
        // One byte earlier: a line may start right at this place.
        let Some(before) = place.checked_sub(1) else { return Ok(0) };
        let source = ReadFrom { file: &self.file, place: before };
        Ok(before + BufReader::new(source).skip_until(b'\n')? as u64)
    }

    fn in_words(&self, refusal: &Refusal) -> String {
        match refusal {
            Refusal::Unreadable(error) => format!("{}: {error}", self.name),
            Refusal::Unclear { row_start, words } => {
                let above = BufReader::new(ReadFrom { file: &self.file, place: 0 });
                // It was just read: if it cannot be read again, the words are still true.
                let lines_above = above.take(*row_start).split(b'\n').map_while(Result::ok).count();
                format!(
                    "{}: line {}: {words}. If each line is a row, whatever is in it, say it first: `lines`",
                    self.name,
                    lines_above + 1
                )
            }
        }
    }

    fn parts(&self, side: Side) -> Vec<Part<'_>> {
        self.parts.iter().map(|rows| Part { table: self, side, rows: rows.clone() }).collect()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Here,
    There,
}

/// The rows between two places of a table.
struct Part<'table> {
    table: &'table Table,
    side: Side,
    rows: Range<u64>,
}

impl Part<'_> {
    fn for_each_row(
        &self,
        mut work: impl FnMut(&[u8]) -> Result<(), Failure>,
    ) -> Result<(), Failure> {
        let table = self.table;
        let mut reader = RowReader::new(&table.file, table.form, self.rows.start);
        let mut row = Vec::new();
        while reader.place < self.rows.end
            && reader.read_row(&mut row).map_err(|refusal| table.in_words(&refusal))?
        {
            if !row.is_empty() || table.columns.is_one() {
                work(&row)?;
            }
        }
        Ok(())
    }
}

/// The rows that are not in both tables, or not as many times. Nothing when the tables are the same. Two empty ones are an error: the commands that were to
/// give them have failed, perhaps. One alone is an answer: a drawer may have rows on one side only.
pub fn compare(one: &Table, other: &Table) -> Result<Differences, Failure> {
    if one.is_empty() && other.is_empty() {
        return Err("both tables are empty: nothing was compared".into());
    }
    let mut parts = one.parts(Side::Here);
    parts.extend(other.parts(Side::There));
    let drawers = sums_of_the_drawers(&parts)?;
    if drawers.iter().all(Sums::are_equal) {
        return Ok(Differences::new());
    }
    rows_that_differ(&parts, &drawers)
}

/// Looks again at the rows of the drawers whose sums differ.
fn rows_that_differ(parts: &[Part<'_>], drawers: &[Sums]) -> Result<Differences, Failure> {
    let found = on_every_thread(parts, Differences::new, |part, differences| {
        let step = if part.side == Side::Here { 1 } else { -1 };
        part.for_each_row(|row| {
            if !drawers[drawer_of(row)].are_equal() {
                *differences.entry(row.to_vec()).or_default() += step;
            }
            Ok(())
        })
    })?;
    all_together(found)
}

/// What the threads found, added up. The sums differ: when no row does, a table was written between the two times that it was read.
pub fn all_together(found: Vec<Differences>) -> Result<Differences, Failure> {
    let mut differences = Differences::new();
    for (row, count) in found.into_iter().flatten() {
        *differences.entry(row).or_default() += count;
    }
    differences.retain(|_, count| *count != 0);
    if differences.is_empty() {
        return Err("a table changed while it was read: compare them again".into());
    }
    Ok(differences)
}

/// The sum of all the rows of one table, and how many they are: two machines whose printers have the same secret compare them.
pub fn sum_of(table: &Table, printer: &Printer) -> Result<(Sum, u64), Failure> {
    let parts = table.parts(Side::Here);
    let sums = on_every_thread(&parts, <(Sum, u64)>::default, |part, (sum, count)| {
        part.for_each_row(|row| {
            sum.add(&printer.print_of(row));
            *count += 1;
            Ok(())
        })
    })?;
    let together = |(sum, count): (Sum, u64), (more, others)| (sum.with(more), count + others);
    Ok(sums.into_iter().fold(Default::default(), together))
}

/// The sums of the 256 drawers of one table, each with its number of rows: where two machines differ, they send the rows of those drawers
/// alone.
pub fn sums_by_drawer(table: &Table, printer: &Printer) -> Result<Vec<(Sum, u64)>, Failure> {
    let empty = vec![(Sum::default(), 0); usize::from(u8::MAX) + 1];
    let add_all = |mut all: Vec<(Sum, u64)>, more: Vec<(Sum, u64)>| {
        for ((sum, count), (other, others)) in all.iter_mut().zip(more) {
            (*sum, *count) = (sum.with(other), *count + others);
        }
        all
    };
    let every = on_every_thread(
        &table.parts(Side::Here),
        || empty.clone(),
        |part, drawers| {
            part.for_each_row(|row| {
                let print = printer.print_of(row);
                let (sum, count) = &mut drawers[usize::from(Sum::drawer_of(&print))];
                sum.add(&print);
                *count += 1;
                Ok(())
            })
        },
    )?;
    Ok(every.into_iter().fold(empty, add_all))
}

/// The rows of these drawers, in the order of the table.
pub fn rows_of_drawers(
    table: &Table,
    printer: &Printer,
    drawers: &[u8],
    mut see: impl FnMut(&[u8]) -> io::Result<()>,
) -> Result<(), Failure> {
    for part in table.parts(Side::Here) {
        part.for_each_row(|row| {
            if drawers.contains(&Sum::drawer_of(&printer.print_of(row))) {
                see(row)?;
            }
            Ok(())
        })?;
    }
    Ok(())
}

fn sums_of_the_drawers(parts: &[Part<'_>]) -> Result<Vec<Sums>, Failure> {
    let printer = Printer::new()?;
    let empty = vec![Sums::default(); usize::try_from(DRAWER_COUNT)?];
    let every = on_every_thread(
        parts,
        || empty.clone(),
        |part, drawers| {
            part.for_each_row(|row| {
                let (print, sums) = (printer.print_of(row), &mut drawers[drawer_of(row)]);
                match part.side {
                    Side::Here => sums.add_here(&print),
                    Side::There => sums.add_there(&print),
                }
                Ok(())
            })
        },
    )?;
    let mut drawers = empty;
    for part in every {
        for (sums, more) in drawers.iter_mut().zip(part) {
            sums.add(more);
        }
    }
    Ok(drawers)
}

/// Each thread takes the next part that nobody has, and counts in a tally of its own. All the tallies are given back.
fn on_every_thread<Part: Sync, Tally: Send>(
    parts: &[Part],
    new_tally: impl Fn() -> Tally + Sync,
    work: impl Fn(&Part, &mut Tally) -> Result<(), Failure> + Sync,
) -> Result<Vec<Tally>, Failure> {
    let next = AtomicUsize::new(0);
    let one_thread = || {
        let mut tally = new_tally();
        while let Some(part) = parts.get(next.fetch_add(1, Ordering::Relaxed)) {
            work(part, &mut tally)?;
        }
        Ok(tally)
    };
    let threads = thread::available_parallelism()?.get().min(parts.len());
    thread::scope(|scope| {
        let workers: Vec<_> = (0..threads).map(|_| scope.spawn(one_thread)).collect();
        let stopped = |_| Err("a thread stopped".into());
        workers.into_iter().map(|worker| worker.join().unwrap_or_else(stopped)).collect()
    })
}

fn drawer_of(row: &[u8]) -> usize {
    let mut hasher = DefaultHasher::new();
    row.hash(&mut hasher);
    usize::try_from(hasher.finish() % DRAWER_COUNT).unwrap_or_default()
}
