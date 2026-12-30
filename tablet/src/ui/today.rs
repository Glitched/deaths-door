//! The day, without drawing it: which page it is on, what to say aloud, how a
//! count is going, and what the votes come to.

use deaths_door::character_type::CharacterType;
use deaths_door::game_state::{ExecutionResult, Nomination, NominationOutcome, Phase};
use deaths_door::player::PlayerOut;
use deaths_door::routes::game::{GameStateBase, GameStateResponse};
use deaths_door::vote::VoteInProgress;

use super::plan::capital;
use super::turn::{self, is_evil, list, player};

/// Where the storyteller has gone. The server's state decides the rest.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum View {
    Dawn,
    #[default]
    Town,
    Nominate,
    /// What the last vote came to.
    Counted,
    Sundown,
}

/// What the screen shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Page {
    Dawn,
    Town,
    Nominate,
    /// Hands are being counted.
    Count,
    /// The last vote was recorded.
    Counted,
    Sundown,
    /// Changing whose hands were up in an earlier vote.
    Recount,
    /// The day is over, with or without an execution.
    Result,
}

impl Page {
    /// Whether somebody may just have died, so the game may be over.
    pub fn settles(self) -> bool {
        matches!(self, Self::Dawn | Self::Town | Self::Counted | Self::Result)
    }
}

/// Who the storyteller has decided to execute.
#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    Nobody,
    Player(String),
}

impl Choice {
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Nobody => None,
            Self::Player(name) => Some(name),
        }
    }
}

/// What this day has open that the server doesn't hold.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Today {
    pub view: View,
    /// Deaths announced this morning, in order.
    pub told: Vec<String>,
    /// The ways to be found that are left for this morning, the next three
    /// first, and which of those is chosen.
    found: Vec<usize>,
    pub way: usize,
    /// Who nominates whom.
    pub by: Option<String>,
    pub who: Option<String>,
    /// The nominee is a traveler to be exiled, so nobody nominates them.
    pub exile: bool,
    /// The vote is being added at sundown, so go back there after it.
    pub missed: bool,
    /// Whose hands are up in the open vote.
    pub voters: Vec<String>,
    /// Whose execution, if it isn't what the votes say.
    pub choice: Option<Choice>,
    /// What the execution does, if they don't simply die.
    pub fate: ExecutionResult,
    /// The nomination whose hands are being changed, and those that were up.
    pub recount: Option<(String, Vec<String>)>,
    /// Who was executed although already dead.
    pub was_dead: bool,
    /// The ending the storyteller has decided to play on after.
    pub kept_playing: Option<String>,
    /// How long the timer was set for, in seconds.
    pub timer: i64,
}

impl Today {
    /// A new day. `seed` picks the ways to be found.
    pub fn morning(seed: u128) -> Self {
        let mut found: Vec<usize> = (0..FOUND.len()).collect();
        let mut left = seed;
        for i in (1..found.len()).rev() {
            let at = i + 1;
            found.swap(i, (left % at as u128) as usize);
            left /= at as u128;
        }
        Self {
            view: View::Dawn,
            found,
            ..Self::default()
        }
    }

    pub fn page(&self, state: &GameStateResponse) -> Page {
        let game = &state.base;
        if !game.deaths_to_announce.is_empty() {
            Page::Dawn
        } else if state.vote_in_progress.is_some() {
            Page::Count
        } else if self.recount.is_some() {
            Page::Recount
        } else if day_is_over(game)
            // A Butcher may have a second nomination.
            && (game.nominations_closed || matches!(self.view, View::Dawn | View::Town))
        {
            Page::Result
        } else {
            match self.view {
                View::Dawn => Page::Dawn,
                View::Town => Page::Town,
                View::Nominate => Page::Nominate,
                View::Counted => Page::Counted,
                View::Sundown => Page::Sundown,
            }
        }
    }

    /// Take over what the server knows of an open vote. Hands may be counted
    /// on another device too.
    pub fn follow(&mut self, vote: &VoteInProgress) {
        if self.who.as_ref() != Some(&vote.player_name) || self.by != vote.nominator {
            self.who = Some(vote.player_name.clone());
            self.by = vote.nominator.clone();
        }
        self.exile = vote.is_exile;
        self.voters = vote.voters.clone();
    }

