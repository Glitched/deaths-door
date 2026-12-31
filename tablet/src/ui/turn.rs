//! What to say, ask, choose and show at a night step. Worked out from the
//! server's own step and what the storyteller has chosen so far, without
//! drawing anything.

use deaths_door::alignment::Alignment;
use deaths_door::character::CharacterOut;
use deaths_door::character_type::CharacterType;
use deaths_door::night_info::{CardContent, Honesty, NightCard, NightStepOut};
use deaths_door::player::{DeathCause, PlayerOut};
use deaths_door::routes::game::GameStateBase;
use deaths_door::scripts::get_script_by_name;
use deaths_door::status_effect::PlayerId;
use serde::{Deserialize, Serialize};

mod after;

pub use after::{Change, Naming, Tell, source};
use after::{category, goon, is_charged, is_exorcised};

/// What the storyteller has done at a step and the server doesn't hold.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Draft {
    /// Picks that aren't reminders.
    pub picks: Vec<PlayerId>,
    /// Whether an attack kills them, where the storyteller has decided.
    pub dies: Vec<(String, bool)>,
    /// Who the storyteller has die in place of the Mayor.
    pub instead: Option<PlayerId>,
    /// Who carried out the attack. The Imp may be someone else afterwards.
    pub by: Option<String>,
    /// Who becomes the Imp after they chose themselves.
    pub heir: Option<String>,
    /// The character that was chosen, by those who choose one.
    #[serde(default)]
    pub named: Option<String>,
    /// Who has to hear of what happened.
    #[serde(default)]
    pub tells: Vec<Tell>,
    /// The answer to give, and what it answered. Dropped when that changes.
    pub answer: Option<(String, Answer)>,
    /// The reminder the next tapped player gets.
    pub marking: Option<String>,
    /// The cards that were shown.
    pub seen: Vec<Face>,
    /// What was chosen has happened.
    pub done: bool,
    /// What was last put in the journal for this step.
    pub recorded: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Answer {
    Number(u32),
    YesNo(bool),
    Character(String),
    /// "No Outsiders are in play", when there are some.
    NoneInPlay,
}

/// How a step's picks are kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picks<'a> {
    None,
    /// As this reminder on the chosen players, up to this many.
    Reminder(&'a str, usize),
    /// The same, but the reminder stays put until the step ends, as whoever had
    /// it from the night before still matters.
    Handover(&'a str),
    /// They are attacked when the step ends.
    Attack(usize),
    /// Only here, and in the journal.
    Noted(usize),
}

impl<'a> Picks<'a> {
    pub fn of(game: &GameStateBase, step: &'a NightStepOut) -> Self {
        let count = match step.step.name.as_str() {
            "Po" if !is_charged(game, step) => 1,
            _ if is_exorcised(step) => 0,
            _ => step.step.choose as usize,
        };
        let has = |name: &str| step.reminders.iter().find(|r| *r == name);
        let by_name = match step.step.name.as_str() {
            _ if count == 0 => Some(Self::None),
            // The one poisoned the night before dies.
            "Pukka" => has("Poisoned").map(|r| Self::Handover(r)),
            "Exorcist" => has("Chosen").map(|r| Self::Reminder(r, 1)),
            "Devil's Advocate" => has("Survives Execution").map(|r| Self::Reminder(r, 1)),
            "Innkeeper" => has("Safe").map(|r| Self::Reminder(r, count)),
            // Their reminder isn't, or needn't be, for whoever they choose.
            "Gambler" | "Snake Charmer" | "Sailor" | "Professor" => Some(Self::Noted(count)),
            _ => None,
        };
        by_name.unwrap_or(match step.reminders.as_slice() {
            all if all.iter().any(|r| r == "Dead") => Self::Attack(count),
            [only] if count == 1 => Self::Reminder(only, 1),
            _ => Self::Noted(count),
        })
    }

    pub fn count(self) -> usize {
        match self {
            Self::None => 0,
            Self::Handover(_) => 1,
            Self::Reminder(_, n) | Self::Attack(n) | Self::Noted(n) => n,
        }
    }
}

/// A reminder the storyteller places to set this step up.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub reminder: String,
    pub on: Option<String>,
    /// The next tapped player gets it.
    pub active: bool,
    /// Who it makes sense on. Others can still get it on their own sheet.
    pub can: Vec<String>,
    /// What to do while it is active.
    pub ask: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub answer: Answer,
    pub text: String,
    pub note: &'static str,
    pub on: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Part {
    Text {
        text: String,
        size: f32,
        bright: bool,
        gap: f32,
    },
    Characters {
        characters: Vec<CharacterOut>,
        icon: f32,
        size: f32,
        gap: f32,
    },
}

/// The Mayor lives, so the attack falls on someone else. Tapping someone who is
/// dead or can't die is how nobody does.
#[derive(Clone, Debug, PartialEq)]
pub struct Instead {
    pub on: Option<String>,
    /// What stops the attack on them, if anything.
    pub effect: Option<String>,
}

/// What a player is shown.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Face {
    Card(Vec<Part>),
    /// The whole circle, for the Spy.
    Grimoire,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    Bluffs,
    /// What the card says.
    Character,
    /// The character somebody chooses.
    Name,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Turn {
    pub title: String,
    pub sub: String,
    /// The character named in `sub`, whose rule can be looked up.
    pub role: Option<String>,
    pub wake: Vec<String>,
    pub warning: Option<String>,
    pub ask: String,
    /// A label and what was chosen.
    pub chosen: Option<(String, String)>,
    /// Who can't be chosen by the rules.
    pub barred: Vec<String>,
    /// What the choice does.
    pub effect: Option<String>,
    /// Who is attacked, and whether they die. Whoever does in place of the Mayor
    /// comes last.
    pub victims: Vec<(String, bool)>,
    pub instead: Option<Instead>,
    /// Who could become the Imp, and who will.
    pub heirs: Vec<String>,
    pub heir: Option<String>,
    /// The character they choose.
    pub naming: Option<Naming>,
    /// What else happens when the step ends, and who is told of it.
    pub changes: Vec<Change>,
    pub tells: Vec<Tell>,
    pub marks: Vec<Mark>,
    /// The marks depend on who was chosen, so they come after.
    pub marks_last: bool,
    pub truth: Option<String>,
    /// Why the answer may be something else.
    pub leeway: Option<String>,
    pub before: Option<String>,
    pub choices: Vec<Choice>,
    pub faces: Vec<Face>,
    /// They learn this from the card, so the main button shows it. Fingers and
    /// nods only offer one.
    pub must_show: bool,
    pub edit: Option<Edit>,
    /// The character on the card.
    pub character: Option<String>,
    /// The type it has to be, where the step says so.
    pub kind: Option<CharacterType>,
    /// What happened, for the journal.
    pub record: Option<String>,
    /// Something is still to be chosen.
    pub waiting: bool,
    /// The Exorcist kept them asleep, and only last night's victim dies.
    pub exorcised: bool,
}

pub fn list(names: &[impl AsRef<str>]) -> String {
    match names {
        [] => String::new(),
        [only] => only.as_ref().to_string(),
        [init @ .., last] => {
            let init: Vec<&str> = init.iter().map(AsRef::as_ref).collect();
            format!("{} and {}", init.join(", "), last.as_ref())
        }
    }
}

/// A reminder's name where its character is plain from the rest of the screen.
pub fn short(reminder: &str) -> String {
    let short = reminder
        .split_once("'s ")
        .map_or(reminder, |(_, rest)| rest);
    let mut letters = short.chars();
    match letters.next() {
        Some(first) if reminder != short || !short.starts_with("Is the") => {
            first.to_string() + &letters.as_str().to_lowercase()
        }
        _ => short.to_string(),
    }
}

/// A reminder's name without its character, unless that leaves too little.
pub fn brief(reminder: &str) -> String {
    let short = short(reminder);
    match reminder.split_once("'s ") {
        Some((whose, _)) if !short.contains(' ') => {
            polish(&format!("{whose}'s {}", short.to_lowercase()))
        }
        _ => short,
    }
}

/// Real quotation marks, and the spelling the rest of the screen uses.
pub fn polish(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut before = ' ';
    for c in text.chars() {
        let opens = before.is_whitespace() || before == '(';
        out.push(match c {
            '\'' if opens => '‘',
            '\'' => '’',
            '"' if opens => '“',
            '"' => '”',
            '\n' => ' ',
            c => c,
        });
        before = c;
    }
    out.replace("eighbor", "eighbour")
        .replace(" — ", ", ")
        .replace(" & ", " and ")
        .trim()
        .to_string()
}

pub(super) fn player<'a>(game: &'a GameStateBase, name: &str) -> Option<&'a PlayerOut> {
    game.players.iter().find(|p| p.name == name)
}

