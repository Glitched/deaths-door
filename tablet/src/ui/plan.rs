//! A game being set up: who plays, where they sit, and what goes in the bag.
//! Kept on the tablet until it is dealt, and saved, so nothing typed is lost.

use std::collections::BTreeMap;
use std::path::Path;

use deaths_door::character::Character;
use deaths_door::character_type::CharacterType;
use deaths_door::script_name::ScriptName;
use deaths_door::scripts::get_script_by_name;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use super::turn::polish;
use crate::link::Request;
use crate::settings;

pub const FEWEST: usize = 5;
pub const MOST: usize = 15;
/// Longer names can't be read round a full table.
pub const LONGEST: usize = 20;
/// From this many players on, the Demon is told three characters to claim.
const BLUFFS_FROM: usize = 7;
const FILE: &str = "setup.json";

pub const TYPES: [CharacterType; 4] = [
    CharacterType::Townsfolk,
    CharacterType::Outsider,
    CharacterType::Minion,
    CharacterType::Demon,
];

/// "Outsider", "Outsiders". The Townsfolk are always plural.
pub fn type_name(kind: usize, count: usize) -> &'static str {
    match (kind, count) {
        (0, _) => "Townsfolk",
        (1, 1) => "Outsider",
        (1, _) => "Outsiders",
        (2, 1) => "Minion",
        (2, _) => "Minions",
        (_, 1) => "Demon",
        _ => "Demons",
    }
}

/// How many of each type a game has, before any character changes it.
pub fn split(players: usize) -> [usize; 4] {
    match players {
        0..5 => [0; 4],
        5 => [3, 0, 1, 1],
        6 => [3, 1, 1, 1],
        _ => {
            let step = (players.min(MOST) - 7) / 3;
            [5 + 2 * step, (players.min(MOST) - 7) % 3, 1 + step, 1]
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Serialize, Deserialize)]
pub enum Step {
    #[default]
    Script,
    Players,
    Characters,
    Seats,
}

/// Who plays, clockwise.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Table {
    pub names: Vec<String>,
    /// As many as are expected, and never fewer than there are names.
    pub seats: usize,
}

impl Default for Table {
    fn default() -> Self {
        Self {
            names: Vec::new(),
            seats: 12,
        }
    }
}

impl Table {
    pub fn of(names: Vec<String>) -> Self {
        Self {
            seats: names.len().clamp(FEWEST, MOST),
            names,
        }
    }

    /// Where someone of this name sits, in any case.
    pub fn seat(&self, name: &str) -> Option<usize> {
        let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
        self.names.iter().position(|n| same(n, name))
    }

    /// `typed` as a name for a new player, or for the one in the seat being
    /// changed. Otherwise, why not.
    pub fn name(&self, typed: &str, changing: Option<usize>) -> Result<String, String> {
        let words: Vec<&str> = typed.split_whitespace().collect();
        let name = words.join(" ");
        if name.is_empty() {
            return Err("Type a name first.".into());
        }
        if changing.is_none() && self.names.len() >= MOST {
            return Err("15 players is the most. Remove one first.".into());
        }
        match self.seat(&name).filter(|seat| Some(*seat) != changing) {
            Some(seat) => Err(format!(
                "{} is already in seat {}. Add an initial.",
                self.names[seat],
                seat + 1
            )),
            None => Ok(name),
        }
    }

    pub fn add(&mut self, name: String) {
        self.names.push(name);
        self.seats = self.seats.max(self.names.len());
    }

    /// Move a player, and those in between along by one. Round a full table
    /// that is the shorter way.
    pub fn shift(&mut self, from: usize, to: usize) {
        let count = self.names.len();
        if from == to || from >= count || to >= count {
            return;
        }
        let ahead = (to + count - from) % count;
        let forwards = if self.seats <= count {
            ahead <= count / 2
        } else {
            to > from
        };
        let mut at = from;
        while at != to {
            let next = (at + if forwards { 1 } else { count - 1 }) % count;
            self.names.swap(at, next);
            at = next;
        }
    }
}

/// The characters to deal.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bag {
    pub characters: Vec<String>,
    /// Who the Drunk, or the Lunatic, thinks they are.
    pub believes: BTreeMap<String, String>,
    pub bluffs: Vec<String>,
}