    /// Back to choosing who nominates.
    pub fn new_nomination(&mut self) {
        self.by = None;
        self.who = None;
        self.exile = false;
        self.missed = match self.view {
            View::Sundown => true,
            // Starting over after a cancelled vote.
            View::Nominate => self.missed,
            _ => false,
        };
        self.voters.clear();
        self.view = View::Nominate;
    }

    /// Three ways to be found, each a few words and the line to read.
    pub fn ways(&self, name: &str) -> Vec<(&'static str, String)> {
        let ways = self.found.iter().take(3);
        ways.map(|way| (FOUND[*way].0, FOUND[*way].1.replace("{N}", name)))
            .collect()
    }

    pub fn three_more(&mut self) {
        let left = self.found.len().min(3);
        self.found.rotate_left(left);
        self.way = 0;
    }

    /// `name` was announced, and how they were found isn't used again.
    pub fn announced(&mut self, name: String) {
        if self.way < self.found.len() {
            self.found.remove(self.way);
        }
        self.way = 0;
        self.told.push(name);
    }

    /// How the game looks to be over, unless the storyteller plays on. Only
    /// once the town knows of every death.
    pub fn ending<'a>(&self, game: &'a GameStateBase) -> Option<(&'a str, &'static str)> {
        let over = game.game_over.as_ref()?;
        if game.phase != Phase::Day || !game.deaths_to_announce.is_empty() {
            return None;
        }
        let wins = match over.winner {
            deaths_door::alignment::Alignment::Good => "Good wins",
            _ => "Evil wins",
        };
        (self.kept_playing.as_ref() != Some(&over.why)).then_some((over.why.as_str(), wins))
    }
}

/// Whether the day ended, by an execution or without one.
fn day_is_over(game: &GameStateBase) -> bool {
    game.executed_today.is_some() || (game.nominations_closed && game.chopping_block.is_none())
}

/// Every line fits anybody. None hints at a character or at who did it.
const FOUND: [(&str, &str); 12] = [
    (
        "In the clock tower",
        "The clock stopped at midnight. When they climbed up to see why, they found {N} caught in the gears.",
    ),
    (
        "At the well",
        "The bucket would not come up this morning. It took three people to lift it, and then they saw {N}.",
    ),
    (
        "Behind the door",
        "The door was locked from the inside. {N} was sitting against it, eyes wide, staring at the empty room.",
    ),
    (
        "In the square",
        "The first cart of the morning stopped short. {N} was lying in the middle of the square, arranged very neatly.",
    ),
    (
        "Up the old oak",
        "Nobody can say how {N} got to the top of the old oak. Nobody wants to be the one to climb up.",
    ),
    (
        "In bed",
        "They found {N} tucked in up to the chin, with the pillow smoothed. Somebody took their time.",
    ),
    (
        "In the fog",
        "Two sets of footprints lead out into the fog. Only one comes back, and it is not {N}’s.",
    ),
    (
        "At the mill",
        "The mill wheel jammed at first light. By the time they stopped the water, there was no helping {N}.",
    ),
    (
        "At the table",
        "The table was laid for two. {N} was still in their chair, quite cold. The other chair was warm.",
    ),
    (
        "Under the stairs",
        "The dog would not stop barking at the stairs. It was right. {N} was underneath them.",
    ),
    (
        "At the window",
        "The neighbours waved to {N} at the window this morning. {N} has been standing there since midnight.",
    ),
    (
        "At the gate",
        "The town gate was open at dawn. {N} was propped beside it, as if to welcome somebody in.",
    ),
];

/// "five", or digits above twenty.
pub fn number(count: usize) -> String {
    const WORDS: [&str; 21] = [
        "none",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
        "twenty",
    ];
    WORDS
        .get(count)
        .map_or(count.to_string(), |word| word.to_string())
}

pub fn votes(count: u32) -> String {
    format!("{count} vote{}", if count == 1 { "" } else { "s" })
}

/// Everyone the town takes to be alive. A death at night is secret until it is
/// announced.
pub fn known_alive(game: &GameStateBase, player: &PlayerOut) -> bool {
    player.is_alive || game.deaths_to_announce.contains(&player.name)
}