pub fn is_evil(player: &PlayerOut) -> bool {
    player.alignment == Alignment::Evil
}

pub fn is_evil_character(character: &CharacterOut) -> bool {
    character.alignment == Alignment::Evil
}

/// Whether dying now is only for show: a Zombuul's first time.
pub fn seems_to_die(player: &PlayerOut) -> bool {
    player.is_alive
        && player.true_character == "Zombuul"
        && player.impairments.is_empty()
        && !player.status_effects.iter().any(|e| e == "No Ability")
}

/// Every step tonight could have on this script, in order.
pub fn night_order(game: &GameStateBase) -> Vec<&'static str> {
    let Some(script) = get_script_by_name(&game.script_name) else {
        return Vec::new();
    };
    let steps = match game.is_first_night {
        true => &script.first_night_steps,
        false => &script.other_night_steps,
    };
    steps.iter().map(|step| step.name.as_str()).collect()
}

/// Any character of the game's script.
pub fn character(game: &GameStateBase, name: &str) -> Option<CharacterOut> {
    let script = get_script_by_name(&game.script_name)?;
    script.get_any(name).map(|c| c.to_out())
}

/// Characters to choose from: for bluffs, the good ones nobody is and somebody
/// could claim to be, which leaves out the Drunk and the Lunatic.
pub fn characters(game: &GameStateBase, edit: Edit) -> Vec<CharacterOut> {
    let Some(script) = get_script_by_name(&game.script_name) else {
        return Vec::new();
    };
    let held = |name: &str| {
        let mut players = game.players.iter();
        players.any(|p| p.true_character == name || p.character.name == name)
    };
    let all = script.characters.iter();
    match edit {
        Edit::Character => all.map(|c| c.to_out()).collect(),
        Edit::Name => {
            let dealt = all.filter(|c| c.is_dealt());
            dealt.map(|c| c.to_out()).collect()
        }
        Edit::Bluffs => all
            .filter(|c| c.is_dealt())
            .map(|c| c.to_out())
            .filter(|c| c.alignment == Alignment::Good && !held(&c.name))
            .collect(),
    }
}

/// Tonight's steps worth stopping at, Dawn last.
pub fn steps(game: &GameStateBase) -> Vec<&NightStepOut> {
    let now = &game.current_night_step;
    let steps = game.night_steps.iter();
    steps
        .filter(|s| s.skip.is_none() || s.step.name == *now)
        .collect()
}

/// A step's name in the row at the top.
pub fn label(step: &NightStepOut, draft: &Draft) -> String {
    if let Some(by) = &draft.by {
        return by.clone();
    }
    match (step.step.name.as_str(), step.wake.as_slice()) {
        ("Minion Info", [_, _, ..]) => "Minions".into(),
        (_, [only]) => only.clone(),
        ("Minion Info", _) => "Minions".into(),
        ("Demon Info", _) => "Demon".into(),
        (name, _) => polish(name),
    }
}

/// Who has `reminder` from this step's own player.
pub fn marked<'a>(game: &'a GameStateBase, step: &NightStepOut, reminder: &str) -> Vec<&'a str> {
    let own = after::source(game, step);
    let ours = |source: &Option<String>| {
        source.as_ref().is_none_or(|source| {
            own.is_none_or(|own| own.name == *source) || step.wake.contains(source)
        })
    };
    game.players
        .iter()
        .filter(|p| {
            p.reminders
                .iter()
                .any(|r| r.name == reminder && ours(&r.source))
        })
        .map(|p| p.name.as_str())
        .collect()
}

/// Everyone chosen at this step, in seating order.
pub fn picked<'a>(game: &'a GameStateBase, step: &NightStepOut, draft: &Draft) -> Vec<&'a str> {
    match Picks::of(game, step) {
        Picks::Reminder(reminder, _) => marked(game, step, reminder),
        _ => {
            let on = |p: &&PlayerOut| draft.picks.contains(&p.id);
            let on = game.players.iter().filter(on);
            on.map(|p| p.name.as_str()).collect()
        }
    }
}

/// What an attack on `target` would do. Nobody may be behind it, as when a
/// Gambler guesses wrong.
fn attack(
    game: &GameStateBase,
    step: &NightStepOut,
    attacker: Option<&PlayerOut>,
    target: &PlayerOut,
) -> Fate {
    let name = &target.name;
    if !target.is_alive && !target.secretly_alive {
        return Fate::survives(format!("{name} is already dead."));
    }
    if let Some(attacker) = attacker.filter(|a| !a.impairments.is_empty()) {
        let state = impaired(attacker).to_lowercase();
        let survives = format!("{} is {state}, so {name} survives.", attacker.name);
        return Fate::survives(survives);
    }
    // Nothing stops the Assassin.
    if step.step.name == "Assassin" {
        return Fate::dies();
    }
    if step.step.name == "Moonchild" && is_evil(target) {
        return Fate::survives(format!("{name} is evil, so they survive."));
    }
    let demon = attacker.and_then(|a| category(game, a)) == Some(CharacterType::Demon);
    let protected = target.reminders.iter().any(|reminder| {
        let source = reminder.source.as_deref().and_then(|s| player(game, s));
        let able = source.is_none_or(|p| p.impairments.is_empty());
        // The Monk only keeps the Demon away.
        let from_this = demon || source.is_none_or(|p| p.character.name != "Monk");
        reminder.name == "Safe" && able && from_this
    });
    if protected {
        return Fate::survives(format!("{name} is protected, so they survive."));
    }
    let tea_lady = game.players.iter().find(|p| {
        let mut neighbours = p.living_neighbors.iter();
        p.true_character == "Tea Lady"
            && p.is_alive
            && p.impairments.is_empty()
            && p.living_neighbors.contains(name)
            && neighbours.all(|n| player(game, n).is_some_and(|n| !is_evil(n)))
    });
    if let Some(lady) = tea_lady {
        return Fate::survives(format!(
            "{name} sits by {}, the Tea Lady, so they survive.",
            lady.name
        ));
    }
    let role = target.true_character.as_str();
    let survives =
        |why: &str| Fate::survives(format!("{name} is the {role}, {why}so they survive."));
    match role {
        _ if !target.impairments.is_empty() => Fate::dies(),
        "Soldier" if demon => survives(""),
        "Sailor" => survives(""),
        "Fool" if !target.status_effects.iter().any(|e| e == "No Ability") => Fate {
            spends: true,
            ..survives("and has not died before, ")
        },
        "Zombuul" => Fate {
            why: match target.is_alive {
                true => format!("{name} is the Zombuul, and only seems to die."),
                false => format!("{name} only seemed dead, and dies now."),
            },
            ..Fate::dies()
        },
        "Mayor" => Fate {
            why: format!("{name} is the Mayor, so someone else may die instead."),
            ..Fate::dies()
        },
        _ => Fate::dies(),
    }
}

/// What comes of an attack.
struct Fate {
    dies: bool,
    /// What stops it, or might.
    why: String,
    /// It would use up their ability, as the Fool's.
    spends: bool,
}