/// The characters of a script, by the name the server has for it.
pub fn cast(script: ScriptName) -> &'static [Character] {
    get_script_by_name(script.value()).map_or(&[], |script| &script.characters)
}

fn kind(cast: &[Character], name: &str) -> Option<usize> {
    let character = cast.iter().find(|c| c.name == name)?;
    TYPES.iter().position(|kind| *kind == character.category)
}

/// How many Outsiders a character adds or takes away: what its rule has in
/// brackets, such as "[-1 or +1 Outsider]".
fn outsiders(character: &Character) -> Vec<isize> {
    let rule = character.description.split_once('[');
    let Some((_, rule)) = rule.filter(|(_, rule)| rule.contains("Outsider")) else {
        return Vec::new();
    };
    let words = rule.split_whitespace();
    words.filter_map(|word| word.parse().ok()).collect()
}

/// The type the character believes they are, if they don't know who they are.
fn believes_a(character: &Character) -> Option<CharacterType> {
    (!character.is_dealt()).then_some(match character.name.as_str() {
        "Lunatic" => CharacterType::Demon,
        _ => CharacterType::Townsfolk,
    })
}

fn random(below: usize) -> usize {
    // The low half of a random ID is random but for its top two bits.
    let number = Uuid::new_v4().as_u64_pair().1 & u64::from(u32::MAX);
    number as usize % below.max(1)
}

fn take_random<T>(from: &mut Vec<T>) -> Option<T> {
    (!from.is_empty()).then(|| from.swap_remove(random(from.len())))
}

impl Bag {
    pub fn have(&self, cast: &[Character]) -> [usize; 4] {
        let mut have = [0; 4];
        for name in &self.characters {
            if let Some(kind) = kind(cast, name) {
                have[kind] += 1;
            }
        }
        have
    }

    /// Every count of each type that these characters allow.
    fn allowed(&self, cast: &[Character], players: usize) -> Vec<[usize; 4]> {
        let most = cast
            .iter()
            .filter(|c| c.category == CharacterType::Outsider)
            .count();
        let base = split(players);
        let good = base[0] + base[1];
        let changes = cast
            .iter()
            .filter(|c| self.characters.contains(&c.name))
            .map(outsiders)
            .filter(|changes| !changes.is_empty());
        let mut counts = vec![base[1] as isize];
        for changes in changes {
            let after = |count: &isize| changes.iter().map(|c| count + c).collect::<Vec<_>>();
            counts = counts.iter().flat_map(after).collect();
        }
        let possible = |count: &isize| (0..=most.min(good) as isize).contains(count);
        if counts.iter().any(possible) {
            counts.retain(possible);
        }
        let limit = |count: isize| count.clamp(0, most.min(good) as isize) as usize;
        let mut allowed: Vec<_> = counts
            .into_iter()
            .map(|count| [good - limit(count), limit(count), base[2], base[3]])
            .collect();
        allowed.dedup();
        allowed
    }

    /// How many of each type there should be. Where the storyteller has a
    /// choice, what is nearest to the bag.
    pub fn need(&self, cast: &[Character], players: usize) -> [usize; 4] {
        let have = self.have(cast);
        let away = |need: &[usize; 4]| need[1].abs_diff(have[1]) + need[0].abs_diff(have[0]);
        let allowed = self.allowed(cast, players);
        allowed.into_iter().min_by_key(away).unwrap_or_default()
    }

    /// What characters in the bag do to it, to tell the storyteller.
    pub fn notes(&self, cast: &[Character]) -> Vec<String> {
        let held = cast.iter().filter(|c| self.characters.contains(&c.name));
        held.filter_map(|character| {
            let name = &character.name;
            Some(match outsiders(character).as_slice() {
                [] => return None,
                [1] => format!("The {name} swaps a Townsfolk for an Outsider."),
                [2] => format!("The {name} swaps two Townsfolk for two Outsiders."),
                [-1] => format!("The {name} swaps an Outsider for a Townsfolk."),
                _ => format!("The {name} adds or removes one Outsider."),
            })
        })
        .collect()
    }

