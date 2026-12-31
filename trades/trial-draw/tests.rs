use std::collections::BTreeSet;
use std::path::PathBuf;
use std::thread;

use super::stage::Stage;
use super::*;

const PLAN: &str = include_str!("sample/plan.txt");

/// A pharmacy that has announced its trial and started it, on the block 110 of the sample.
struct Pharmacy {
    stage: Stage,
    plan: Plan,
    fingerprint: String,
}

impl Pharmacy {
    fn open(plan: &str) -> Self {
        let (stage, plan) = (Stage::new("trial-draw").unwrap(), Plan::read(plan).unwrap());
        announce(&plan, stage.folder()).unwrap();
        let secret = Secret::read(&stage.at(SECRET)).unwrap();
        let fingerprint = plan.announcement(&secret).fingerprint();
        start(&plan, stage.folder(), &fingerprint, &headers()).unwrap();
        Self { stage, plan, fingerprint }
    }

    fn secret(&self) -> Secret {
        Secret::read(&self.stage.at(SECRET)).unwrap()
    }

    fn next(&self, hospital: &str, patient: &str) -> Result<Entry, String> {
        let file = self.stage.at(REGISTER);
        give_next_place(&file, &self.plan, &self.secret(), hospital, patient)
    }

    fn register(&self) -> String {
        fs::read_to_string(self.stage.at(REGISTER)).unwrap()
    }

    /// What anybody finds in this register at the end.
    fn check(&self, register: &str, seal: Option<&str>) -> Result<String, String> {
        let file = self.stage.put("given.csv", register).unwrap();
        let given = Given {
            plan: &self.plan,
            secret: &self.stage.at(SECRET),
            fingerprint: &self.fingerprint,
            headers: &headers(),
            register: &file,
        };
        let name = format!("{}, ", file.display());
        check(&given, seal).map_err(|why| why.replace(&name, ""))
    }
}

fn headers() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample/headers.hex")
}

fn four_patients() -> Pharmacy {
    let pharmacy = Pharmacy::open(PLAN);
    for (hospital, patient) in
        [("north", "P-1001"), ("north", "P-1002"), ("south", "P-2001"), ("north", "P-1003")]
    {
        pharmacy.next(hospital, patient).unwrap();
    }
    pharmacy
}

#[test]
fn passing_each_patient_has_the_next_place_of_the_hospital() {
    let pharmacy = four_patients();
    let secret = pharmacy.secret();
    let register = Register::read(&pharmacy.plan, &secret, &pharmacy.register()).unwrap();
    let places: Vec<(&str, usize)> =
        register.entries.iter().map(|entry| (entry.hospital.as_str(), entry.place)).collect();
    assert_eq!(places, [("north", 1), ("north", 2), ("south", 1), ("north", 3)]);
    let told = pharmacy.check(&pharmacy.register(), None).unwrap();
    assert!(told.starts_with("4 patients, each in the arm that the draw gives\n"), "{told}");
}

/// The doctor keeps the seal of a patient: it answers for this one and for those before.
#[test]
fn passing_a_seal_that_was_kept_answers_for_the_lines_before_it() {
    let pharmacy = four_patients();
    let kept = pharmacy.next("south", "P-2002").unwrap().seal;
    pharmacy.next("south", "P-2003").unwrap();
    let told = pharmacy.check(&pharmacy.register(), Some(&kept)).unwrap();
    assert!(told.ends_with("\nthis seal answers for the first 5 patients"), "{told}");
}

#[test]
fn breaking_a_patient_who_comes_twice_has_one_place() {
    let pharmacy = four_patients();
    let arm = pharmacy.register().lines().nth(2).unwrap().split(',').nth(3).unwrap().to_owned();
    for hospital in ["north", "south"] {
        let refusal = pharmacy.next(hospital, "P-1001").unwrap_err();
        assert_eq!(refusal, format!("P-1001 has the place 1 of north already: {arm}"));
    }
    assert_eq!(pharmacy.register().lines().count(), 2 + 4);
}