impl Fate {
    fn dies() -> Self {
        Self {
            dies: true,
            why: String::new(),
            spends: false,
        }
    }

    fn survives(why: String) -> Self {
        Self {
            dies: false,
            why,
            spends: false,
        }
    }
}

/// Minions who can take over from an Imp who died, and whether they chose
/// themselves. A sober Scarlet Woman comes first with five or more players
/// alive.
fn heirs(game: &GameStateBase, chosen: bool) -> Vec<String> {
    let minions = || {
        let players = game.players.iter();
        players.filter(|p| p.is_alive && p.character.category == CharacterType::Minion)
    };
    let scarlet = minions().find(|p| {
        p.true_character == "Scarlet Woman"
            && p.impairments.is_empty()
            && game.living_player_count >= 5
    });
    match scarlet {
        Some(player) => vec![player.name.clone()],
        None if !chosen => Vec::new(),
        None => minions().map(|p| p.name.clone()).collect(),
    }
}

fn impaired(player: &PlayerOut) -> &'static str {
    let drunk = |why: &String| why.contains("runk");
    if player.impairments.iter().any(drunk) {
        "Drunk"
    } else {
        "Poisoned"
    }
}

/// What to say and do, for the steps worth better words than the rulebook's.
fn ask(game: &GameStateBase, step: &NightStepOut, wake: &[String]) -> String {
    let who = list(wake);
    let of = |kind| {
        let players = game.players.iter();
        let names = players
            .filter(|p| category(game, p) == Some(kind))
            .map(|p| p.name.as_str());
        list(&names.collect::<Vec<_>>())
    };
    match step.step.name.as_str() {
        "Pukka" if is_exorcised(step) => {
            "The Exorcist chose the Pukka, so nobody wakes. Whoever was poisoned still dies.".into()
        }
        "Dusk" => "Check that all eyes are closed. Start when the room is quiet.".into(),
        // Everything below names whoever wakes.
        _ if wake.is_empty() => polish(&step.step.description),
        "Minion Info" => {
            let together = if wake.len() > 1 { " together" } else { "" };
            format!(
                "Wake {who}{together}. Show them that {} is the Demon.",
                of(CharacterType::Demon)
            )
        }
        "Demon Info" => {
            let minions = match of(CharacterType::Minion) {
                names if names.is_empty() => String::new(),
                names if names.contains(" and ") => format!("their Minions, {names}, and "),
                name => format!("their Minion, {name}, and "),
            };
            format!("Wake {who}. Show them {minions}three bluffs.")
        }
        "Poisoner" => format!("Wake {who}. They point at one player to poison."),
        "Monk" => format!("Wake {who}. They point at one player to protect."),
        "Butler" => format!("Wake {who}. They point at their master for tomorrow."),
        "Imp" | "Fang Gu" | "No Dashii" | "Vigormortis" | "Vortox" | "Zombuul" | "Godfather" => {
            format!("Wake {who}. They point at one player to kill.")
        }
        "Po" if is_charged(game, step) => {
            format!("Wake {who}. They chose nobody last time, so they point at three to kill.")
        }
        "Po" => format!("Wake {who}. They may point at one player to kill."),
        "Shabaloth" => format!("Wake {who}. They point at two players to kill."),
        "Pukka" => {
            format!("Wake {who}. They point at one player to poison. Last night’s victim dies.")
        }
        "Assassin" => {
            format!(
                "Wake {who}. Once per game they may point at a player, who dies whatever protects them."
            )
        }
        "Professor" => {
            format!(
                "Wake {who}. Once per game they may point at a dead player. A Townsfolk lives again."
            )
        }
        "Courtier" => {
            format!("Wake {who}. Once per game they may point at a character to make drunk.")
        }
        "Philosopher" => {
            format!(
                "Wake {who}. Once per game they may point at a good character, to have that ability."
            )
        }
        "Seamstress" => {
            format!(
                "Wake {who}. Once per game they may point at two players. Nod if they are on the same side."
            )
        }
        "Cerenovus" => {
            format!(
                "Wake {who}. They point at a player, and at the good character that player is mad they are."
            )
        }
        "Pit-Hag" => {
            format!("Wake {who}. They point at a player, and at the character to turn them into.")
        }
        "Gambler" => format!("Wake {who}. They point at a player and guess their character."),
        "Barber" => {
            format!(
                "The Barber died. Wake {who}, who may point at two players to swap their characters."
            )
        }
        "Exorcist" => {
            format!(
                "Wake {who}. They point at one player. If it is the Demon, the Demon sleeps tonight."
            )
        }
        "Devil's Advocate" => {
            format!("Wake {who}. They point at one player, who survives being executed tomorrow.")
        }
        "Witch" => {
            format!("Wake {who}. They point at one player, who dies if they nominate tomorrow.")
        }
        "Snake Charmer" => {
            format!("Wake {who}. They point at one player. If it is the Demon, the two swap.")
        }
        "Sailor" => {
            format!("Wake {who}. They point at one player. One of the two is drunk until dusk.")
        }
        "Innkeeper" => {
            format!("Wake {who}. They point at two players to protect. One of them is drunk.")
        }
        "Chambermaid" => {
            format!(
                "Wake {who}. They point at two players. Hold up fingers for how many wake tonight."
            )
        }
        "Washerwoman" | "Librarian" | "Investigator" => {
            format!("Wake {who}. Show them two players and one character.")
        }
        "Chef" => format!("Wake {who}. Hold up fingers for the pairs of evil neighbours."),
        "Empath" => format!("Wake {who}. Hold up fingers for their evil living neighbours."),
        "Fortune Teller" => {
            format!("Wake {who}. They point at two players. Nod or shake your head.")
        }
        "Undertaker" => format!("Wake {who}. Show them the character who was executed today."),
        "Ravenkeeper" => format!("{who} died tonight. Wake them to point at one player."),
        "Spy" => format!("Wake {who}. Show them the Grimoire for as long as they need."),
        "Scarlet Woman" => format!("Wake {who}. Show them what they are now."),
        "Lunatic" => {
            let believed = player(game, &wake[0]).map(|p| p.character.name.as_str());
            let believed = believed.unwrap_or("Demon");
            format!(
                "Wake {who} as if they were the {believed}. Whoever they choose, the Demon learns of it."
            )
        }
        name => {
            let text = polish(&step.step.description);
            // "The Witch points to a player" is Priya tonight.
            match text.strip_prefix(&format!("The {} ", polish(name))) {
                Some(rest) => format!("{who} {rest}"),
                None => text,
            }
        }
    }
}

/// Who the step's own rule keeps from being chosen. Whoever already is can
/// still be taken back.
fn barred(
    game: &GameStateBase,
    step: &NightStepOut,
    wake: &[String],
    picked: &[&str],
) -> Vec<String> {
    let own = |p: &PlayerOut| wake.contains(&p.name);
    // Not the same player two nights running.
    let before = marked(game, step, "Chosen Last Night");
    let bars = |p: &&PlayerOut| match step.step.name.as_str() {
        "Monk" | "Butler" | "Seamstress" => own(p),
        "Dreamer" => own(p) || p.character.category == CharacterType::Traveler,
        "Chambermaid" => own(p) || !p.is_alive,
        "Sailor" | "Snake Charmer" => !p.is_alive,
        "Devil's Advocate" => !p.is_alive || before.contains(&p.name.as_str()),
        "Professor" => p.is_alive,
        "Exorcist" => before.contains(&p.name.as_str()),
        // Any Demon but the one choosing.
        "Barber" => {
            let kind = category(game, p);
            kind.is_none_or(|kind| kind == CharacterType::Traveler)
                || (kind == Some(CharacterType::Demon) && !own(p))
        }
        "Pit-Hag" => p.character.category == CharacterType::Traveler,
        _ => false,
    };
    let players = game.players.iter().filter(bars);
    let players = players.filter(|p| !picked.contains(&p.name.as_str()));
    players.map(|p| p.name.clone()).collect()
}

