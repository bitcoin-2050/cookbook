//! What to put in a pack of a given size, so that people open it the most.
//!
//! To take the best first, for the room that each takes, gives a good pack, and not always the best one: a large map may leave a hole at the end,
//! where three small ones would have served more. So a content that does not fit is tried both ways: a pack with it, and a pack without.
//! `best_order` tells each time the most that can be hoped for, and what cannot beat the best pack found so far is not tried.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BinaryHeap;
use std::mem::replace;

use crate::order::{Group, NoOrder, Thing, best_order, best_that_fit, those_that_fit};

/// How many contents are looked at in all: a second of work, three for five thousand that hang together. A guide of thirty contents takes a
/// hundredth of it.
const MOST_LOOKS: usize = 300_000;

#[derive(Debug, PartialEq, Eq)]
pub struct Pack {
    /// Their places in the list, each after those that it needs.
    pub contents: Vec<usize>,
    /// All that it brings: how many times people opened it, for the pages of a guide.
    pub brings: i64,
    /// Its size: kilobytes for a guide, hours for a list of tasks.
    pub takes: i64,
    /// No pack of this size brings more. When this is the same as `brings`, there is no better one.
    pub most_that_one_brings: i64,
}

/// The contents that bring the most in this room, each with those that it needs. The room is in the unit of what they take.
pub fn pack(contents: &[Thing], room: i64) -> Result<Pack, NoOrder> {
    let mut best = best_that_fit(contents, room)?;
    let mut search = Search::new(contents, room);
    // The choices that were not tried yet, and the most that each can give: the one that promises the most comes first.
    let mut to_try = BinaryHeap::from([(i64::MAX, vec![Fate::Open; contents.len()])]);
    let mut not_tried = None;
    while let Some((hope, choice)) = to_try.pop() {
        if hope <= search.brings(&best) {
            break; // and all the others promise less
        }
        if search.looks_left == 0 {
            not_tried = Some(hope);
            break;
        }
        let Some(look) = search.look_at(&choice)? else { continue };
        if search.brings(&look.chosen) > search.brings(&best) {
            best = look.chosen;
        }
        if let Some(place) = look.does_not_fit {
            let hope = hope.min(look.hope);
            to_try.push((hope, search.with(&choice, place)));
            to_try.push((hope, search.without(&choice, place)));
        }
    }
    let brings = search.brings(&best);
    Ok(Pack {
        brings,
        takes: best.iter().map(|&place| contents[place].takes).sum(),
        most_that_one_brings: not_tried.unwrap_or(brings),
        contents: search.each_after_its_needs(&best)?,
    })
}

/// What a choice says of each content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fate {
    Open,
    In,
    Out,
}

struct Look {
    /// No pack that follows this choice brings more.
    hope: i64,
    /// A good one that follows it.
    chosen: Vec<usize>,
    /// One to try both ways. `None` when nothing better follows this choice.
    does_not_fit: Option<usize>,
}

struct Search<'contents> {
    contents: &'contents [Thing],
    needed_by: Vec<Vec<usize>>,
    room: i64,
    looks_left: usize,
}

impl<'contents> Search<'contents> {
    /// The needs were checked before.
    fn new(contents: &'contents [Thing], room: i64) -> Self {
        let mut needed_by = vec![Vec::new(); contents.len()];
        for (place, content) in contents.iter().enumerate() {
            content.needs.iter().for_each(|&need| needed_by[need].push(place));
        }
        Self { contents, needed_by, room, looks_left: MOST_LOOKS }
    }

    fn brings(&self, chosen: &[usize]) -> i64 {
        chosen.iter().map(|&place| self.contents[place].brings).sum()
    }

    fn takes(&self, chosen: &[usize]) -> i64 {
        chosen.iter().map(|&place| self.contents[place].takes).sum()
    }