/// What to read out at dawn.
pub fn read_aloud(game: &GameStateBase, today: &Today) -> String {
    if let Some(name) = game.deaths_to_announce.first() {
        let open = if today.told.is_empty() {
            "Open your eyes, everyone."
        } else {
            "That is not all."
        };
        let ways = today.ways(name);
        let line = ways
            .get(today.way)
            .map_or(format!("{name} is dead."), |(_, line)| line.clone());
        return format!("{open} {line}");
    }
    let alive = game.living_player_count;
    let mut town = format!(
        "{} of you {} alive",
        capital(&number(alive)),
        if alive == 1 { "is" } else { "are" }
    );
    if today.ending(game).is_none() && game.majority_required {
        let needed = game.execution_threshold;
        let votes = if needed == 1 { "vote" } else { "votes" };
        town += &format!(", so it takes {} {votes} to execute", number(needed));
    }
    match today.told.as_slice() {
        [] => format!("Open your eyes, everyone. Nobody died in the night. {town}."),
        told => {
            let (are, each) = match told {
                [_] => ("is", "they have"),
                _ => ("are", "each of them has"),
            };
            let last = if today.ending(game).is_some() {
                String::new()
            } else {
                format!("They can still talk, and {each} one vote left. ")
            };
            format!("{} {are} dead. {last}{town}.", list(told))
        }
    }
}

/// What the storyteller has to remember today, player by player.
pub fn notes(game: &GameStateBase) -> Vec<(&PlayerOut, String)> {
    let mut notes = Vec::new();
    for player in game.players.iter().filter(|p| p.is_alive) {
        let mut note = |text: String| notes.push((player, text));
        let has = |name: &str| player.status_effects.iter().any(|e| e == name);
        if has("Poisoned") {
            note("Stays poisoned until dusk.".into());
        }
        let able = player.impairments.is_empty() && !has("No Ability");
        match player.true_character.as_str() {
            "Butler" if able => {
                let master = master(game).map_or("their master", |m| m.name.as_str());
                note(format!("May only vote if {master} votes."));
            }
            "Virgin" if able => note(
                "Virgin, not nominated yet. If the first to nominate them is a Townsfolk, execute the nominator at once.".into(),
            ),
            "Saint" if able => note("Saint. Evil wins if they are executed.".into()),
            _ => {}
        }
    }
    notes
}

fn master(game: &GameStateBase) -> Option<&PlayerOut> {
    let mark = "Butler's Master";
    let mut players = game.players.iter();
    players.find(|p| p.status_effects.iter().any(|e| e == mark))
}

/// Whether anyone may nominate. With a Bishop only the Storyteller does.
pub fn players_nominate(game: &GameStateBase) -> bool {
    let bishop = |p: &PlayerOut| {
        p.is_alive
            && p.true_character == "Bishop"
            && p.impairments.is_empty()
            && !p.status_effects.iter().any(|e| e == "No Ability")
    };
    !game.players.iter().any(bishop)
}

/// Whether another nomination can still be made today.
pub fn can_nominate(game: &GameStateBase) -> bool {
    let today = Today::default();
    let mut players = game.players.iter();
    !game.nominations_closed
        && (!game.eligible_nominators.is_empty() || !players_nominate(game))
        && players.any(|p| can_be_nominated(game, &today, &p.name))
}

/// Whether `name` could have voted in the nomination being corrected.
pub fn could_vote(game: &GameStateBase, today: &Today, name: &String) -> bool {
    let nomination = today.recount.as_ref().and_then(|(who, _)| {
        let mut nominations = game.nominations_today.iter();
        nominations.find(|n| n.player_name == *who)
    });
    game.eligible_voters.contains(name) || nomination.is_some_and(|n| n.voters.contains(name))
}

pub fn can_be_nominated(game: &GameStateBase, today: &Today, name: &str) -> bool {
    let traveler = is_traveler(game, name);
    let exiled = game.exiles_today.iter().any(|e| e.player_name == name);
    let nominated = game.nominations_today.iter().any(|n| n.player_name == name);
    if today.exile {
        traveler && !exiled && player(game, name).is_some_and(|p| p.is_alive)
    } else {
        !traveler && !nominated
    }
}