/// Who a reminder that sets up a step makes sense on, and how to ask for them.
fn who_can(
    game: &GameStateBase,
    step: &NightStepOut,
    reminder: &str,
    holder: Option<&PlayerOut>,
    picked: &[&str],
) -> (Vec<String>, String) {
    let others = |fits: &dyn Fn(&PlayerOut) -> bool| -> Vec<String> {
        let own = |p: &PlayerOut| holder.is_some_and(|holder| holder.id == p.id);
        let players = game.players.iter().filter(|p| !own(p) && fits(p));
        players.map(|p| p.name.clone()).collect()
    };
    let good = |p: &PlayerOut| p.alignment == Alignment::Good;
    // Drunk or poisoned, they may be told anything.
    let lies = holder.is_some_and(|p| !p.impairments.is_empty());
    let shown = match reminder.split_once("'s ").map(|(_, mark)| mark) {
        Some("Townsfolk") => Some((CharacterType::Townsfolk, "Spy", "Tap a Townsfolk")),
        Some("Outsider") => Some((CharacterType::Outsider, "Spy", "Tap an Outsider")),
        Some("Minion") => Some((CharacterType::Minion, "Recluse", "Tap a Minion")),
        Some("Wrong") => {
            let right = step.reminders.iter().find(|r| *r != reminder);
            let right = right.map_or(Vec::new(), |right| marked(game, step, right));
            let can = others(&|p| !right.contains(&p.name.as_str()));
            return (can, "Tap anyone else".into());
        }
        _ => None,
    };
    match (shown, step.step.name.as_str()) {
        (Some(_), _) | (_, "Grandmother") if lies => (others(&|_| true), "Tap any player".into()),
        (Some((kind, poses, ask)), _) => {
            let fits = |p: &PlayerOut| {
                let is = character(game, &p.true_character);
                // The Spy may show as good, and the Recluse as evil.
                let shows = p.true_character == poses && p.impairments.is_empty();
                shows || is.is_some_and(|is| is.category == kind)
            };
            (others(&fits), ask.into())
        }
        (_, "Grandmother") => (others(&good), "Tap a good player".into()),
        (_, "Evil Twin") if holder.is_some_and(good) => {
            (others(&|p| !good(p)), "Tap an evil player".into())
        }
        (_, "Evil Twin") => (others(&good), "Tap a good player".into()),
        // Their own red herring is fine.
        (_, "Fortune Teller") => {
            let all = game.players.iter().filter(|p| good(p));
            let all = all.map(|p| p.name.clone()).collect();
            (all, "Tap a good player".into())
        }
        (_, name) => {
            // One of those they chose, or the Sailor.
            let sailor = holder.filter(|_| name == "Sailor");
            let sailor = sailor.map(|p| p.name.clone());
            let mut can: Vec<String> = picked.iter().map(|n| n.to_string()).collect();
            can.extend(sailor.filter(|name| !picked.contains(&name.as_str())));
            (can, "Tap who is drunk".into())
        }
    }
}

/// Whether they may choose nobody, and that is the end of it.
fn may_decline(game: &GameStateBase, step: &NightStepOut) -> bool {
    let may = [
        "Assassin",
        "Barber",
        "Gossip",
        "Moonchild",
        "Professor",
        "Seamstress",
    ];
    let name = step.step.name.as_str();
    may.contains(&name) || (name == "Po" && !is_charged(game, step))
}

fn pick_label(game: &GameStateBase, step: &NightStepOut) -> &'static str {
    match step.step.name.as_str() {
        "Poisoner" => "Poisoned tonight and tomorrow",
        "Monk" => "Safe from the Demon",
        "Butler" => "Master",
        "Ravenkeeper" => "Learns the character of",
        "Pukka" => "Poisoned now",
        "Moonchild" => "Chose, on learning of their death",
        "Gossip" => "Dies, if what they said was true",
        "Barber" => "Swap characters",
        _ if matches!(Picks::of(game, step), Picks::Attack(_)) => "Attacked",
        _ => "Chosen",
    }
}

impl Turn {
    pub fn new(game: &GameStateBase, step: &NightStepOut, draft: &Draft) -> Self {
        let wake = match &draft.by {
            Some(by) => std::slice::from_ref(by),
            None => &step.wake,
        };
        let holder = match wake {
            [only] => player(game, only),
            _ => None,
        };
        let picks = Picks::of(game, step);
        let picked = picked(game, step, draft);
        let mut turn = Self {
            title: match holder {
                Some(player) => player.name.clone(),
                None => label(step, draft),
            },
            sub: match (holder, step.step.name.as_str()) {
                (Some(player), _) if player.true_character != player.character.name => format!(
                    "The {}, who thinks they are the {}",
                    player.true_character, player.character.name
                ),
                (Some(player), _) => polish(&player.character.name),
                (None, "Dusk") => "Everyone closes their eyes".into(),
                (None, _) => list(wake),
            },
            role: holder.map(|player| player.character.name.clone()),
            wake: wake.to_vec(),
            ask: match &step.skip {
                Some(why) => polish(why) + ".",
                None => ask(game, step, wake),
            },
            ..Self::default()
        };
        if step.skip.is_some() {
            return turn;
        }

        if picks.count() > 0 {
            let how_many = match picks.count() {
                1 => "a player",
                2 => "two players",
                _ => "three players",
            };
            let may_decline = may_decline(game, step);
            let text = if picked.is_empty() {
                let if_any = if may_decline { ", or nobody" } else { "" };
                format!("Tap {how_many}{if_any}")
            } else {
                list(&picked)
            };
            turn.chosen = Some((pick_label(game, step).into(), text));
            if !draft.done {
                turn.barred = barred(game, step, wake, &picked);
            }
            // Choosing nobody is an answer for those who may.
            let declined = picked.is_empty() && may_decline;
            turn.waiting = picked.len() < picks.count() && !declined;
        }
        let before = match picks {
            Picks::Handover(reminder) if !draft.done => marked(game, step, reminder),
            _ => Vec::new(),
        };
        match (picks, step.step.name.as_str()) {
            _ if draft.done => turn.effect = Some("This is done. Undo to change it.".into()),
            (Picks::Attack(_), _) => {
                // With nobody awake it is still somebody's doing.
                let attacker = holder.or(after::source(game, step));
                turn.attack(game, step, attacker, &picked, draft);
            }
            (Picks::Handover(_), "Pukka") if !picked.is_empty() => {
                turn.attack(game, step, holder, &before, draft);
            }
            _ if is_exorcised(step) => {
                let before = marked(game, step, "Poisoned");
                turn.exorcised = true;
                turn.chosen = Some(("Poisoned last night".into(), list(&before)));
                turn.attack(game, step, after::source(game, step), &before, draft);
            }
            (_, "Exorcist" | "Devil's Advocate") => {
                let before = marked(game, step, "Chosen Last Night");
                let before = Some(before).filter(|b| !b.is_empty());
                turn.effect = before.map(|b| format!("Last night: {}.", list(&b)));
            }
            _ => {}
        }
        turn.set_up(game, step, holder, &picked, draft);
        if !draft.done {
            turn.follow(game, step, holder, &picked, draft);
        }
        turn.pass_on_the_lunatic(game, holder);
        // The new Imp has a screen of their own; this one is still the old Imp's.
        let theirs = |card: &&NightCard| {
            let new = matches!(card.truth, CardContent::NewCharacter { .. });
            !new || draft.by.as_ref().is_none_or(|by| card.show_to.contains(by))
        };
        for (i, card) in step.cards.iter().filter(theirs).enumerate() {
            // Only the first card's answer can be changed.
            let draft = if i == 0 { draft } else { &Draft::default() };
            turn.add_card(game, step, card, &picked, draft);
        }

        if let Some(player) = holder.filter(|p| !p.impairments.is_empty()) {
            let learns = !turn.choices.is_empty() || turn.edit == Some(Edit::Character);
            let mut cards = step.cards.iter();
            let vortox = cards.any(|card| card.honesty == Honesty::MustBeFalse);
            let and = match (learns, vortox) {
                (true, true) => ", but their answer still has to be false",
                (true, false) => " and give any answer",
                _ => "",
            };
            turn.warning = Some(format!(
                "{}. This ability malfunctions, so act as normal{and}.",
                impaired(player)
            ));
            // Said once is enough.
            turn.leeway = None;
        }
        turn.warn_of_the_absent(game, step);
        turn.deny_outsiders(step, holder, draft);
        let denied = turn.choices.iter().any(|c| c.on) && step.cards.is_empty();
        if let Some(missing) = step.missing.as_ref().filter(|_| !denied) {
            turn.waiting = true;
            // The marks and the picks already ask for what they need.
            let asked = turn.marks.iter().any(|m| m.on.is_none()) || picks.count() > 0;
            let bluffs = turn.edit == Some(Edit::Bluffs) && game.demon_bluffs.len() < 3;
            if !asked && !bluffs {
                turn.warning = Some(polish(missing) + ".");
            }
        }
        if turn.record.is_none() && !picked.is_empty() && matches!(picks, Picks::Noted(_)) {
            turn.record = Some(list(&picked));
        }
        turn
    }