    /// `None` when there is no room for what is in.
    fn look_at(&mut self, choice: &[Fate]) -> Result<Option<Look>, NoOrder> {
        let places = |fate| -> Vec<usize> {
            (0..choice.len()).filter(|&place| choice[place] == fate).collect()
        };
        let (mut chosen, open) = (places(Fate::In), places(Fate::Open));
        let (brings, room) = (self.brings(&chosen), self.room - self.takes(&chosen));
        if room < 0 {
            return Ok(None);
        }
        let list = self.list_of(&open);
        let groups = best_order(&list)?;
        // Many contents that hang together take longer to put in order.
        self.looks_left = self.looks_left.saturating_sub(1 + open.len() * (1 + open.len() / 500));

        chosen.extend(those_that_fit(&list, &groups, room).into_iter().map(|place| open[place]));
        let Some((group, most)) = first_too_large(&groups, room) else {
            return Ok(Some(Look { hope: self.brings(&chosen), chosen, does_not_fit: None }));
        };
        let hope = brings + most;

        // One that has no room at all with its needs, or the one that cuts the group in two halves.
        let halves = group.members.iter().map(|&place| {
            let takes =
                self.takes(&self.linked(open[place], choice, |one| &self.contents[one].needs));
            (takes <= room, (2 * takes - group.takes).abs(), open[place])
        });
        let does_not_fit = halves.min().map(|(.., place)| place);
        Ok(Some(Look { hope, chosen, does_not_fit }))
    }

    fn with(&self, choice: &[Fate], place: usize) -> Vec<Fate> {
        let its_needs = self.linked(place, choice, |one| &self.contents[one].needs);
        changed(choice, &its_needs, Fate::In)
    }

    fn without(&self, choice: &[Fate], place: usize) -> Vec<Fate> {
        let those_that_need_it = self.linked(place, choice, |one| &self.needed_by[one]);
        changed(choice, &those_that_need_it, Fate::Out)
    }

    /// `start`, and all that is found from there among those that are open.
    fn linked<'links>(
        &self,
        start: usize,
        choice: &[Fate],
        links_of: impl Fn(usize) -> &'links Vec<usize>,
    ) -> Vec<usize> {
        let mut is_seen = vec![false; self.contents.len()];
        let (mut found, mut to_visit) = (Vec::new(), vec![start]);
        while let Some(place) = to_visit.pop() {
            if choice[place] == Fate::Open && !replace(&mut is_seen[place], true) {
                found.push(place);
                to_visit.extend(links_of(place));
            }
        }
        found
    }

    /// These contents alone, when what they need besides is in the pack already.
    fn list_of(&self, places: &[usize]) -> Vec<Thing> {
        let mut new_place = vec![None; self.contents.len()];
        for (new, &place) in places.iter().enumerate() {
            new_place[place] = Some(new);
        }
        let alone = |&place: &usize| {
            let Thing { brings, takes, needs } = &self.contents[place];
            let needs = needs.iter().filter_map(|&need| new_place[need]).collect();
            Thing { brings: *brings, takes: *takes, needs }
        };
        places.iter().map(alone).collect()
    }

    fn each_after_its_needs(&self, chosen: &[usize]) -> Result<Vec<usize>, NoOrder> {
        let groups = best_order(&self.list_of(chosen))?;
        Ok(groups.iter().flat_map(|group| &group.members).map(|&place| chosen[place]).collect())
    }
}

fn changed(choice: &[Fate], places: &[usize], fate: Fate) -> Vec<Fate> {
    let mut choice = choice.to_vec();
    for &place in places {
        choice[place] = fate;
    }
    choice
}

/// The first group that has no room once all those before it are in, and the most that this room can bring: as if this group could be cut
/// anywhere.
fn first_too_large(groups: &[Group], room: i64) -> Option<(&Group, i64)> {
    let (mut brings, mut left) = (0, room);
    for group in groups.iter().take_while(|group| group.brings > 0) {
        if group.takes > left {
            let part = i128::from(group.brings) * i128::from(left) / i128::from(group.takes);
            return Some((group, brings + i64::try_from(part).unwrap_or(group.brings)));
        }
        brings += group.brings;
        left -= group.takes;
    }
    None
}
