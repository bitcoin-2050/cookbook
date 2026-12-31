//! A rule that a user writes, and that your server runs without a risk: no loop, no file, no network, and always an end.
//!
//! What is compared comes first, then the comparison: `status 500 NUMEQUAL ms 1000 GREATERTHAN BOOLAND`.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fmt::Display;

use bitcoin2050_script::{
    InputScripts, NoTransactionChecker, ScriptError, ScriptWriter, SignatureVerifier,
    VerificationFlag, VerificationFlags, operation_named, verify_script,
};

/// What a rule may do: the operations of a script on numbers and texts, without those about signatures and hashes.
pub const OPERATIONS: [&str; 26] = [
    "IF",
    "NOTIF",
    "ELSE",
    "ENDIF",
    "VERIFY",
    "DROP",
    "DUP",
    "OVER",
    "SWAP",
    "SIZE",
    "EQUAL",
    "ABS",
    "NOT",
    "ADD",
    "SUB",
    "BOOLAND",
    "BOOLOR",
    "NUMEQUAL",
    "NUMNOTEQUAL",
    "LESSTHAN",
    "GREATERTHAN",
    "LESSTHANOREQUAL",
    "GREATERTHANOREQUAL",
    "MIN",
    "MAX",
    "WITHIN",
];
/// Every branch of a rule is tried once when it is read: 256 of them for eight conditions.
const MOST_CONDITIONS: usize = 8;
/// The largest number that a script reads, and its other limits.
const MAX_NUMBER: u64 = 0x7fff_ffff;
const MOST_OPERATIONS: usize = 201;
const MOST_ITEMS: usize = 1_000;
const MOST_BYTES: usize = 10_000;

/// What a rule looks at: the name of each field, and its value. The names are the same for every entry, and in the same order.
pub type Fields<'entry> = [(&'entry str, Value<'entry>)];

#[derive(Clone, Copy)]
pub enum Value<'entry> {
    /// An answer already, that a rule may take alone: a door that is open.
    YesOrNo(bool),
    /// Up to two billion, on both sides of zero, without decimals: count in cents.
    Number(i64),
    /// Of 520 bytes at most.
    Text(&'entry str),
}

/// A rule, read once and good for every entry.
pub struct Rule {
    steps: Vec<Step>,
    verifier: SignatureVerifier,
    /// A rule gives one answer. Of two, the last one alone would count, and the first would be lost without a word.
    flags: VerificationFlags,
}

enum Step {
    Operation {
        name: &'static str,
        code: u8,
    },
    /// A number or a text of the rule, as a script writes it: it is the same for every entry.
    Written {
        word: String,
        kind: Kind,
        bytes: Vec<u8>,
    },
    /// By its place among the fields.
    Field {
        place: usize,
        name: String,
        kind: Kind,
    },
}

/// What a step leaves. A script takes a short text for a number, and says nothing: `FR` is 21,062. So the kinds are checked before.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// The answer of a comparison: 1 or 0, which may be added up too.
    YesOrNo,
    Number,
    Text,
}

impl Rule {
    /// Refuses a rule that means nothing, in any of its branches: the person who writes it sees why at once. `example` is an entry
    /// like those to come: it says which fields are numbers, and which are texts. Its values do not matter.
    pub fn read(text: &str, example: &Fields) -> Result<Self, String> {
        let steps: Result<Vec<Step>, String> =
            words_of(text)?.into_iter().map(|word| Step::read(word, example)).collect();
        let one_answer =
            [VerificationFlag::P2sh, VerificationFlag::Witness, VerificationFlag::CleanStack];
        let flags = VerificationFlags::new(&one_answer).map_err(|error| error.to_string())?;
        let rule = Self { steps: steps?, verifier: SignatureVerifier::new(), flags };
        let conditions = rule.conditions_within_the_limits()?;
        let drop = Step::read("DROP", example)?;
        // An example with a very large number is no reason to refuse a rule: it is tried on a small entry.
        let entry: Vec<_> = example.iter().map(|(name, value)| (*name, value.small())).collect();
        for branch in 0..1_u32 << conditions {
            let way = rule.way_through(branch).map_err(cannot_run)?;
            check_kinds(&way)?;
            // The way is chosen, so its questions are not asked. What is left to see is a number that grows too large.
            let steps = way.iter().map(|step| if step.is_a_question() { &drop } else { *step });
            rule.run(steps, &entry).map_err(cannot_run)?;
        }
        Ok(rule)
    }