    /// Whether tapping `name` can choose them for what is asked now.
    pub fn takes(&self, name: &String) -> bool {
        match self.marks.iter().find(|mark| mark.active) {
            Some(mark) => mark.can.contains(name),
            None => !self.barred.contains(name),
        }
    }

    /// The Imp dies, and nobody was chosen to take over yet.
    pub fn lacks_heir(&self) -> bool {
        self.heir.is_none() && !self.heirs.is_empty()
    }

    /// Whether moving on now would leave out what the choice itself calls for.
    pub fn is_stuck(&self) -> bool {
        self.instead.as_ref().is_some_and(|i| i.on.is_none())
    }

    /// Before the town wakes. `unfinished` are steps without their choice.
    pub fn dawn(game: &GameStateBase, dying: &[String], unfinished: &[String]) -> Self {
        let mut died = game.deaths_to_announce.clone();
        died.extend(
            dying
                .iter()
                .filter(|n| !game.deaths_to_announce.contains(n))
                .cloned(),
        );
        Self {
            title: "Dawn".into(),
            sub: match unfinished.is_empty() {
                true => "Ready to wake the town".into(),
                false => "Not everything is done".into(),
            },
            warning: (!unfinished.is_empty())
                .then(|| format!("Still to do: {}.", list(unfinished))),
            ask: if unfinished.is_empty() {
                "Wait a few seconds, then begin the day.".into()
            } else {
                "Tap a name at the top to go back.".into()
            },
            chosen: (!game.is_first_night || !died.is_empty()).then(|| {
                let died = if died.is_empty() {
                    "Nobody".into()
                } else {
                    list(&died)
                };
                ("Died in the night".into(), died)
            }),
            ..Self::default()
        }
    }

    fn attack(
        &mut self,
        game: &GameStateBase,
        step: &NightStepOut,
        attacker: Option<&PlayerOut>,
        targets: &[&str],
        draft: &Draft,
    ) {
        // Choosing the Goon makes them drunk before anything else.
        let goon = goon(game, step, attacker, &picked(game, step, draft));
        let targets = || targets.iter().filter_map(|n| player(game, n));
        let fate = |target: &PlayerOut| match goon {
            Some(_) => Fate::survives(String::new()),
            _ => attack(game, step, attacker, target),
        };
        let mut notes = Vec::new();
        for target in targets() {
            let fate = fate(target);
            notes.push(fate.why);
            if target.is_alive || target.secretly_alive {
                let decided = draft.dies.iter().find(|(name, _)| *name == target.name);
                let dies = decided.map_or(fate.dies, |(_, dies)| *dies);
                self.victims.push((target.name.clone(), dies));
                if fate.spends && !dies {
                    self.changes.push(after::spend(target));
                }
            }
        }
        let spared = targets().any(|target| {
            // Drunk or poisoned, they just die, or don't if the storyteller says so.
            let able = target.is_alive && target.impairments.is_empty();
            able && target.true_character == "Mayor"
                && fate(target).dies
                && self.victims.contains(&(target.name.clone(), false))
        });
        if spared {
            let mut players = game.players.iter();
            let other = players.find(|p| draft.instead == Some(p.id));
            let fate = other.map(&fate);
            if let (Some(other), Some(fate)) = (other, &fate)
                && other.is_alive
            {
                let mut decided = draft.dies.iter();
                let decided = decided.find(|(name, _)| *name == other.name);
                let dies = decided.map_or(fate.dies, |(_, dies)| *dies);
                self.victims.push((other.name.clone(), dies));
                if fate.spends && !dies {
                    self.changes.push(after::spend(other));
                }
            }
            self.waiting |= other.is_none();
            self.instead = Some(Instead {
                on: other.map(|other| other.name.clone()),
                effect: fate.map(|fate| fate.why).filter(|why| !why.is_empty()),
            });
        }
        notes.retain(|note| !note.is_empty());
        self.effect = Some(notes.join(" ")).filter(|e| !e.is_empty());

        let Some(attacker) = attacker.filter(|_| step.step.name == "Imp") else {
            return;
        };
        if self.victims.contains(&(attacker.name.clone(), true)) {
            // Only choosing themselves lets any Minion take over.
            let chosen = targets().any(|target| target.name == attacker.name);
            self.heirs = heirs(game, chosen);
            self.heir = match (&draft.heir, self.heirs.as_slice()) {
                (Some(heir), all) if all.contains(heir) => Some(heir.clone()),
                (_, [only]) => Some(only.clone()),
                _ => None,
            };
            self.waiting |= self.heir.is_none() && !self.heirs.is_empty();
            if let Some(heir) = self.heir.as_ref().and_then(|name| player(game, name)) {
                let evil = is_evil(heir);
                self.changes.push(Change::Become {
                    who: heir.name.clone(),
                    character: "Imp".into(),
                    evil,
                });
                self.tells
                    .extend(after::is_now(game, &attacker.name, heir, "Imp", evil));
            }
            if self.heirs.is_empty() && chosen {
                self.effect = Some("No Minion is left to become the Imp.".into());
            }
        }
    }

    /// The Demon learns whom the Lunatic chose.
    fn pass_on_the_lunatic(&mut self, game: &GameStateBase, holder: Option<&PlayerOut>) {
        let demon = holder.is_some_and(|p| category(game, p) == Some(CharacterType::Demon));
        let mut players = game.players.iter();
        let lunatic = players.find(|p| p.true_character == "Lunatic");
        let Some(lunatic) = lunatic.filter(|_| demon) else {
            return;
        };
        let chose = game.players.iter().filter(|p| {
            let mut reminders = p.reminders.iter();
            reminders.any(|r| r.name == "Chosen" && r.source.as_ref() == Some(&lunatic.name))
        });
        let chose: Vec<&str> = chose.map(|p| p.name.as_str()).collect();
        if !chose.is_empty() {
            self.ask += &format!(
                " First point out {}, whom {}, the Lunatic, chose.",
                list(&chose),
                lunatic.name
            );
        }
    }

    /// A Librarian who may be told anything can be told there are no Outsiders.
    fn deny_outsiders(&mut self, step: &NightStepOut, holder: Option<&PlayerOut>, draft: &Draft) {
        let lies = holder.is_some_and(|p| !p.impairments.is_empty());
        if step.step.name != "Librarian" || !lies || !step.cards.is_empty() {
            return;
        }
        let on = matches!(draft.answer, Some((_, Answer::NoneInPlay)));
        self.choices = vec![Choice {
            answer: Answer::NoneInPlay,
            text: "No Outsiders".into(),
            note: "Instead of two players",
            on,
        }];
        if on {
            for mark in &mut self.marks {
                mark.active = false;
            }
            self.waiting = false;
            self.none_in_play(CharacterType::Outsider);
            self.truth = Some("There are Outsiders in play.".into());
        }
    }