#[test]
fn breaking_a_hospital_a_code_or_a_place_that_the_plan_does_not_have() {
    let pharmacy = Pharmacy::open(&PLAN.replace("places 60", "places 1"));
    let refusal = |hospital, patient| pharmacy.next(hospital, patient).unwrap_err();
    assert_eq!(refusal("west", "P-1"), "west: this hospital is not in the plan");
    assert_eq!(refusal("north", "P,1"), "\"P,1\": a patient has a code, without a comma");
    assert_eq!(refusal("north", ""), "\"\": a patient has a code, without a comma");
    pharmacy.next("north", "P-1").unwrap();
    assert_eq!(refusal("north", "P-2"), "north: the only place of the plan is taken");
}

/// Whoever could change a word of the plan, once the block is known, would choose who receives what.
#[test]
fn breaking_a_plan_or_a_secret_changed_after_the_announcement_is_refused() {
    let mut pharmacy = four_patients();
    let is_refused = |answer: Result<String, String>| {
        let refusal = answer.unwrap_err();
        assert!(refusal.contains("this is not what was announced. Now it is `block "), "{refusal}");
    };
    let register = pharmacy.register();
    pharmacy.plan.arms.reverse();
    is_refused(pharmacy.next("north", "P-1004").map(|entry| entry.arm));
    is_refused(pharmacy.check(&register, None));
    is_refused(start(&pharmacy.plan, &pharmacy.stage.at(""), &pharmacy.fingerprint, &headers()));

    pharmacy.plan.arms.reverse();
    pharmacy.check(&register, None).unwrap();
    fs::remove_file(pharmacy.stage.at(SECRET)).unwrap();
    Secret::make(&pharmacy.stage.at(SECRET)).unwrap();
    is_refused(pharmacy.check(&register, None));
}

#[test]
fn breaking_a_register_that_the_draw_did_not_give_is_refused_at_its_line() {
    let pharmacy = four_patients();
    let register = pharmacy.register();
    let lines: Vec<&str> = register.lines().collect();
    let refusal = |lines: &[&str]| pharmacy.check(&lines.join("\n"), None).unwrap_err();
    let cell = |line: usize, cell: usize| lines[line].split(',').nth(cell).unwrap();

    let (drawn, other) =
        if cell(3, 3) == "surgery" { ("surgery", "exercises") } else { ("exercises", "surgery") };
    let another_arm = lines[3].replace(drawn, other);
    assert_eq!(
        refusal(&[lines[0], lines[1], lines[2], &another_arm]),
        format!("line 4: P-1002: the draw gives {drawn}, and the register says {other}")
    );
    let another_place = lines[3].replace("north,2", "north,3");
    assert_eq!(
        refusal(&[lines[0], lines[1], lines[2], &another_place]),
        "line 4: this is the place 2 of north, and the register says 3"
    );
    let another_patient = lines[2].replace("P-1001", "P-1009");
    let was_changed = |patient: &str| format!("{patient}: a line was changed, moved or taken out");
    assert_eq!(
        refusal(&[lines[0], lines[1], &another_patient]),
        format!("line 3: {}", was_changed("P-1009"))
    );
    // South, taken out from between two of north: only the seal of the next line says it.
    assert_eq!(
        refusal(&[lines[0], lines[1], lines[2], lines[3], lines[5]]),
        format!("line 5: {}", was_changed("P-1003"))
    );
    assert_eq!(refusal(&[lines[0], lines[1], "north,1"]), "line 3: 2 cells, and 5 are expected");
    assert_eq!(refusal(&[lines[1]]), "line 1: this is no register of a trial");
    assert_eq!(refusal(&[lines[0], lines[2]]), format!("line 2: `{}` is expected", lines[1]));
}

/// With the secret, one can write a whole register again, with every seal: two patients change places. The doctors have the seals of before.
#[test]
fn breaking_a_register_written_again_does_not_have_the_seal_that_was_kept() {
    let pharmacy = four_patients();
    let kept = pharmacy.register().lines().nth(4).unwrap().rsplit(',').next().unwrap().to_owned();
    fs::remove_file(pharmacy.stage.at(REGISTER)).unwrap();
    start(&pharmacy.plan, pharmacy.stage.folder(), &pharmacy.fingerprint, &headers()).unwrap();
    for (hospital, patient) in [("north", "P-1002"), ("north", "P-1001"), ("south", "P-2001")] {
        pharmacy.next(hospital, patient).unwrap();
    }
    pharmacy.check(&pharmacy.register(), None).unwrap();
    assert_eq!(
        pharmacy.check(&pharmacy.register(), Some(&kept)).unwrap_err(),
        "no line has this seal: the register was written again, or it is another one"
    );
}

