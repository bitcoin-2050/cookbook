//! Prints the lines of a log that a rule picks, a rule that somebody else wrote.
//!
//! `user-rules <rule> <file of a log>`. The lines are those of a web server, `2026-07-14T10:05:09Z GET /cart 200 50 ms`, and a rule
//! reads `day`, `hour`, `method`, `path`, `status`, `ms` and `failed` in them.

use std::error::Error;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Write};
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod rule;
use counted::counted;
use rule::{Rule, Value};

/// A line as they all are: a rule is tried on it before the log is opened.
const EXAMPLE: &str = "2026-07-14T10:05:09Z DELETE /a/page/of/the/site 200 50 ms";

/// From this status on, the server is at fault (RFC 9110, section 15.6).
const FIRST_FAILURE: i64 = 500;

fn main() -> ExitCode {
    command::run(|words| {
        let [rule, file] = words else {
            return Err("usage: user-rules <rule> <file of a log>".into());
        };
        let rule = read_rule(rule)?;
        let log = BufReader::new(File::open(file).map_err(|error| format!("{file}: {error}"))?);
        pick(&rule, log, &mut io::stdout().lock())?;
        Ok(ExitCode::SUCCESS)
    })
}

fn read_rule(text: &str) -> Result<Rule, String> {
    Rule::read(text, &fields_of(EXAMPLE).ok_or("the example is not a line of a log")?)
}

/// What a rule may read in a line. Yours holds the temperature of a room, or the price of an order.
fn fields_of(line: &str) -> Option<[(&'static str, Value<'_>); 7]> {
    let mut words = line.split(' ');
    let (day, time) = words.next()?.split_once('T')?;
    let hour = time.get(..2)?.parse().ok()?;
    let (method, path) = (words.next()?, words.next()?);
    let status: i64 = words.next()?.parse().ok()?;
    let duration = words.next()?.parse().ok()?;
    Some([
        ("day", Value::Text(day)),
        ("hour", Value::Number(hour)),
        ("method", Value::Text(method)),
        ("path", Value::Text(path)),
        ("status", Value::Number(status)),
        ("ms", Value::Number(duration)),
        ("failed", Value::YesOrNo(status >= FIRST_FAILURE)),
    ])
}

/// A line that cannot be judged is counted, and stops nothing: anybody can ask your server for a page with a name of a thousand
/// letters.
fn pick(rule: &Rule, mut log: impl BufRead, output: &mut impl Write) -> Result<(), Box<dyn Error>> {
    let (mut lines, mut picked, mut not_judged) = (0_u64, 0_u64, 0_u64);
    let mut line = Vec::new();
    while log.read_until(b'\n', &mut line)? > 0 {
        lines += 1;
        let text = str::from_utf8(line.trim_ascii_end()).ok();
        match text.and_then(fields_of).map(|fields| rule.picks(&fields)) {
            Some(Ok(true)) => {
                picked += 1;
                writeln!(output, "{}", text.unwrap_or_default())?;
            }
            Some(Ok(false)) => {}
            Some(Err(_)) | None => not_judged += 1,
        }
        line.clear();
    }
    writeln!(output, "{picked} out of {}", counted(lines, "line"))?;
    if not_judged > 0 {
        writeln!(output, "could not be judged: {not_judged}")?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "../shared/command_tests.rs"]
mod command_tests;
#[cfg(test)]
mod tests;