    fn none_in_play(&mut self, category: CharacterType) {
        let none = match category {
            CharacterType::Townsfolk => "Townsfolk",
            CharacterType::Outsider => "Outsiders",
            CharacterType::Minion => "Minions",
            CharacterType::Demon => "Demons",
            CharacterType::Traveler => "Travellers",
        };
        self.must_show = true;
        self.record = Some(format!("no {none}"));
        self.truth = Some(format!("No {none} are in play."));
        self.faces.push(Face::Card(vec![
            text(format!("No {none}"), 200., true, 0.),
            text("are in play", 96., false, 10.),
        ]));
    }

    /// The reminders that decide what is shown, such as the red herring.
    fn set_up(
        &mut self,
        game: &GameStateBase,
        step: &NightStepOut,
        holder: Option<&PlayerOut>,
        picked: &[&str],
        draft: &Draft,
    ) {
        let picks = Picks::of(game, step);
        // One of those concerned is drunk, once it is known who they are.
        let drunk_after = ["Sailor", "Innkeeper"].contains(&step.step.name.as_str());
        if drunk_after && picked.len() < picks.count() {
            return;
        }
        let shown_from = [
            "Sailor",
            "Innkeeper",
            "Washerwoman",
            "Librarian",
            "Investigator",
            "Fortune Teller",
            "Evil Twin",
            "Grandmother",
        ];
        if !shown_from.contains(&step.step.name.as_str()) {
            return;
        }
        // The herring and the grandchild are chosen once.
        self.marks_last = drunk_after;
        let settled = !game.is_first_night && !drunk_after;
        self.marks = step
            .reminders
            .iter()
            .filter(|r| *r != "Dead" && !matches!(picks, Picks::Reminder(p, _) if p == *r))
            .map(|reminder| {
                let (can, ask) = who_can(game, step, reminder, holder, picked);
                Mark {
                    on: marked(game, step, reminder).first().map(|n| n.to_string()),
                    active: false,
                    reminder: reminder.clone(),
                    can,
                    ask,
                }
            })
            .filter(|mark| !settled || mark.on.is_none())
            .collect();
        // With no Outsiders the Librarian learns just that, unless someone may
        // show as one.
        let none = |card: &NightCard| matches!(card.truth, CardContent::NoneInPlay { .. });
        let optional = step.cards.iter().any(none);
        if optional && self.marks.iter().any(|m| m.can.is_empty()) {
            self.marks.clear();
        }
        let active = match &draft.marking {
            Some(reminder) => self.marks.iter().position(|m| m.reminder == *reminder),
            None if optional => None,
            None => self.marks.iter().position(|m| m.on.is_none()),
        };
        if let Some(active) = active {
            self.marks[active].active = true;
        }
        self.waiting |= !optional && self.marks.iter().any(|m| m.on.is_none());
    }