    /// Those in the bag who don't know who they are.
    pub fn unaware(&self, cast: &'static [Character]) -> Vec<&'static Character> {
        let held = cast.iter().filter(|c| self.characters.contains(&c.name));
        held.filter(|c| !c.is_dealt()).collect()
    }

    /// Who `unaware` could believe they are.
    pub fn beliefs(&self, cast: &'static [Character], unaware: &str) -> Vec<&'static Character> {
        let kind = cast.iter().find(|c| c.name == unaware);
        let kind = kind.and_then(believes_a);
        let free = cast.iter().filter(|c| Some(c.category) == kind);
        // The Lunatic may think they are the very Demon who is in play.
        free.filter(|c| unaware == "Lunatic" || !self.characters.contains(&c.name))
            .collect()
    }

    /// The good characters nobody has, for the Demon to claim. Nobody can
    /// claim to be the Drunk or the Lunatic, who don't know that they are.
    pub fn free(&self, cast: &'static [Character]) -> Vec<&'static Character> {
        let believed = |name: &String| self.believes.values().any(|b| b == name);
        cast.iter()
            .filter(|c| c.is_dealt() && matches!(kind(cast, &c.name), Some(0 | 1)))
            .filter(|c| !self.characters.contains(&c.name) && !believed(&c.name))
            .collect()
    }

    /// Put a character in the bag, or take it out.
    pub fn toggle(&mut self, name: &str) {
        match self.characters.iter().position(|c| c == name) {
            Some(at) => {
                self.characters.remove(at);
            }
            None => self.characters.push(name.to_string()),
        }
        self.tidy();
    }

    pub fn believe(&mut self, unaware: &str, name: &str) {
        self.believes.insert(unaware.into(), name.into());
        self.tidy();
    }

    /// A fourth bluff replaces the first.
    pub fn bluff(&mut self, name: &str) {
        match self.bluffs.iter().position(|b| b == name) {
            Some(at) => {
                self.bluffs.remove(at);
            }
            None => self.bluffs.push(name.to_string()),
        }
        if self.bluffs.len() > 3 {
            self.bluffs.remove(0);
        }
    }

    /// Nobody can be believed in, or claimed, who is in the bag.
    fn tidy(&mut self) {
        let held = &self.characters;
        self.believes
            .retain(|who, name| held.contains(who) && (who == "Lunatic" || !held.contains(name)));
        let believed: Vec<&String> = self.believes.values().collect();
        self.bluffs
            .retain(|b| !held.contains(b) && !believed.contains(&b));
    }

    /// Fill what is missing at random, keeping everything already chosen.
    pub fn fill(&mut self, cast: &'static [Character], players: usize) {
        // Those that change the count come first.
        for kind_ in [3, 2, 1, 0] {
            // Where the storyteller has a choice of how many Outsiders, so has this.
            let have = self.have(cast);
            let mut counts = self.allowed(cast, players);
            counts.retain(|count| count[0] >= have[0] && count[1] >= have[1]);
            let outsiders = take_random(&mut counts).filter(|_| kind_ == 1);
            loop {
                let need = outsiders.unwrap_or_else(|| self.need(cast, players));
                if self.have(cast)[kind_] >= need[kind_] {
                    break;
                }
                let mut choices: Vec<&Character> = cast
                    .iter()
                    .filter(|c| kind(cast, &c.name) == Some(kind_))
                    .filter(|c| !self.characters.contains(&c.name))
                    .filter(|c| self.leaves_room(cast, players, c))
                    .collect();
                // Chosen as a bluff or a belief, so only if nobody else is left.
                let claimed = |c: &&Character| {
                    self.bluffs.contains(&c.name) || self.believes.values().any(|b| *b == c.name)
                };
                if !choices.iter().all(claimed) {
                    choices.retain(|c| !claimed(c));
                }
                let Some(choice) = take_random(&mut choices) else {
                    break;
                };
                self.characters.push(choice.name.clone());
            }
        }
        self.tidy();
        for unaware in self.unaware(cast) {
            if !self.believes.contains_key(&unaware.name) {
                let mut choices = self.beliefs(cast, &unaware.name);
                choices.retain(|c| !self.characters.contains(&c.name));
                choices.retain(|c| !self.bluffs.contains(&c.name));
                choices.retain(|c| !self.believes.values().any(|b| *b == c.name));
                if let Some(choice) = take_random(&mut choices) {
                    self.believe(&unaware.name, &choice.name);
                }
            }
        }
        let mut choices = self.free(cast);
        choices.retain(|c| !self.bluffs.contains(&c.name));
        while needs_bluffs(players) && self.bluffs.len() < 3 {
            let Some(choice) = take_random(&mut choices) else {
                break;
            };
            self.bluffs.push(choice.name.clone());
        }
    }

    /// Adding `character` wouldn't leave too many of any type.
    fn leaves_room(&self, cast: &[Character], players: usize, character: &Character) -> bool {
        let mut with = self.clone();
        with.characters.push(character.name.clone());
        let have = with.have(cast);
        let fits = |need: &[usize; 4]| have.iter().zip(need).all(|(have, need)| have <= need);
        with.allowed(cast, players).iter().any(fits)
    }

    /// What to add or remove, as "add 2 Townsfolk", for each type that is off.
    pub fn off(&self, cast: &[Character], players: usize) -> Vec<(usize, String)> {
        let (have, need) = (self.have(cast), self.need(cast, players));
        let off = (0..TYPES.len()).filter(|kind| have[*kind] != need[*kind]);
        off.map(|kind| {
            let count = have[kind].abs_diff(need[kind]);
            let what = if have[kind] < need[kind] {
                "add"
            } else {
                "remove"
            };
            (kind, format!("{what} {count} {}", type_name(kind, count)))
        })
        .collect()
    }

    /// Everything that is off: "Add 2 Townsfolk", "1 Minion".
    pub fn all_off(&self, cast: &[Character], players: usize) -> Vec<String> {
        let mut said = String::new();
        let mut parts = Vec::new();
        for (_, part) in self.off(cast, players) {
            let (what, rest) = part.split_once(' ').unwrap_or_default();
            if said == what {
                parts.push(rest.to_string());
            } else {
                parts.push(capital(&part));
                said = what.to_string();
            }
        }
        parts
    }

    /// The Demon has enough of them to claim.
    pub fn has_bluffs(&self, players: usize) -> bool {
        !needs_bluffs(players) || self.bluffs.len() == 3
    }

    /// The same cards would be dealt.
    fn deals_like(&self, other: &Self) -> bool {
        let sorted = |bag: &Self| {
            let mut characters = bag.characters.clone();
            characters.sort();
            characters
        };
        sorted(self) == sorted(other) && self.believes == other.believes
    }

    /// What still has to be chosen before it can be dealt.
    pub fn missing(&self, cast: &'static [Character], players: usize) -> Option<String> {
        if let Some((_, off)) = self.off(cast, players).first() {
            return Some(capital(off));
        }
        let mut unaware = self.unaware(cast).into_iter();
        if let Some(who) = unaware.find(|c| !self.believes.contains_key(&c.name)) {
            return Some(format!("Choose who the {} thinks they are", who.name));
        }
        let more = 3 - self.bluffs.len();
        (!self.has_bluffs(players)).then(|| match more {
            1 => "Choose 1 more bluff".into(),
            _ => format!("Choose {more} more bluffs"),
        })
    }
}

pub fn needs_bluffs(players: usize) -> bool {
    players >= BLUFFS_FROM
}

pub fn capital(text: &str) -> String {
    let mut letters = text.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

/// The game dealt from a plan, until its first night begins.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dealt {
    pub game: Uuid,
    /// Who has seen their character.
    pub seen: Vec<String>,
    /// Its first night began, so the next game starts afresh.
    #[serde(default)]
    pub begun: bool,
    names: Vec<String>,
    script: ScriptName,
    bag: Bag,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Plan {
    pub step: Step,
    pub script: ScriptName,
    pub table: Table,
    /// One for each script, so that looking at another loses nothing.
    bags: BTreeMap<String, Bag>,
    pub dealt: Option<Dealt>,
}

impl Default for Plan {
    fn default() -> Self {
        Self {
            step: Step::Script,
            script: ScriptName::TroubleBrewing,
            table: Table::default(),
            bags: BTreeMap::new(),
            dealt: None,
        }
    }
}

impl Plan {
    /// The one being worked on, if there is one.
    pub fn load(folder: &Path) -> Option<Self> {
        settings::load(folder, FILE)
    }

    pub fn save(&self, folder: &Path) {
        if let Err(error) = settings::save(folder, FILE, self) {
            eprintln!("deaths-door: can't save the new game: {error}");
        }
    }

    pub fn forget(folder: &Path) {
        let _ = std::fs::remove_file(folder.join(FILE));
    }

    /// Nothing worth keeping was entered yet.
    pub fn is_untouched(&self) -> bool {
        self.table.names.is_empty() && self.bags.is_empty()
    }

    pub fn cast(&self) -> &'static [Character] {
        cast(self.script)
    }

    pub fn players(&self) -> usize {
        self.table.names.len()
    }

    pub fn bag(&self) -> Bag {
        let bag = self.bags.get(self.script.value());
        bag.cloned().unwrap_or_default()
    }

    pub fn bag_mut(&mut self) -> &mut Bag {
        let script = self.script.value().to_string();
        self.bags.entry(script).or_default()
    }

    /// The way to a step is open.
    pub fn reaches(&self, step: Step, game: Option<Uuid>) -> bool {
        match step {
            Step::Script | Step::Players => true,
            Step::Characters => self.players() >= FEWEST,
            Step::Seats => self.still_dealt(game) && self.bag().has_bluffs(self.players()),
        }
    }

    /// The game being played was dealt from this, and only seats, spelling, and
    /// bluffs changed since.
    pub fn still_dealt(&self, game: Option<Uuid>) -> bool {
        self.dealt.as_ref().is_some_and(|dealt| {
            let mut now: Vec<&String> = self.table.names.iter().collect();
            let mut then: Vec<&String> = dealt.names.iter().collect();
            now.sort();
            then.sort();
            Some(dealt.game) == game
                && dealt.script == self.script
                && dealt.bag.deals_like(&self.bag())
                && now == then
        })
    }

    pub fn deal(&self) -> Request {
        let bag = self.bag();
        let mut body = json!({
            "script_name": self.script.value(),
            "players": self.table.names,
            "characters": bag.characters,
            "believes": bag.believes,
        });
        if needs_bluffs(self.players()) {
            body["bluffs"] = json!(bag.bluffs);
        }
        Request::new("/game/deal", body)
    }

    pub fn was_dealt(&mut self, game: Uuid) {
        self.dealt = Some(Dealt {
            game,
            seen: Vec::new(),
            begun: false,
            names: self.table.names.clone(),
            script: self.script,
            bag: self.bag(),
        });
        self.step = Step::Seats;
    }

    /// Its first night began, or didn't after all.
    pub fn begin(&mut self, begun: bool) {
        if let Some(dealt) = &mut self.dealt {
            dealt.begun = begun;
        }
    }

    pub fn is_begun(&self) -> bool {
        self.dealt.as_ref().is_some_and(|dealt| dealt.begun)
    }

    /// Tell a game that was already dealt of other bluffs, once there are enough.
    pub fn claim(&mut self, game: Option<Uuid>) -> Option<Request> {
        let bluffs = self.bag().bluffs;
        let ready = self.still_dealt(game) && bluffs.len() == 3;
        let dealt = self.dealt.as_mut().filter(|_| ready)?;
        if dealt.bag.bluffs == bluffs {
            return None;
        }
        dealt.bag.bluffs.clone_from(&bluffs);
        Some(Request::new("/game/bluffs", json!({ "bluffs": bluffs })))
    }

    /// Change the table. If the game was dealt already, this is what tells it:
    /// a new name or new seats don't need another deal.
    pub fn seat(&mut self, table: Table, game: Option<Uuid>) -> Option<Request> {
        let dealt = self.still_dealt(game);
        let old = std::mem::replace(&mut self.table, table);
        let dealt = self.dealt.as_mut().filter(|_| dealt)?;
        let new = &self.table.names;
        if *new == old.names {
            return None;
        }
        let mut changed = old.names.iter().zip(new).filter(|(old, new)| old != new);
        if new.len() == old.names.len()
            && let (Some((was, is)), None) = (changed.next(), changed.next())
        {
            for name in dealt.names.iter_mut().chain(&mut dealt.seen) {
                if name == was {
                    name.clone_from(is);
                }
            }
            let body = json!({ "name": was, "new_name": is });
            return Some(Request::new("/players/rename", body));
        }
        self.still_dealt(game)
            .then(|| Request::new("/players/reorder", json!({ "names": self.table.names })))
    }

    /// Take over the players of a dealt game as the server has them, unless the
    /// plan has moved on. A name in place of another is a new spelling.
    pub fn follow(&mut self, names: Vec<String>, game: Uuid) {
        if !self.still_dealt(Some(game)) || names == self.table.names {
            return;
        }
        let Some(dealt) = &mut self.dealt else { return };
        let mut gone = dealt.names.iter().filter(|n| !names.contains(n));
        let mut new = names.iter().filter(|n| !dealt.names.contains(n));
        if let (Some(was), Some(is), None, None) =
            (gone.next(), new.next(), gone.next(), new.next())
            && let Some(seen) = dealt.seen.iter_mut().find(|seen| *seen == was)
        {
            seen.clone_from(is);
        }
        dealt.names.clone_from(&names);
        self.table.seats = names.len();
        self.table.names = names;
    }

    /// Who hasn't seen their character, in the order the tablet goes round.
    pub fn waiting(&self) -> Vec<String> {
        let seen = self.dealt.as_ref().map_or(&[][..], |d| &d.seen);
        let names = self.table.names.iter();
        names.filter(|n| !seen.contains(n)).cloned().collect()
    }

    /// Who looks next once `name` has: whoever is left, going on round the table.
    pub fn after(&self, name: &str) -> Option<String> {
        let names = &self.table.names;
        let at = names.iter().position(|n| n == name).map_or(0, |at| at + 1);
        let waiting = self.waiting();
        let mut round = names.iter().cycle().skip(at).take(names.len());
        round.find(|n| *n != name && waiting.contains(n)).cloned()
    }

    /// They haven't looked after all.
    pub fn has_not_seen(&mut self, name: &str) {
        if let Some(dealt) = &mut self.dealt {
            dealt.seen.retain(|seen| seen != name);
        }
    }

    pub fn has_seen(&mut self, name: &str) {
        if let Some(dealt) = &mut self.dealt
            && !dealt.seen.iter().any(|seen| seen == name)
        {
            dealt.seen.push(name.to_string());
        }
    }
}

/// Who played before, from the server's list of games.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Regulars {
    /// By name, the most frequent if there are many.
    pub names: Vec<String>,
    /// The last game's players, in their seats.
    pub last: Vec<String>,
}

impl Regulars {
    /// From the reply of `GET /game/list`, the most recent game first.
    pub fn from_games(list: &Value) -> Self {
        const MANY: usize = 20;
        let games = list["games"].as_array().into_iter().flatten();
        let games: Vec<Vec<String>> = games
            .map(|game| {
                let players = game["players"].as_array().into_iter().flatten();
                players.filter_map(|p| Some(p.as_str()?.into())).collect()
            })
            .collect();
        let mut counts: Vec<(String, usize)> = Vec::new();
        for name in games.iter().flatten() {
            match counts.iter_mut().find(|(known, _)| known == name) {
                Some((_, count)) => *count += 1,
                None => counts.push((name.clone(), 1)),
            }
        }
        // Equally frequent ones stay in the order of how recently they played.
        counts.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        counts.truncate(MANY);
        let mut names: Vec<String> = counts.into_iter().map(|(name, _)| name).collect();
        names.sort_by_key(|name| name.to_lowercase());
        let last = games.into_iter().find(|players| !players.is_empty());
        let mut last = last.unwrap_or_default();
        last.truncate(MOST);
        Self { names, last }
    }
}

/// A character's rule, as it is shown while choosing.
pub fn rule(character: &Character) -> String {
    polish(&character.description)
        .replace(['[', ']'], "")
        .trim()
        .to_string()
}