    /// Whether the rule picks this entry. An error is about the entry, and not about the rule: a text or a number too long. Count such
    /// an entry apart, and go on: anybody can send one.
    pub fn picks(&self, entry: &Fields) -> Result<bool, String> {
        self.run(self.steps.iter(), entry)
    }

    /// The rule as a script, with the values of this entry in the place of the names of its fields.
    fn run<'steps>(
        &self,
        steps: impl Iterator<Item = &'steps Step>,
        entry: &Fields,
    ) -> Result<bool, String> {
        let mut script = Vec::new();
        for step in steps {
            match step {
                Step::Operation { code, .. } => script.push(*code),
                Step::Written { bytes, .. } => script.extend_from_slice(bytes),
                Step::Field { place, name, kind } => {
                    let value = entry.get(*place).filter(|(other, _)| other == name);
                    let value = value.map(|(_, value)| value).filter(|value| value.kind() == *kind);
                    let value = value.ok_or_else(|| format!("{name} is not where it was"))?;
                    script.extend(value.written(name)?);
                }
            }
        }
        let scripts = InputScripts { script_sig: &[], script_pubkey: &script, witness: &[] };
        match verify_script(&self.verifier, &scripts, self.flags, &NoTransactionChecker) {
            Ok(()) => Ok(true),
            Err(ScriptError::EvalFalse | ScriptError::Verify) => Ok(false),
            Err(error) => Err(in_words(error)),
        }
    }

    /// How many conditions the rule has, when it is not too long.
    fn conditions_within_the_limits(&self) -> Result<usize, String> {
        if self.steps.is_empty() {
            return Err("this rule is empty".to_owned());
        }
        let conditions = self.steps.iter().filter(|step| step.is_one_of(&["IF", "NOTIF"])).count();
        if conditions > MOST_CONDITIONS {
            return Err(format!(
                "this rule has {conditions} conditions, {MOST_CONDITIONS} at most"
            ));
        }
        let size_of = |step: &Step| match step {
            Step::Written { bytes, .. } => bytes.len(),
            // One byte at least for a field.
            Step::Operation { .. } | Step::Field { .. } => 1,
        };
        if self.steps.iter().map(size_of).sum::<usize>() > MOST_BYTES {
            return Err(cannot_run(in_words(ScriptError::ScriptSize)));
        }
        let operations = self.steps.iter().filter(|step| matches!(step, Step::Operation { .. }));
        if operations.count() > MOST_OPERATIONS {
            return Err(cannot_run(in_words(ScriptError::OpCount)));
        }
        Ok(conditions)
    }

    /// The steps that run when each condition is answered by a bit of `branch`, its first one by the lowest.
    fn way_through(&self, branch: u32) -> Result<Vec<&Step>, String> {
        let unbalanced = || in_words(ScriptError::UnbalancedConditional);
        let mut way = Vec::new();
        let mut conditions = 0;
        // For each IF that is open, whether what comes now is run.
        let mut open: Vec<bool> = Vec::new();
        for step in &self.steps {
            let is_run = open.iter().all(|is_run| *is_run);
            if step.is_one_of(&["ELSE"]) {
                let last = open.last_mut().ok_or_else(unbalanced)?;
                *last = !*last;
            } else if step.is_one_of(&["ENDIF"]) {
                open.pop().ok_or_else(unbalanced)?;
            } else {
                way.extend(is_run.then_some(step));
                if step.is_one_of(&["IF", "NOTIF"]) {
                    open.push(branch >> conditions & 1 == 1);
                    conditions += 1;
                }
            }
        }
        if open.is_empty() { Ok(way) } else { Err(unbalanced()) }
    }
}

/// An item of a rule that is being read: what it is, and the word that it comes from.
#[derive(Clone, Copy)]
struct Item<'rule> {
    kind: Kind,
    origin: Option<&'rule Step>,
}

/// Follows a way with the kinds alone, whatever the values are. It must end with one answer.
fn check_kinds(way: &[&Step]) -> Result<(), String> {
    let mut stack: Vec<Item> = Vec::new();
    for step in way {
        match step {
            Step::Operation { name, .. } => {
                let start = stack.len().checked_sub(taken_by(name));
                let start = start.ok_or_else(|| in_words(ScriptError::InvalidStackOperation));
                let items = stack.split_off(start.map_err(cannot_run)?);
                stack.extend(left_by(name, &items)?);
            }
            Step::Written { kind, .. } | Step::Field { kind, .. } => {
                stack.push(Item { kind: *kind, origin: Some(step) });
            }
        }
        if stack.len() > MOST_ITEMS {
            return Err(cannot_run(in_words(ScriptError::StackSize)));
        }
    }
    let is_a_text_left = stack.iter().any(|item| item.kind == Kind::Text);
    Err(cannot_run(match stack[..] {
        [Item { kind: Kind::YesOrNo, .. }] => return Ok(()),
        [] => "it leaves no answer: a VERIFY or a DROP takes one away, and an IF without its ELSE has none for a no".to_owned(),
        [_] => "it ends with a number or a text, and not with a yes or a no: compare it".to_owned(),
        [.., Item { kind: Kind::YesOrNo, .. }] if is_a_text_left => {
            "it leaves a text behind: SIZE keeps the text that it measures, write SIZE SWAP DROP"
                .to_owned()
        }
        _ => in_words(ScriptError::CleanStack),
    }))
}