/// The pharmacy did not like its draw, and made another secret and another register: they hold together, and nobody saw them announced.
#[test]
fn breaking_another_draw_in_the_place_of_the_announced_one_is_refused() {
    let (announced, mut other) = (four_patients(), four_patients());
    other.check(&other.register(), None).unwrap();
    other.fingerprint.clone_from(&announced.fingerprint);
    let refusal = other.check(&other.register(), None).unwrap_err();
    assert!(refusal.starts_with("this is not what was announced. Now it is `block "), "{refusal}");
}

/// Whoever tries several blocks before the first patient finds the list that they want.
#[test]
fn breaking_a_register_started_on_another_block_is_refused() {
    let pharmacy = Pharmacy::open(PLAN);
    let other_block = read_headers(&headers()).unwrap()[111].block_hash();
    let register =
        Register::start(&pharmacy.plan, &pharmacy.secret(), &pharmacy.fingerprint, other_block);
    assert_eq!(
        pharmacy.check(&register.unwrap().to_string(), None).unwrap_err(),
        "this register was drawn from another block"
    );
}

#[test]
fn breaking_a_trial_does_not_start_before_its_block_nor_twice() {
    let pharmacy = Pharmacy::open(PLAN);
    let again = start(&pharmacy.plan, pharmacy.stage.folder(), &pharmacy.fingerprint, &headers());
    assert!(again.unwrap_err().ends_with("register.csv: there is something of this name already"));

    let plan = Plan::read(&PLAN.replace("block 110", "block 117")).unwrap();
    assert_eq!(
        block_of(&plan, &headers()).unwrap_err(),
        "too early: wait for block 123, the last one here is 122"
    );
}

#[test]
fn breaking_a_register_that_is_lost_is_not_an_empty_one() {
    let pharmacy = four_patients();
    fs::remove_file(pharmacy.stage.at(REGISTER)).unwrap();
    let refusal = pharmacy.next("north", "P-1001").unwrap_err();
    assert!(refusal.contains("register.csv: "), "{refusal}");
    assert!(!pharmacy.stage.at(REGISTER).exists());
}

#[test]
fn breaking_a_plan_that_says_too_little_or_too_much_is_refused() {
    let refusal = |text: &str| Plan::read(text).unwrap_err();
    let changed = |from: &str, to: &str| refusal(&PLAN.replace(from, to));
    assert_eq!(changed("places 60", "seats 60"), "line 8: `seats` is no word of a plan");
    assert_eq!(changed("places 60", "places many"), "`many`: a whole number is expected");
    assert_eq!(changed("places 60", "places 0"), "places: from 1 to 100000 in each hospital");
    assert_eq!(changed("places 60", ""), "the plan has no line `places`");
    assert_eq!(changed("network regtest", "block 111"), "the plan has no line `network`");
    assert_eq!(changed("places 60", "places 60\nblock 111"), "the plan has two lines `block`");
    assert_eq!(
        changed("hospital south", "hospital North"),
        "line 7: `hospital North` is there twice"
    );
    assert_eq!(changed("arm surgery", "arm a,b"), "`a,b`: an arm or a hospital has no comma");
    assert_eq!(changed("arm surgery", "arm"), "line 4: nothing is said after `arm`");
    let too_few = "a trial has two arms or more, and a hospital or more";
    assert_eq!(changed("arm surgery", ""), too_few);
    assert_eq!(refusal("trial a\nnetwork regtest\nblock 1\nplaces 9\narm a\narm b"), too_few);
}

#[test]
fn neutral_the_ends_of_the_lines_do_not_change_the_plan() {
    let windows = format!("\u{feff}{}\r\n\r\n", PLAN.trim_end().replace('\n', "\r\n"));
    assert_eq!(Plan::read(&windows), Plan::read(PLAN));
}