fn is_traveler(game: &GameStateBase, name: &str) -> bool {
    player(game, name).is_some_and(|p| p.character.category == CharacterType::Traveler)
}

/// Travelers whose exile can still be called for today.
pub fn can_exile(game: &GameStateBase) -> bool {
    let today = Today {
        exile: true,
        ..Today::default()
    };
    let mut players = game.players.iter();
    players.any(|p| can_be_nominated(game, &today, &p.name))
}

/// Whether nominating `who` spends the Virgin's ability. It does even while
/// they are drunk or poisoned.
pub fn spends_virgin(game: &GameStateBase, who: &str) -> bool {
    player(game, who).is_some_and(|p| {
        p.is_alive
            && p.true_character == "Virgin"
            && !p.status_effects.iter().any(|e| e == "No Ability")
    })
}

/// Whether `by` dies for nominating the Virgin.
pub fn virgin_strikes(game: &GameStateBase, by: &str, who: &str) -> bool {
    let sober = player(game, who).is_some_and(|p| p.impairments.is_empty());
    let townsfolk = player(game, by).is_some_and(|p| {
        let townsfolk = p.character.category == CharacterType::Townsfolk;
        // The Drunk only believes they are one.
        townsfolk && p.true_character == p.character.name
    });
    spends_virgin(game, who) && sober && townsfolk
}

/// How a count is going.
#[derive(Debug, PartialEq)]
pub struct Count {
    pub votes: u32,
    pub needed: u32,
    pub outcome: NominationOutcome,
    /// What it comes to as it is, and what is still missing.
    pub status: String,
    /// What recording it as it is does.
    pub button: String,
    /// A Butler whose hand shouldn't be up, and their master.
    pub butler: Option<(String, String)>,
}

/// Everyone who can vote on `who`, clockwise from their left. They come last.
pub fn order(game: &GameStateBase, today: &Today) -> Vec<String> {
    let names: Vec<&String> = game.players.iter().map(|p| &p.name).collect();
    let from = names.iter().position(|n| Some(*n) == today.who.as_ref());
    let Some(from) = from else { return Vec::new() };
    let round = (1..=names.len()).map(|i| names[(from + i) % names.len()]);
    round
        .filter(|name| today.exile || game.eligible_voters.contains(name))
        .cloned()
        .collect()
}

/// The count to beat: that of the player on the block, or of a tie.
fn standing(game: &GameStateBase) -> Option<u32> {
    let block = game.chopping_block.as_ref().and_then(|b| b.votes);
    block.or(game.tied_votes)
}

fn on_block(game: &GameStateBase) -> Option<&str> {
    let block = game.chopping_block.as_ref();
    block.map(|b| b.player_name.as_str())
}

/// What a hand counts for, with the Bureaucrat's and the Thief's reminders.
fn weight(player: &PlayerOut) -> i64 {
    let has = |name: &str| player.status_effects.iter().any(|e| e == name);
    let size = if has("3 Votes") { 3 } else { 1 };
    if has("Negative Vote") { -size } else { size }
}

/// What raised hands come to.
pub fn total(game: &GameStateBase, voters: &[String], exile: bool) -> u32 {
    if exile {
        return voters.len() as u32;
    }
    let voters = voters.iter().filter_map(|name| player(game, name));
    voters.map(weight).sum::<i64>().max(0) as u32
}