    fn add_card(
        &mut self,
        game: &GameStateBase,
        step: &NightStepOut,
        card: &NightCard,
        picked: &[&str],
        draft: &Draft,
    ) {
        let basis = format!("{:?} {:?} {picked:?}", card.truth, card.honesty);
        let given = draft.answer.as_ref().filter(|(b, _)| *b == basis);
        let given = given.map(|(_, answer)| answer.clone());
        let title = polish(&card.title);
        let heading = |size: f32| text(&title, size, false, 0.);
        let liable = card.honesty == Honesty::MustBeFalse;
        if card.honesty != Honesty::MustBeTrue && !card.reasons.is_empty() {
            let must = if liable { "must" } else { "may" };
            self.leeway = Some(format!("This {must} be false: {}.", list(&card.reasons)));
        }
        self.before = card
            .previously_shown
            .last()
            .map(|shown| format!("Night {}: {}.", shown.night, polish(&shown.shown)));

        match &card.truth {
            CardContent::Number { value, can_show } => {
                let most = can_show
                    .iter()
                    .copied()
                    .chain([2, *value])
                    .max()
                    .unwrap_or(2);
                // Nobody can tell whether the storyteller forgot to mark them.
                let unmarked = step.step.name == "Juggler" && *value == 0 && !liable;
                if unmarked {
                    self.guessed(given, heading(84.));
                    return;
                }
                self.truth = Some(format!("True answer: {value}.{}", neighbours(game, step)));
                let allowed = Some(can_show.as_slice());
                self.number(*value, most, allowed, given, card.honesty, heading(84.));
            }
            CardContent::YesNo { value } => {
                self.truth = Some(format!("True answer: {}.", yes_no(*value).to_lowercase()));
                self.yes_no(*value, given, card.honesty, None, picked);
            }
            CardContent::YesIfPicked { yes, maybe } => {
                if picked.len() < step.step.choose as usize {
                    return;
                }
                let hit = |list: &[deaths_door::night_info::PickAnswer]| {
                    let hit = list.iter().find(|p| picked.contains(&p.player.as_str()));
                    hit.map(|p| (p.player.clone(), p.because.clone()))
                };
                let truth = hit(yes);
                self.truth = Some(match &truth {
                    Some((name, why)) if why == "Demon" => {
                        format!("True answer: yes, {name} is the Demon.")
                    }
                    Some((name, why)) => {
                        format!("True answer: yes, {name} is the {}.", why.to_lowercase())
                    }
                    None => "True answer: no.".into(),
                });
                let maybe = if truth.is_none() { hit(maybe) } else { None };
                if let Some((name, why)) = &maybe {
                    let who = why.split(',').next().unwrap_or(why);
                    self.leeway = Some(format!(
                        "You may say yes: {name} is the {who}, who can count as the Demon."
                    ));
                }
                let allowed = maybe.is_some().then_some("Allowed");
                self.yes_no(truth.is_some(), given, card.honesty, allowed, picked);
            }
            CardContent::OneOfPlayers {
                character: truth,
                players,
                add_players: 0,
            } => {
                let who = players.join(" or ");
                self.kind = match step.step.name.as_str() {
                    "Washerwoman" => Some(CharacterType::Townsfolk),
                    "Librarian" => Some(CharacterType::Outsider),
                    "Investigator" => Some(CharacterType::Minion),
                    _ => None,
                };
                let told = match (truth, given) {
                    (Some(truth), given) => {
                        let told = self.told(game, truth, given, card.honesty);
                        self.truth = Some(match told.name == truth.name {
                            true => format!("One of them is the {}.", truth.name),
                            false => {
                                format!("True card: {}. This one says {}.", truth.name, told.name)
                            }
                        });
                        Some(told)
                    }
                    // Neither of them is one, so any will do.
                    (None, Some(Answer::Character(name))) => {
                        self.truth = Some(format!("Neither is. This one says {name}."));
                        self.character = Some(name.clone());
                        character(game, &name)
                    }
                    (None, _) => None,
                };
                let Some(told) = told else {
                    self.chosen = Some(("On the card".into(), list(players)));
                    self.truth = Some("Neither is one, so choose what the card says.".into());
                    self.must_show = true;
                    self.edit = Some(Edit::Character);
                    self.waiting = true;
                    return;
                };
                self.chosen = Some(("On the card".into(), list(players)));
                self.record = Some(format!("{who} as the {}", told.name));
                self.must_show = true;
                self.edit = Some(Edit::Character);
                self.faces.push(Face::Card(vec![
                    text(who, 170., true, 0.),
                    text("is the", 84., false, 6.),
                    pictures(vec![told], 300., 130., 20.),
                ]));
            }
            CardContent::OneOfPlayers { players, .. } => {
                self.truth = Some(format!(
                    "{title}: {}, and one more you choose.",
                    list(players)
                ));
            }
            CardContent::NoneInPlay { category } => self.none_in_play(*category),
            CardContent::PlayerCharacters { entries } => {
                self.must_show = true;
                if let [only] = entries.as_slice() {
                    let told = self.told(game, &only.character, given, card.honesty);
                    self.truth = Some(match told.name == only.character.name {
                        true => format!("True answer: {}.", told.name),
                        false => {
                            let truth = &only.character.name;
                            format!("True answer: {truth}. The card says {}.", told.name)
                        }
                    });
                    if self.chosen.is_none() {
                        self.chosen = Some((title.clone(), only.player.clone()));
                    }
                    self.record = Some(format!("{} as the {}", only.player, told.name));
                    self.edit = Some(Edit::Character);
                    self.faces.push(Face::Card(vec![
                        text(format!("{} is the", only.player), 96., false, 0.),
                        pictures(vec![told], 420., 160., 24.),
                    ]));
                } else {
                    let says = |e: &deaths_door::night_info::PlayerCharacter| {
                        format!("{} is the {}", e.player, e.character.name)
                    };
                    let all: Vec<String> = entries.iter().map(says).collect();
                    self.truth = Some(list(&all) + ".");
                    self.record = Some(list(&all));
                    let mut parts = vec![heading(76.)];
                    parts.extend(all.iter().map(|says| text(says, 110., true, 16.)));
                    self.faces.push(Face::Card(parts));
                }
            }
            CardContent::Characters { characters } => {
                let names: Vec<&str> = characters.iter().map(|c| c.name.as_str()).collect();
                self.must_show = true;
                self.truth = Some(list(&names) + ".");
                self.record = Some(list(&names));
                let (icon, size) = if names.len() == 1 {
                    (420., 160.)
                } else {
                    (240., 72.)
                };
                self.faces.push(Face::Card(vec![
                    heading(84.),
                    pictures(characters.clone(), icon, size, 30.),
                ]));
            }
            CardContent::MinionInfo { demons, minions } => {
                self.must_show = true;
                let mut parts = vec![
                    text("The Demon is", 100., false, 0.),
                    text(list(demons), 280., true, 0.),
                ];
                if minions.len() > 1 {
                    parts.push(text("The Minions are", 76., false, 56.));
                    parts.push(text(list(minions), 130., true, 0.));
                }
                self.faces.push(Face::Card(parts));
            }
            CardContent::DemonInfo {
                minions,
                bluffs,
                lunatics,
            } => {
                let names: Vec<&str> = bluffs.iter().map(|b| b.name.as_str()).collect();
                self.must_show = true;
                self.edit = Some(Edit::Bluffs);
                self.waiting = names.len() < 3;
                self.chosen = Some((
                    "Not in play".into(),
                    if names.is_empty() {
                        "No bluffs yet".into()
                    } else {
                        list(&names)
                    },
                ));
                if names.is_empty() {
                    return;
                }
                let mut parts = Vec::new();
                if !minions.is_empty() {
                    let many = minions.len() > 1;
                    let yours = if many {
                        "Your Minions are"
                    } else {
                        "Your Minion is"
                    };
                    parts.push(text(yours, 84., false, 0.));
                    parts.push(text(list(minions), 180., true, 0.));
                }
                if !lunatics.is_empty() {
                    let lunatic = format!("{} is the Lunatic", list(lunatics));
                    parts.push(text(lunatic, 64., true, 10.));
                }
                parts.push(text("These characters are not in play", 64., false, 52.));
                parts.push(pictures(bluffs.clone(), 200., 60., 20.));
                self.faces.push(Face::Card(parts));
            }
            CardContent::NewCharacter { character, .. } => {
                self.must_show = true;
                self.record = Some(format!("the {}", character.name));
                self.faces.push(Face::Card(now_the(character.clone())));
            }
            CardContent::Grimoire => {
                self.must_show = true;
                self.record = Some("the Grimoire".into());
                self.faces.push(Face::Grimoire);
            }
            CardContent::YouDecide { instruction } => {
                // These follow from the picks, which the server hasn't seen.
                let players: Vec<&PlayerOut> =
                    picked.iter().filter_map(|n| player(game, n)).collect();
                match (step.step.name.as_str(), players.as_slice()) {
                    ("Seamstress", [a, b]) => {
                        let same = a.alignment == b.alignment;
                        let which = if same {
                            "the same side"
                        } else {
                            "different sides"
                        };
                        self.truth = Some(format!("True answer: they are on {which}."));
                        self.yes_no(same, given, card.honesty, None, picked);
                    }
                    ("Chambermaid", [a, b]) => {
                        let woke: Vec<&str> = [a, b]
                            .into_iter()
                            .filter(|p| wakes(game, &p.name))
                            .map(|p| p.name.as_str())
                            .collect();
                        let who = match woke.as_slice() {
                            [] => String::new(),
                            [one] => format!(" {one} wakes."),
                            _ => " Both wake.".into(),
                        };
                        self.truth = Some(format!("True answer: {}.{who}", woke.len()));
                        let woke = woke.len() as u32;
                        self.number(woke, 2, None, given, card.honesty, heading(84.));
                        let told = self.record.take().unwrap_or_default();
                        self.record = Some(format!("{told} for {}", list(picked)));
                    }
                    ("Mathematician", _) => {
                        let marked =
                            |p: &&PlayerOut| p.status_effects.iter().any(|e| e == "Abnormal");
                        let count = game.players.iter().filter(marked).count() as u32;
                        self.truth = Some(format!(
                            "{count} marked Abnormal: their ability went wrong because of somebody else’s."
                        ));
                        self.number(count, 5, None, given, card.honesty, heading(76.));
                    }
                    ("Dreamer", [chosen]) => self.dream(game, chosen, given, card.honesty),
                    ("Seamstress" | "Chambermaid" | "Dreamer", _) => {}
                    _ => self.truth = Some(polish(instruction)),
                }
            }
        }
    }

    /// How many the Juggler had right, when nothing was marked during the day.
    fn guessed(&mut self, given: Option<Answer>, heading: Part) {
        self.truth = Some("Nobody is marked Correct. How many did they get right?".into());
        if let Some(Answer::Number(right)) = given {
            self.number(right, 5, None, None, Honesty::MustBeTrue, heading);
        } else {
            let values = (0..=5).map(Answer::Number).collect();
            self.offer(values, &Answer::Number(0), None, false, Honesty::MustBeTrue);
            self.waiting = true;
        }
        // Which of them is true is for the storyteller to say.
        for choice in &mut self.choices {
            choice.on &= !self.waiting;
            choice.note = "";
        }
    }

    /// Sets the choices, and returns the one that stands.
    fn offer(
        &mut self,
        values: Vec<Answer>,
        truth: &Answer,
        given: Option<Answer>,
        liable: bool,
        honesty: Honesty,
    ) -> Answer {
        // The truth unless told otherwise. A Vortox rules it out.
        let usual = match liable {
            true => values.iter().find(|v| *v != truth),
            false => Some(truth),
        };
        let told = given.or(usual.cloned()).unwrap_or(truth.clone());
        self.choices = values
            .into_iter()
            .map(|answer| Choice {
                text: match &answer {
                    Answer::Number(n) => n.to_string(),
                    Answer::YesNo(yes) => yes_no(*yes).into(),
                    Answer::Character(name) => name.clone(),
                    Answer::NoneInPlay => "None".into(),
                },
                note: if answer == *truth { "True" } else { "False" },
                on: answer == told,
                answer,
            })
            .collect();
        self.check(told == *truth, honesty);
        told
    }

    fn yes_no(
        &mut self,
        truth: bool,
        given: Option<Answer>,
        honesty: Honesty,
        allowed: Option<&'static str>,
        picked: &[&str],
    ) {
        let liable = honesty == Honesty::MustBeFalse;
        let values = vec![Answer::YesNo(false), Answer::YesNo(true)];
        let honesty = if allowed.is_some() {
            Honesty::MayBeFalse
        } else {
            honesty
        };
        let told = self.offer(values, &Answer::YesNo(truth), given, liable, honesty);
        if let Some(allowed) = allowed {
            self.choices[1].note = allowed;
        }
        let told = yes_no(told == Answer::YesNo(true));
        self.record = Some(match picked {
            [] => told.to_lowercase(),
            _ => format!("{} for {}", told.to_lowercase(), list(picked)),
        });
        self.faces
            .push(Face::Card(vec![text(told, 500., true, 0.)]));
    }