fn taken_by(operation: &str) -> usize {
    match operation {
        "WITHIN" => 3,
        "DROP" | "DUP" | "SIZE" | "IF" | "NOTIF" | "VERIFY" | "NOT" | "ABS" => 1,
        _ => 2,
    }
}

/// What an operation leaves of its items, when they are of the kind that it wants.
fn left_by<'rule>(operation: &str, items: &[Item<'rule>]) -> Result<Vec<Item<'rule>>, String> {
    let new = |kind| vec![Item { kind, origin: None }];
    let are_all = |kinds: &[Kind]| items.iter().all(|item| kinds.contains(&item.kind));
    match (operation, items) {
        ("DROP", _) => return Ok(vec![]),
        ("DUP", [item]) => return Ok(vec![*item, *item]),
        ("OVER", [one, other]) => return Ok(vec![*one, *other, *one]),
        ("SWAP", [one, other]) => return Ok(vec![*other, *one]),
        ("SIZE", [text]) if text.kind == Kind::Text => {
            return Ok([vec![*text], new(Kind::Number)].concat());
        }
        ("SIZE", _) => return Err(cannot_run("SIZE measures a text, and not a number")),
        ("EQUAL", [one, other]) if (one.kind == Kind::Text) == (other.kind == Kind::Text) => {
            return Ok(new(Kind::YesOrNo));
        }
        _ => {}
    }
    if let Some(why) = quotes_in_the_way(operation, items) {
        return Err(why);
    }
    if operation == "EQUAL" {
        return Err(cannot_run("a number is never equal to a text"));
    }
    if matches!(operation, "IF" | "NOTIF" | "VERIFY" | "NOT" | "BOOLAND" | "BOOLOR") {
        let is_left = !matches!(operation, "IF" | "NOTIF" | "VERIFY");
        if are_all(&[Kind::YesOrNo]) {
            return Ok(if is_left { new(Kind::YesOrNo) } else { vec![] });
        }
        return Err(cannot_run(format!(
            "{operation} wants a yes or a no: compare what comes before it"
        )));
    }
    if !are_all(&[Kind::YesOrNo, Kind::Number]) {
        return Err(cannot_run(in_words(ScriptError::ScriptNumber)));
    }
    let is_a_number = matches!(operation, "ABS" | "ADD" | "SUB" | "MIN" | "MAX");
    Ok(new(if is_a_number { Kind::Number } else { Kind::YesOrNo }))
}

/// A number is never equal to a text that looks the same: `status "500" EQUAL` would be false for ever, and so would `zip 75001 EQUAL` when a zip
/// code is a text.
fn quotes_in_the_way(operation: &str, items: &[Item]) -> Option<String> {
    let [one, other] = items else { return None };
    [(one, other), (other, one)].into_iter().find_map(|(field, value)| {
        match (field.origin?, value.origin?) {
            (
                Step::Field { name, kind: Kind::Number, .. },
                Step::Written { word, kind: Kind::Text, .. },
            ) => Some(format!("{word}: {name} is a number, written without quotes")),
            (Step::Field { name, kind: Kind::Text, .. }, Step::Written { word, kind, .. })
                if operation == "EQUAL" && *kind != Kind::Text =>
            {
                Some(format!("{word}: {name} is a text, write it in quotes"))
            }
            _ => None,
        }
    })
}

impl Value<'_> {
    fn kind(&self) -> Kind {
        match self {
            Self::YesOrNo(_) => Kind::YesOrNo,
            Self::Number(_) => Kind::Number,
            Self::Text(_) => Kind::Text,
        }
    }

    /// Of the same kind, and small.
    fn small(&self) -> Value<'static> {
        match self {
            Self::YesOrNo(_) => Value::YesOrNo(false),
            Self::Number(_) => Value::Number(1),
            Self::Text(_) => Value::Text(""),
        }
    }

    fn written(&self, name: &str) -> Result<Vec<u8>, String> {
        let mut script = ScriptWriter::new();
        match self {
            Self::Number(number) if number.unsigned_abs() > MAX_NUMBER => {
                return Err(format!("{name} is {number}, too large a number"));
            }
            Self::Number(number) => script.number(*number),
            Self::YesOrNo(is_so) => script.number(i64::from(*is_so)),
            Self::Text(text) => script.push(text.as_bytes()).map_err(|error| error.to_string())?,
        };
        Ok(script.into_script())
    }
}