impl Count {
    pub fn new(game: &GameStateBase, today: &Today) -> Self {
        let votes = total(game, &today.voters, today.exile);
        let standing = standing(game).filter(|_| !today.exile);
        let needed = if today.exile {
            game.exile_threshold as u32
        } else {
            game.votes_to_take_block
        };
        let outcome = match (votes >= needed, today.exile) {
            (true, true) => NominationOutcome::Exiled,
            (false, true) => NominationOutcome::ExileFailed,
            (true, false) => NominationOutcome::OnTheBlock,
            (false, false) if standing == Some(votes) => NominationOutcome::TieBlockEmptied,
            _ => NominationOutcome::BlockUnchanged,
        };
        let who = today.who.as_deref().unwrap_or_default();
        let block = on_block(game);
        let button = match (outcome, block) {
            (NominationOutcome::Exiled, _) => format!("Exile {who}"),
            (NominationOutcome::OnTheBlock, _) => format!("Put {who} on the block"),
            (NominationOutcome::TieBlockEmptied, Some(_)) => "Empty the block".into(),
            _ => "Record the vote".into(),
        };
        let more = needed.saturating_sub(votes);
        let does = match (today.exile, more) {
            (true, 1) => format!("exiles {who}"),
            (true, _) => format!("exile {who}"),
            (false, 1) => format!("puts {who} on the block"),
            (false, _) => format!("put {who} on the block"),
        };
        let status = match (outcome, block) {
            (NominationOutcome::OnTheBlock, Some(rival)) => {
                format!("Enough to {does}. {rival} comes off it.")
            }
            (NominationOutcome::Exiled | NominationOutcome::OnTheBlock, _) => {
                format!("Enough to {does}.")
            }
            (NominationOutcome::TieBlockEmptied, Some(rival)) => {
                format!("Level with {rival}, which empties the block. One more {does}.")
            }
            (NominationOutcome::TieBlockEmptied, None) => {
                format!("Level with the earlier tie. One more {does}.")
            }
            _ => {
                let votes = if more == 1 { "vote" } else { "votes" };
                format!("{more} more {votes} {does}.")
            }
        };
        Self {
            votes,
            needed,
            outcome,
            status,
            button,
            butler: butler(game, today),
        }
    }
}

fn butler(game: &GameStateBase, today: &Today) -> Option<(String, String)> {
    let butler = game.players.iter().find(|p| {
        p.true_character == "Butler"
            && p.is_alive
            && p.impairments.is_empty()
            && !p.status_effects.iter().any(|e| e == "No Ability")
    });
    let (butler, master) = (butler?, master(game)?);
    let up = |name| today.voters.contains(name);
    let wrong = !today.exile && up(&butler.name) && !up(&master.name);
    wrong.then(|| (butler.name.clone(), master.name.clone()))
}

/// How an earlier nomination stands now.
pub fn standing_note(game: &GameStateBase, nomination: &Nomination) -> &'static str {
    let who = nomination.player_name.as_str();
    if on_block(game) == Some(who) {
        "On the block"
    } else if player(game, who).is_some_and(|p| !p.is_alive) && died_since(game, nomination) {
        "Died today"
    } else if nomination.votes < nomination.threshold {
        "Not enough"
    } else if game.tied_votes == Some(nomination.votes) {
        "Tied"
    } else {
        "Beaten"
    }
}

/// What a recorded nomination needed: the threshold, or one more than whoever
/// had the most before it.
pub fn was_needed(game: &GameStateBase, nomination: &Nomination) -> u32 {
    let earlier = game.nominations_today.iter();
    let earlier = earlier.take_while(|n| n.player_name != nomination.player_name);
    let took = earlier.filter(|n| n.outcome != NominationOutcome::BlockUnchanged);
    let most = took.map(|n| n.votes).max();
    nomination.threshold.max(most.map_or(0, |votes| votes + 1))
}

/// Put on the block, but no longer on it and not beaten: they died.
fn died_since(game: &GameStateBase, nomination: &Nomination) -> bool {
    nomination.outcome == NominationOutcome::OnTheBlock
        && game.chopping_block.is_none()
        && game.tied_votes.is_none()
}

/// Who the votes say to execute, and why.
pub fn advice(game: &GameStateBase) -> (Choice, String) {
    if let Some(block) = &game.chopping_block {
        let name = block.player_name.clone();
        let nomination = game.nominations_today.iter();
        let mut nomination = nomination.filter(|n| n.player_name == name);
        let why = match (block.votes, nomination.next()) {
            (Some(votes), Some(n)) if votes < n.threshold => {
                format!("The Judge had the vote on {name} pass.")
            }
            (Some(votes), Some(n)) => {
                let were = if n.threshold == 1 { "was" } else { "were" };
                format!(
                    "{name} has the most votes, {votes}, and {} {were} needed.",
                    n.threshold
                )
            }
            _ => format!("{name} is on the block."),
        };
        return (Choice::Player(name), why);
    }
    let nominations = &game.nominations_today;
    let why = if let Some(tied) = game.tied_votes {
        let tied_on = nominations.iter().filter(|n| n.votes == tied);
        let names: Vec<_> = tied_on.map(|n| n.player_name.as_str()).collect();
        format!("{} tied on {}.", list(&names), votes(tied))
    } else {
        match nominations.iter().map(|n| n.votes).max() {
            None => "There were no nominations today.".into(),
            Some(0) => "Nobody had any votes.".into(),
            Some(most) if most < game.execution_threshold as u32 => {
                let needed = game.execution_threshold;
                let were = if needed == 1 { "was" } else { "were" };
                format!(
                    "Nobody had more than {}, and {needed} {were} needed.",
                    votes(most)
                )
            }
            Some(_) => "Nobody is on the block.".into(),
        }
    };
    (Choice::Nobody, why)
}