    fn number(
        &mut self,
        truth: u32,
        most: u32,
        allowed: Option<&[u32]>,
        given: Option<Answer>,
        honesty: Honesty,
        heading: Part,
    ) {
        let values = (0..=most).map(Answer::Number).collect();
        let liable = honesty == Honesty::MustBeFalse;
        // The first false answer may give itself away, such as no steps at all
        // between the Demon and a Minion.
        let allowed = allowed.unwrap_or_default();
        let given = given.or(match (liable, allowed) {
            (true, [first, ..]) => Some(Answer::Number(*first)),
            _ => None,
        });
        let told = self.offer(values, &Answer::Number(truth), given, liable, honesty);
        let Answer::Number(told) = told else { return };
        // Someone may count as something else, which explains some answers only.
        let some = !allowed.is_empty() && allowed.len() <= most as usize;
        if honesty == Honesty::MayBeFalse && some {
            for choice in &mut self.choices {
                let explained = |n| allowed.contains(&n) && n != truth;
                if matches!(choice.answer, Answer::Number(n) if explained(n)) {
                    choice.note = "Allowed";
                }
            }
            if !allowed.contains(&told) {
                self.warning = Some(format!("Nothing in play explains {told}."));
            }
        }
        let words = [
            "none", "one", "two", "three", "four", "five", "six", "seven",
        ];
        let word = words.get(told as usize).copied().unwrap_or_default();
        self.record = Some(told.to_string());
        self.faces.push(Face::Card(vec![
            heading,
            text(told, 480., true, 0.),
            text(word, 96., false, 0.),
        ]));
    }

    /// Two characters for the Dreamer, one of each side. Either can be changed;
    /// the good one always comes first, so the order tells nothing.
    fn dream(
        &mut self,
        game: &GameStateBase,
        chosen: &PlayerOut,
        given: Option<Answer>,
        honesty: Honesty,
    ) {
        let Some(truth) = character(game, &chosen.true_character) else {
            return;
        };
        let all = characters(game, Edit::Character);
        // Different every time, but the same whenever the screen is drawn.
        let nth = chosen.id as usize * 7 + game.day_number as usize * 3;
        let invent = |evil: bool| {
            let fits = |c: &&CharacterOut| {
                let taken = game.players.iter().any(|p| p.true_character == c.name);
                is_evil_character(c) == evil && !taken
            };
            let free: Vec<&CharacterOut> = all.iter().filter(fits).collect();
            free.get(nth % free.len().max(1)).map(|c| (*c).clone())
        };
        let side = is_evil_character(&truth);
        let both_false = honesty == Honesty::MustBeFalse;
        let first = if both_false {
            invent(side)
        } else {
            Some(truth.clone())
        };
        let (Some(mut same), Some(mut other)) = (first, invent(!side)) else {
            return;
        };
        if let Some(Answer::Character(name)) = given
            && let Some(given) = character(game, &name)
        {
            if is_evil_character(&given) == side {
                same = given;
            } else {
                other = given;
            }
        }
        self.check(same.name == truth.name, honesty);
        self.character = Some(other.name.clone());
        self.truth = Some(format!("{} is the {}.", chosen.name, truth.name));
        let pair = if side { [other, same] } else { [same, other] };
        self.record = Some(format!(
            "{} as the {} or the {}",
            chosen.name, pair[0].name, pair[1].name
        ));
        self.must_show = true;
        self.edit = Some(Edit::Character);
        self.faces.push(Face::Card(vec![
            text(format!("{} is one of these", chosen.name), 96., false, 0.),
            pictures(pair.to_vec(), 320., 110., 36.),
        ]));
    }

    /// The character a card names: the true one unless the storyteller changed it.
    fn told(
        &mut self,
        game: &GameStateBase,
        truth: &CharacterOut,
        given: Option<Answer>,
        honesty: Honesty,
    ) -> CharacterOut {
        let given = match given {
            Some(Answer::Character(name)) => character(game, &name),
            _ => None,
        };
        let told = given.unwrap_or_else(|| truth.clone());
        self.check(told.name == truth.name, honesty);
        self.character = Some(told.name.clone());
        told
    }

    fn check(&mut self, true_answer: bool, honesty: Honesty) {
        self.warning = match (honesty, true_answer) {
            (Honesty::MustBeTrue, false) => {
                let who = list(&self.wake);
                Some(format!(
                    "{who} is not drunk or poisoned, so this should be true."
                ))
            }
            (Honesty::MustBeFalse, true) => Some("This has to be false tonight.".into()),
            _ => None,
        };
    }

    /// The first card not shown yet that they have to see.
    pub fn next_face(&self, draft: &Draft) -> Option<&Face> {
        let unseen = |face: &&Face| !draft.seen.contains(face);
        self.faces.iter().find(unseen).filter(|_| self.must_show)
    }
}

/// What an answer was given to, so a change of facts drops it.
pub fn basis(step: &NightStepOut, picked: &[&str]) -> Option<String> {
    match step.cards.first() {
        Some(card) => Some(format!("{:?} {:?} {picked:?}", card.truth, card.honesty)),
        // They can still be told that there are no Outsiders.
        None => (step.step.name == "Librarian").then(String::new),
    }
}

fn neighbours(game: &GameStateBase, step: &NightStepOut) -> String {
    let holder = match (step.step.name.as_str(), step.wake.as_slice()) {
        ("Empath", [only]) => player(game, only),
        _ => None,
    };
    holder.map_or(String::new(), |p| {
        let mut around = p.living_neighbors.clone();
        around.dedup();
        format!(" Neighbours are {}.", list(&around))
    })
}

/// Whether an ability wakes them tonight.
fn wakes(game: &GameStateBase, name: &str) -> bool {
    game.night_steps.iter().any(|step| {
        let info = ["Minion Info", "Demon Info"].contains(&step.step.name.as_str());
        !info && step.skip.is_none() && step.wake.iter().any(|w| w == name)
    })
}

fn yes_no(yes: bool) -> &'static str {
    if yes { "Yes" } else { "No" }
}

fn now_the(character: CharacterOut) -> Vec<Part> {
    vec![
        text("You are now the", 96., false, 0.),
        pictures(vec![character], 400., 170., 24.),
    ]
}

pub(super) fn text(text: impl ToString, size: f32, bright: bool, gap: f32) -> Part {
    Part::Text {
        text: text.to_string(),
        size,
        bright,
        gap,
    }
}

pub(super) fn pictures(characters: Vec<CharacterOut>, icon: f32, size: f32, gap: f32) -> Part {
    Part::Characters {
        characters,
        icon,
        size,
        gap,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reminders_say_enough_on_their_own() {
        assert_eq!(brief("Fortune Teller's Red Herring"), "Red herring");
        assert_eq!(brief("Butler's Master"), "Butler’s master");
        assert_eq!(brief("No Ability"), "No ability");
        assert_eq!(brief("Is the Demon"), "Is the Demon");
    }

    #[test]
    fn reminders_are_shortened() {
        assert_eq!(short("Fortune Teller's Red Herring"), "Red herring");
        assert_eq!(short("Butler's Master"), "Master");
        assert_eq!(short("No Ability"), "No ability");
        assert_eq!(short("Is the Demon"), "Is the Demon");
    }

    #[test]
    fn rulebook_text_is_typeset() {
        assert_eq!(
            polish("nod 'yes' or \"no\" for the player's\nneighbors"),
            "nod ‘yes’ or “no” for the player’s neighbours"
        );
    }
}