impl Step {
    fn read(word: &str, example: &Fields) -> Result<Self, String> {
        let operation = OPERATIONS.iter().find(|name| **name == word);
        if let Some((name, code)) = operation.zip(operation_named(word)) {
            return Ok(Self::Operation { name, code });
        }
        let written = |kind, value: Value| {
            Ok(Self::Written { word: word.to_owned(), kind, bytes: value.written(word)? })
        };
        if let Some(text) = text_in(word) {
            return written(Kind::Text, Value::Text(text));
        }
        if let Ok(number) = word.parse::<i64>() {
            if number.unsigned_abs() > MAX_NUMBER {
                return Err(format!("{word}: too large a number"));
            }
            // 1 and 0 are a yes and a no too.
            let is_an_answer = matches!(number, 0 | 1);
            let kind = if is_an_answer { Kind::YesOrNo } else { Kind::Number };
            return written(kind, Value::Number(number));
        }
        let field = example.iter().enumerate().find(|(_, (name, _))| *name == word);
        let field = field.map(|(place, (_, value))| Self::Field {
            place,
            name: word.to_owned(),
            kind: value.kind(),
        });
        field.ok_or_else(|| why_unknown(word, example))
    }

    fn is_one_of(&self, names: &[&str]) -> bool {
        matches!(self, Self::Operation { name, .. } if names.contains(name))
    }

    fn is_a_question(&self) -> bool {
        self.is_one_of(&["IF", "NOTIF", "VERIFY"])
    }
}

/// What the customer meant, most likely, by a word that is nothing here.
fn why_unknown(word: &str, example: &Fields) -> String {
    let capitals = word.to_ascii_uppercase();
    if OPERATIONS.contains(&capitals.as_str()) {
        return format!("{word}: write it in capitals, {capitals}");
    }
    if word.parse::<f64>().is_ok_and(f64::is_finite) {
        return format!(
            "{word}: a number is whole, two billion at most: count in cents, for example"
        );
    }
    let fields: Vec<&str> = example.iter().map(|(name, _)| *name).collect();
    let fields = format!("the fields are {}, and a text is in quotes", fields.join(", "));
    // Whoever writes MUL has seen it elsewhere.
    if word == capitals && word.bytes().all(|letter| letter.is_ascii_alphanumeric()) {
        return format!("{word}: a rule has no such operation. If you meant a field, {fields}");
    }
    format!("{word}: {fields}")
}

fn text_in(word: &str) -> Option<&str> {
    word.strip_prefix('"')?.strip_suffix('"')
}

/// Cut at the spaces, but for those of a text: `path "/my page" EQUAL`.
fn words_of(text: &str) -> Result<Vec<&str>, String> {
    let mut words = Vec::new();
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        let end = match rest.strip_prefix('"') {
            Some(after) => {
                after.find('"').map(|end| end + 2).ok_or("a text has no quote at its end")?
            }
            None => rest.find(char::is_whitespace).unwrap_or(rest.len()),
        };
        let (word, after) = rest.split_at(end);
        words.push(word);
        rest = after.trim_start();
    }
    Ok(words)
}

fn cannot_run(why: impl Display) -> String {
    format!("this rule cannot be run: {why}")
}

/// The crate speaks of payments. Whoever writes a rule never made one.
fn in_words(error: ScriptError) -> String {
    match error {
        ScriptError::InvalidStackOperation => "an operation has nothing to work on".to_owned(),
        ScriptError::ScriptNumber => {
            "a text, or a number above two billion, stands where a number is wanted".to_owned()
        }
        ScriptError::CleanStack => {
            "it has more than one answer: join them with BOOLAND, or BOOLOR".to_owned()
        }
        ScriptError::UnbalancedConditional => {
            "an IF without its ENDIF, or the other way round".to_owned()
        }
        ScriptError::OpCount => "it has more than 201 operations".to_owned(),
        ScriptError::StackSize => "it keeps more than 1,000 items".to_owned(),
        ScriptError::ScriptSize => "it is longer than 10,000 bytes".to_owned(),
        other => other.explanation().to_owned(),
    }
}