/// The living, sober Scarlet Woman who becomes the Demon if `dying` dies now,
/// and which Demon.
pub fn takes_over(game: &GameStateBase, dying: &str) -> Option<(String, String)> {
    let demon = |p: &PlayerOut| p.character.category == CharacterType::Demon;
    let dying = player(game, dying).filter(|p| demon(p) && p.is_alive)?;
    // The Lunatic only believes they are one.
    if dying.true_character != dying.character.name {
        return None;
    }
    let players = || game.players.iter().filter(|p| p.is_alive);
    let another = players().any(|p| p.id != dying.id && demon(p) && is_evil(p));
    let town = players().filter(|p| p.character.category != CharacterType::Traveler);
    if another || town.count() < 5 {
        return None;
    }
    let scarlet = players().find(|p| {
        p.true_character == "Scarlet Woman"
            && p.impairments.is_empty()
            && !p.status_effects.iter().any(|e| e == "No Ability")
    })?;
    Some((scarlet.name.clone(), dying.true_character.clone()))
}

/// Whether a shot from `by` kills `to`: only a living, sober Slayer's first
/// does, and only a Demon.
pub fn shot_kills(game: &GameStateBase, by: &str, to: &str) -> bool {
    let slayer = is_slayer(game, by) && player(game, by).is_some_and(|p| p.impairments.is_empty());
    let demon = player(game, to).is_some_and(|p| {
        p.is_alive
            && p.character.category == CharacterType::Demon
            && p.true_character == p.character.name
    });
    slayer && demon
}

/// A living Slayer who hasn't used their ability.
pub fn is_slayer(game: &GameStateBase, name: &str) -> bool {
    player(game, name).is_some_and(|p| {
        p.is_alive
            && p.true_character == "Slayer"
            && !p.status_effects.iter().any(|e| e == "No Ability")
    })
}

/// Ways an execution can end, if a character on the script changes it. Being in
/// play isn't enough to show them: that would give the character away.
pub fn fates(game: &GameStateBase) -> Vec<(ExecutionResult, &'static str)> {
    let on_script = |name: &str| turn::character(game, name).is_some();
    let saves = ["Devil's Advocate", "Pacifist", "Fool", "Sailor", "Tea Lady"];
    let mut fates = Vec::new();
    if saves.into_iter().any(on_script) {
        fates.push((ExecutionResult::Survived, "Survives"));
    }
    if on_script("Zombuul") {
        fates.push((ExecutionResult::AppearsDead, "Only seems to die"));
    }
    if !fates.is_empty() {
        fates.insert(0, (ExecutionResult::Died, "Dies"));
    }
    fates
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_morning_uses_every_way_to_be_found_once() {
        let mut today = Today::morning(uuid::Uuid::new_v4().as_u128());
        let mut read = Vec::new();
        while let Some((way, line)) = today.ways("Nora").first() {
            assert!(line.contains("Nora") && !line.contains('{'), "{line}");
            read.push(*way);
            today.announced("Nora".into());
        }
        read.sort_unstable();
        read.dedup();
        assert_eq!(read.len(), FOUND.len());
        assert_ne!(Today::morning(1).found, Today::morning(2).found);
    }

    #[test]
    fn three_more_ways_are_other_ways() {
        let mut today = Today::morning(7);
        let first = today.ways("Nora");
        today.three_more();
        assert!(today.ways("Nora").iter().all(|way| !first.contains(way)));
    }
}