/// One hospital recruits fast and the other slowly: neither moves the list of the other.
#[test]
fn neutral_the_patients_of_a_hospital_change_nothing_in_another() {
    let pharmacy = Pharmacy::open(PLAN);
    let mut arms = Vec::new();
    for patient in 0..20 {
        for other in 0..patient % 3 {
            pharmacy.next("south", &format!("S{patient}-{other}")).unwrap();
        }
        arms.push(pharmacy.next("north", &format!("N{patient}")).unwrap().arm);
    }
    let secret = pharmacy.secret();
    let register = Register::read(&pharmacy.plan, &secret, &pharmacy.register()).unwrap();
    assert_eq!(register.arms_of_hospital("north")[..20], arms);
}

#[test]
fn inverse_a_register_is_read_as_it_was_written() {
    let pharmacy = four_patients();
    let (secret, text) = (pharmacy.secret(), pharmacy.register());
    assert_eq!(Register::read(&pharmacy.plan, &secret, &text).unwrap().to_string(), text);
}

/// If the trial stops early, wherever it stops, the arms can be compared.
#[test]
fn derived_the_arms_stay_as_many_all_along_the_list() {
    let plan = PLAN.replace("arm surgery", "arm surgery\narm rest").replace("60", "1000");
    let pharmacy = Pharmacy::open(&plan);
    let secret = pharmacy.secret();
    let register = Register::read(&pharmacy.plan, &secret, &pharmacy.register()).unwrap();
    for hospital in &pharmacy.plan.hospitals {
        let arms = register.arms_of_hospital(hospital);
        assert_eq!(arms.len(), 1_000);
        for end in 0..=arms.len() {
            let counts = pharmacy.plan.arms.iter().map(|arm| {
                let arm = arm.as_str();
                arms[..end].iter().filter(|given| **given == arm).count()
            });
            let counts: Vec<usize> = counts.collect();
            let spread = counts.iter().max().unwrap() - counts.iter().min().unwrap();
            assert!(spread <= 3, "{hospital}, {end} patients: {counts:?}");
        }
    }
    assert_ne!(register.arms_of_hospital("north"), register.arms_of_hospital("south"));
}

/// With runs of one size, whoever counts knows the last patient of each. Here the runs of four and of six are mixed: no size cuts the list
/// in runs that are all even. Each draw is another one, and one alone may look even by chance: ten are counted together.
#[test]
fn derived_nobody_can_tell_where_a_run_ends() {
    const DRAWS: usize = 10;
    let (mut runs, mut even_runs) = ([0; 2], [0; 2]);
    for _ in 0..DRAWS {
        let pharmacy = Pharmacy::open(&PLAN.replace("60", "1000"));
        let secret = pharmacy.secret();
        let register = Register::read(&pharmacy.plan, &secret, &pharmacy.register()).unwrap();
        let arms = register.arms_of_hospital("north");
        for (place, size) in [4, 6].into_iter().enumerate() {
            let is_even =
                |run: &[&str]| 2 * run.iter().filter(|arm| **arm == "surgery").count() == size;
            runs[place] += arms.len() / size;
            even_runs[place] += arms.chunks_exact(size).filter(|run| is_even(run)).count();
        }
    }
    for (even, all) in even_runs.into_iter().zip(runs) {
        assert!(even < all * 3 / 4, "{even} of {all}");
    }
}

#[test]
fn derived_two_people_who_ask_at_the_same_moment_have_two_places() {
    let pharmacy = Pharmacy::open(PLAN);
    thread::scope(|scope| {
        for person in 0..8 {
            let pharmacy = &pharmacy;
            scope.spawn(move || pharmacy.next("north", &format!("P-{person}")).unwrap());
        }
    });
    let secret = pharmacy.secret();
    let register = Register::read(&pharmacy.plan, &secret, &pharmacy.register()).unwrap();
    let places: BTreeSet<usize> = register.entries.iter().map(|entry| entry.place).collect();
    assert_eq!(places, (1..=8).collect());
}
