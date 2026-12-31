//! Games played press by press. Each stops for pictures on the way, and fails
//! where the app isn't where it should be.

use std::time::Duration;

use deaths_door_tablet::session::Session;
use deaths_door_tablet::ui::{
    Act,
    turn::{Answer, Edit},
};
use gpui::*;
use serde_json::json;

use crate::rig::Rig;

pub const SECTS_AND_VIOLETS: &[&str] = &[
    "Clockmaker",
    "Dreamer",
    "Snake Charmer",
    "Mathematician",
    "Flowergirl",
    "Town Crier",
    "Oracle",
    "Seamstress",
    "Juggler",
    "Sage",
    "Philosopher",
    "Witch",
    "Cerenovus",
    "Pit-Hag",
    "Vortox",
];
pub const BAD_MOON_RISING: &[&str] = &[
    "Grandmother",
    "Sailor",
    "Chambermaid",
    "Exorcist",
    "Innkeeper",
    "Gambler",
    "Gossip",
    "Courtier",
    "Professor",
    "Tea Lady",
    "Moonchild",
    "Godfather",
    "Devil's Advocate",
    "Assassin",
    "Pukka",
];
pub const TWELVE: [(&str, &str); 12] = [
    ("Erin", "Empath"),
    ("Ivy", "Imp"),
    ("Mo", "Monk"),
    ("Sam", "Soldier"),
    ("Cho", "Chef"),
    ("Fae", "Fortune Teller"),
    ("Rae", "Ravenkeeper"),
    ("Una", "Undertaker"),
    ("Pam", "Poisoner"),
    ("Bartholomew", "Butler"),
    ("Spike", "Spy"),
    ("Wes", "Washerwoman"),
];

pub fn first(r: &mut Rig) {
    r.shot("01-start");
    r.act(Act::Elsewhere);
    r.key("1 9 2 . 1 6 8 . 1");
    r.shot("02-address");
    r.act(Act::Here);
    r.tap(Act::Start);
    r.shot("03-tv-empty");
    r.game("trouble_brewing", &TWELVE);
    r.shot("04-tv-ready");
    r.act(Act::Play);
    r.shot("05-dusk");
    r.act(Act::Main);
    println!("step {}", r.step());
    r.shot("06-minions");
    r.act(Act::Main);
    r.shot("07-card-minions");
    r.act(Act::CloseCard);
    r.shot("08-asleep");
    r.act(Act::ToSleep);
    println!("step {}", r.step());
    r.shot("09-demon-no-bluffs");
    r.act(Act::Edit(Edit::Bluffs));
    for b in ["Virgin", "Mayor", "Investigator"] {
        r.act(Act::Pick(b.into()));
    }
    r.shot("10-bluffs");
    r.act(Act::Edit(Edit::Bluffs));
    r.shot("11-demon");
    r.act(Act::Main);
    r.shot("12-card-demon");
    r.act(Act::CloseCard);
    r.act(Act::ToSleep);
    println!("step {}", r.step());
    let s = r.seat("Erin");
    r.tap(s);
    r.shot("13-poisoner");
    r.go("Spy");
    r.shot("14-spy");
    r.act(Act::Main);
    r.shot("15-grimoire");
    r.act(Act::CloseCard);
    r.act(Act::ToSleep);
    r.go("Washerwoman");
    r.shot("16-washer-empty");
    let s = r.seat("Cho");
    r.act(s);
    let s = r.seat("Sam");
    r.act(s);
    r.shot("17-washer");
    r.act(Act::Main);
    r.shot("18-card-washer");
    r.act(Act::CloseCard);
    r.act(Act::ToSleep);
    r.go("Chef");
    r.shot("19-chef");
    r.go("Empath");
    r.shot("20-empath-poisoned");
    r.act(Act::Answer(Answer::Number(2)));
    r.act(Act::Show);
    r.shot("21-card-empath");
    r.act(Act::CloseCard);
    r.act(Act::ToSleep);
    r.go("Fortune Teller");
    r.shot("22-ft-herring");
    let s = r.seat("Una");
    r.act(s);
    r.shot("23-ft");
    let s = r.seat("Spike");
    r.act(s);
    let s = r.seat("Una");
    r.act(s);
    r.shot("24-ft-picked");
    r.act(Act::Main);
    println!("step {}", r.step());
    r.shot("25-butler");
    let s = r.seat("Mo");
    r.act(s);
    r.act(Act::Main);
    r.shot("26-dawn");
    let sheet = Act::Sheet(r.id("Erin"));
    r.act(sheet);
    r.shot("27-sheet");
    r.act(Act::CloseSheet);
    r.act(Act::Main);
    r.shot("28-day");
    let s = r.seat("Bartholomew");
    r.act(s);
    r.shot("29-day-sheet");
    r.act(Act::CloseSheet);
}

pub fn second(r: &mut Rig) {
    r.play();
    r.game(
        "trouble_brewing",
        &[
            ("Theo", "Poisoner"),
            ("Maya", "Empath"),
            ("Nora", "Ravenkeeper"),
            ("Diego", "Virgin"),
            ("Chloe", "Monk"),
            ("Ben", "Scarlet Woman"),
            ("Aisha", "Butler"),
            ("Marcus", "Undertaker"),
            ("Elena", "Fortune Teller"),
            ("Jonah", "Imp"),
            ("Sam", "Soldier"),
            ("Priya", "Mayor"),
        ],
    );
    r.post("/game/day/begin", json!({}));
    r.post("/game/nominations", json!({"player_name":"Diego","voters":["Maya","Nora","Chloe","Ben","Aisha","Marcus","Elena"]}));
    r.draw(6);
    r.act(Act::Play);
    r.shot("30-day-block");
    r.post("/game/day/end", json!({}));
    r.draw(8);
    r.shot("31-day-executed");
    r.main();
    r.shot("32-dusk2");
    assert_eq!(r.step(), "Dusk");
    r.main();
    assert_eq!(r.step(), "Poisoner");
    r.pick("Elena");
    assert!(r.has("Elena", "Poisoned"));
    r.pick("Maya");
    assert!(
        r.has("Maya", "Poisoned") && !r.has("Elena", "Poisoned"),
        "moves"
    );
    r.tap(Act::Undo);
    assert!(
        !r.has("Maya", "Poisoned") && r.has("Elena", "Poisoned"),
        "undo is one step: {:?}",
        r.error()
    );
    r.main();
    assert_eq!(r.step(), "Monk");
    r.pick("Chloe");
    assert!(!r.has("Chloe", "Safe"));
    r.shot("06b-monk");
    r.pick("Priya");
    assert!(r.has("Priya", "Safe"));
    r.main();
    assert_eq!(r.step(), "Imp");
    r.shot("33-imp");
    r.pick("Priya");
    r.shot("34-imp-safe");
    r.pick("Sam");
    r.shot("35-imp-soldier");
    r.pick("Nora");
    r.shot("36-imp-kills");
    r.main();
    assert!(!r.alive("Nora"), "Nora dies");
    assert_eq!(r.step(), "Ravenkeeper");
    r.shot("37-raven");
    r.tap(Act::Undo);
    assert!(r.alive("Nora"), "undo brings Nora back");
    assert_eq!(r.step(), "Imp", "and goes back");
    r.shot("38-undone");
    r.pick("Jonah");
    r.shot("39-starpass");
    r.main();
    r.shot("40-new-imp");
    assert_eq!(r.role("Ben"), "Imp");
    assert!(!r.alive("Jonah"));
    r.main();
    r.shot("41-card-new-imp");
    r.hold(Act::Card, 300);
    assert!(
        r.cx.read_entity(&r.app, |a, _| a.find(&Act::ToSleep))
            .is_none(),
        "a short hold keeps the card"
    );
    r.hold(Act::Card, 700);
    r.draw(8);
    r.tap(Act::ToSleep);
    println!("after new imp: {}", r.step());
    r.go("Imp");
    r.shot("42-imp-done");
    r.go("Undertaker");
    r.shot("43-undertaker");
    r.main();
    r.hold(Act::Card, 700);
    r.draw(8);
    r.tap(Act::ToSleep);
    assert_eq!(r.step(), "Empath");
    r.shot("44-empath");
    r.main();
    r.pick("Maya");
    r.pick("Ben");
    r.shot("45-ft-poisoned");
}

pub fn third(r: &mut Rig) {
    // The Ravenkeeper, the Drunk, a Recluse, and a day after two deaths.
    r.play();
    r.game(
        "trouble_brewing",
        &[
            ("Theo", "Investigator"),
            ("Maximiliana-Rose", "Empath"),
            ("Nora", "Ravenkeeper"),
            ("Diego", "Recluse"),
            ("Christopher James", "Monk"),
            ("Ben", "Baron"),
            ("Al", "Undertaker"),
            ("Wilhelmina", "Fortune Teller"),
            ("Jonah", "Imp"),
        ],
    );
    r.post(
        "/players/add_status_effect",
        json!({"name":"Theo","status_effect":"Is the Drunk"}),
    );
    r.draw(6);
    r.act(Act::Play);
    r.main();
    println!("{}", r.step());
    r.shot("50-one-minion");
    r.go("Investigator");
    r.pick("Ben");
    r.pick("Nora");
    r.shot("51-drunk-investigator");
    r.tap(Act::Edit(Edit::Character));
    r.shot("52-choose-character");
    r.tap(Act::Pick("Spy".into()));
    r.shot("53-lie");
    r.go("Empath");
    r.shot("54-long-name-recluse");
    r.go("Fortune Teller");
    r.pick("Al");
    r.pick("Diego");
    r.pick("Nora");
    r.shot("55-ft-recluse");
    r.act(Act::Main);
    r.act(Act::Dawn);
    r.main();
    r.post("/game/night/begin", json!({}));
    r.draw(6);
    r.main();
    println!("night 2? {}", r.step());
    r.go("Imp");
    r.pick("Nora");
    r.main();
    assert_eq!(r.step(), "Ravenkeeper");
    r.pick("Diego");
    r.shot("56-raven-recluse");
    r.act(Act::Dawn);
    r.shot("57-dawn");
    r.main();
    r.shot("58-announce");
    r.main();
    r.shot("59-announced");
    r.main();
    r.pick("Nora");
    r.shot("60-dead-sheet");
}

pub fn rules(r: &mut Rig) {
    // Pukka: last night's victim dies when the next is chosen. Shabaloth-like rows, Gossip, Sailor, Exorcist.
    r.play();
    r.game(
        "bad_moon_rising",
        &[
            ("Ola", "Pukka"),
            ("Sal", "Sailor"),
            ("Gus", "Gossip"),
            ("Exo", "Exorcist"),
            ("Inn", "Innkeeper"),
            ("Abe", "Assassin"),
            ("Chad", "Chambermaid"),
            ("Tea", "Tea Lady"),
        ],
    );
    r.act(Act::Play);
    r.go("Sailor");
    r.pick("Gus");
    r.shot("90-sailor");
    assert!(!r.has("Gus", "Drunk"));
    r.pick("Sal");
    assert!(r.has("Sal", "Drunk"));
    r.shot("91-sailor-drunk");
    r.go("Pukka");
    r.pick("Exo");
    assert!(!r.has("Exo", "Poisoned"), "only once the step ends");
    r.main();
    assert!(r.has("Exo", "Poisoned"));
    r.act(Act::Dawn);
    r.main();
    r.post("/game/night/begin", json!({}));
    r.draw(8);
    r.go("Pukka");
    r.shot("92-pukka-2");
    r.pick("Inn");
    r.shot("93-pukka-2-chosen");
    r.main();
    assert!(
        !r.alive("Exo") && r.has("Inn", "Poisoned"),
        "{:?}",
        r.error()
    );
    r.go("Gossip");
    r.pick("Chad");
    r.shot("94-gossip");
    r.main();
    assert!(!r.alive("Chad"));
    r.post("/game/new", json!({"script_name":"bad_moon_rising"}));
    r.game(
        "bad_moon_rising",
        &[
            ("Sha", "Shabaloth"),
            ("Exo", "Exorcist"),
            ("Chad", "Chambermaid"),
            ("Tea", "Tea Lady"),
            ("Gam", "Gambler"),
            ("God", "Godfather"),
            ("Moo", "Moonchild"),
            ("Flo", "Fool"),
        ],
    );
    r.act(Act::Play);
    r.act(Act::Dawn);
    r.main();
    r.post("/game/night/begin", json!({}));
    r.draw(8);
    r.go("Exorcist");
    r.pick("Gam");
    r.main();
    assert!(r.has("Gam", "Chosen"));
    r.go("Shabaloth");
    r.pick("Gam");
    r.pick("Flo");
    r.shot("95-shabaloth");
    r.tap(Act::Dies("Flo".into(), true));
    r.main();
    assert!(r.alive("Gam") && !r.alive("Flo"));
    r.go("Chambermaid");
    r.pick("Exo");
    r.pick("Moo");
    r.shot("96-chambermaid");
    r.act(Act::Dawn);
    r.main();
    r.post("/game/night/begin", json!({}));
    r.draw(8);
    r.go("Exorcist");
    r.shot("97-exorcist-2");
    r.pick("Gam");
    r.shot("97b-not-again");
    r.go("Chambermaid");
    r.pick("Chad");
    r.pick("Flo");
    r.shot("97c-chambermaid");
    r.game(
        "sects_and_violets",
        &[
            ("Dee", "Dreamer"),
            ("Sea", "Seamstress"),
            ("Wit", "Witch"),
            ("Fan", "Fang Gu"),
            ("Clo", "Clockmaker"),
            ("Sno", "Snake Charmer"),
        ],
    );
    r.act(Act::Play);
    r.go("Dreamer");
    r.pick("Fan");
    r.shot("98-dreamer");
    r.act(Act::Show);
    r.shot("99-dreamer-card");
    r.act(Act::CloseCard);
    r.act(Act::ToSleep);
    r.go("Snake Charmer");
    r.pick("Fan");
    assert!(!r.has("Fan", "Poisoned"));
    r.shot("99b-snake");
}

pub fn sizes(r: &mut Rig) {
    let names = [
        "Maximiliana-Rose",
        "Bo",
        "Christopher James",
        "Ann",
        "Wilhelmina",
        "Al",
        "Bartholomew",
        "Theo",
        "Anneliese",
        "Jo",
        "Guinevere",
        "Sam",
        "Oluwaseun",
        "Priya",
        "Alexandra",
    ];
    let roles = [
        "Fortune Teller",
        "Imp",
        "Washerwoman",
        "Poisoner",
        "Ravenkeeper",
        "Baron",
        "Investigator",
        "Empath",
        "Undertaker",
        "Scarlet Woman",
        "Butler",
        "Chef",
        "Librarian",
        "Saint",
        "Virgin",
    ];
    r.play();
    for n in [5, 7, 13, 15] {
        let all: Vec<(&str, &str)> = names.iter().copied().zip(roles).take(n).collect();
        r.game("trouble_brewing", &all);
        r.act(Act::Play);
        r.go("Fortune Teller");
        r.pick(names[3]);
        r.pick(names[4]);
        r.pick(names[2]);
        r.shot(&format!("7{}-{n}-players", n % 10));
        if n == 15 {
            let s = r.seat(names[0]);
            r.hold(s, 500);
            r.shot("76-15-sheet");
            r.tap(Act::CloseSheet);
            r.go("Minion Info");
            r.shot("77-15-minions");
            r.act(Act::Main);
            r.shot("78-15-card");
            r.act(Act::CloseCard);
            r.act(Act::ToSleep);
        }
    }
}

pub fn edition(r: &mut Rig, script: &str, roles: &[&str], tag: &str) {
    let names = [
        "Theo", "Maya", "Nora", "Diego", "Chloe", "Ben", "Aisha", "Marcus", "Elena", "Jonah",
        "Sam", "Priya", "Kit", "Wren", "Ola",
    ];
    let all: Vec<(&str, &str)> = names.iter().copied().zip(roles.iter().copied()).collect();
    r.play();
    r.game(script, &all);
    r.act(Act::Play);
    let sheet = Act::Sheet(r.id("Theo"));
    r.act(sheet);
    r.shot(&format!("{tag}0-sheet"));
    r.act(Act::CloseSheet);
    for night in 1..=2 {
        let steps: Vec<String> = r.cx.read_entity(&r.app, |a, _| {
            a.state()
                .unwrap()
                .base
                .night_steps
                .iter()
                .filter(|s| s.skip.is_none())
                .map(|s| s.step.name.clone())
                .collect()
        });
        println!("{tag} night {night}: {steps:?}");
        for (i, step) in steps.iter().enumerate() {
            if step == "Dusk" || step == "Dawn" {
                continue;
            }
            r.go(step);
            if r.step() != *step {
                println!("can't go to {step}: {:?}", r.error());
                continue;
            }
            let s = r.seat(names[(i * 5 + 3) % names.len()]);
            r.act(s);
            let s = r.seat(names[(i * 5 + 4) % names.len()]);
            r.act(s);
            r.shot(&format!(
                "{tag}{night}-{i:02}-{}",
                step.replace([' ', '\''], "")
            ));
        }
        r.act(Act::Dawn);
        r.act(Act::Main);
        r.draw(8);
        r.post("/game/night/begin", json!({}));
        r.draw(8);
    }
}

pub fn trouble(r: &mut Rig, port: u16) {
    let folder = std::env::current_dir().unwrap().join("target/data/remote");
    let _ = std::fs::remove_dir_all(&folder);
    let host = Session::host(&folder.join("games.db"), port + 50).unwrap();
    r.act(Act::Elsewhere);
    r.key(&format!(
        "1 2 7 . 0 . 0 . 1 : {}",
        (port + 50)
            .to_string()
            .chars()
            .map(String::from)
            .collect::<Vec<_>>()
            .join(" ")
    ));
    r.key("enter");
    r.draw(8);
    r.port = port + 50;
    r.shot("80-remote-empty");
    r.act(Act::Play);
    r.shot("81-no-players");
    r.game("trouble_brewing", &TWELVE);
    r.key("enter");
    println!("step {}", r.step());
    r.go("Poisoner");
    r.pick("Mo");
    assert!(r.has("Mo", "Poisoned"));
    r.key("ctrl-z");
    assert!(!r.has("Mo", "Poisoned"), "ctrl-z");
    r.key("left");
    println!("back at {}", r.step());
    // Someone else changes the game: undo takes back the latest event.
    r.go("Poisoner");
    r.pick("Mo");
    r.post(
        "/players/add_status_effect",
        json!({"name":"Cho","status_effect":"Safe"}),
    );
    r.draw(6);
    r.tap(Act::Undo);
    assert!(
        r.has("Mo", "Poisoned") && !r.has("Cho", "Safe"),
        "undoes only the other device's change"
    );
    let v = r.version();
    drop(host);
    r.draw(20);
    r.shot("82-offline");
    r.pick("Sam");
    r.draw(20);
    r.shot("83-failed");
    let sam = r.id("Sam");
    r.act(Act::Sheet(sam));
    r.act(Act::Reminder("Safe".into()));
    r.draw(20);
    r.shot("83b-failed-on-sheet");
    assert!(r.shows(Act::TryAgain));
    r.tap(Act::CloseError);
    r.tap(Act::CloseSheet);
    r.pick("Sam");
    r.draw(20);
    let _host = Session::host(&folder.join("games.db"), port + 50).unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    r.draw(30);
    r.tap(Act::TryAgain);
    r.draw(10);
    println!("version {v} -> {}, error {:?}", r.version(), r.error());
    assert!(
        r.has("Sam", "Poisoned") && !r.has("Mo", "Poisoned"),
        "retry"
    );
    r.shot("84-back");
    let s = r.seat("Sam");
    r.hold(s, 500);
    r.tap(Act::Reminder("Poisoned".into()));
    assert!(!r.has("Sam", "Poisoned"));
    r.tap(Act::Alive(false));
    assert!(!r.alive("Sam"));
    r.shot("85-sheet-dead");
}
pub const TOWN: [(&str, &str); 12] = [
    ("Maya", "Empath"),
    ("Theo", "Poisoner"),
    ("Priya", "Washerwoman"),
    ("Sam", "Chef"),
    ("Jonah", "Imp"),
    ("Elena", "Fortune Teller"),
    ("Marcus", "Undertaker"),
    ("Aisha", "Butler"),
    ("Ben", "Scarlet Woman"),
    ("Chloe", "Slayer"),
    ("Diego", "Virgin"),
    ("Nora", "Ravenkeeper"),
];
impl Rig {
    fn block(&self) -> Option<(String, Option<u32>)> {
        self.cx.read_entity(&self.app, |a, _| {
            a.state()
                .unwrap()
                .base
                .chopping_block
                .clone()
                .map(|b| (b.player_name, b.votes))
        })
    }
    fn base<T>(&self, f: impl Fn(&deaths_door::routes::game::GameStateResponse) -> T) -> T {
        self.cx.read_entity(&self.app, |a, _| f(a.state().unwrap()))
    }
    fn shows(&self, act: Act) -> bool {
        self.cx
            .read_entity(&self.app, |a, _| a.find(&act))
            .is_some()
    }
    /// Nominate and count: yes for those in `yes`, no for the others.
    fn vote(&mut self, by: &str, who: &str, yes: &[&str]) {
        self.pick(by);
        self.pick(who);
        self.draw(6);
        self.tap(Act::Main);
        self.draw(6);
        for name in yes {
            self.pick(name);
        }
        self.draw(6);
    }
}

pub fn day(r: &mut Rig) {
    use deaths_door_tablet::ui::today::{Choice, View};
    r.play();
    r.game("trouble_brewing", &TOWN);
    r.act(Act::Play);
    r.go("Poisoner");
    r.pick("Maya");
    r.go("Butler");
    r.pick("Marcus");
    r.act(Act::Dawn);
    r.main();
    r.shot("d01-dawn-quiet");
    r.tap(Act::Peek);
    r.shot("d02-dawn-secrets");
    r.cx.executor().advance_clock(Duration::from_secs(11));
    r.draw(3);
    r.shot("d03-hidden-again");
    r.main();
    r.shot("d04-town");
    r.tap(Act::TimerSet(180));
    r.tap(Act::TimerRun);
    r.draw(6);
    r.draw(24);
    assert!(r.base(|s| s.timer.is_running));
    std::thread::sleep(Duration::from_millis(1100));
    r.draw(6);
    r.shot("d05-running");
    assert!(r.base(|s| s.timer.seconds < 180));
    r.tap(Act::TimerRun);
    r.tap(Act::TimerAdd(-60));
    assert!(
        r.base(|s| !s.timer.is_running && s.timer.seconds < 121),
        "{}",
        r.base(|s| s.timer.seconds)
    );
    r.shot("d06-paused");
    r.tap(Act::Peek);
    r.shot("d07-roles");
    r.tap(Act::Main);
    r.shot("d08-who");
    r.pick("Elena");
    r.shot("d09-whom");
    r.pick("Theo");
    r.shot("d10-ready");
    r.draw(6);
    r.tap(Act::Main);
    r.shot("d11-count-start");
    r.pick("Priya");
    r.shot("d12-first-hand");
    assert_eq!(
        r.base(|s| s.vote_in_progress.as_ref().unwrap().voters.clone()),
        ["Priya"]
    );
    r.pick("Sam");
    assert_eq!(r.base(|s| s.vote_in_progress.as_ref().unwrap().votes), 2);
    r.tap(Act::Undo);
    assert_eq!(
        r.base(|s| s.vote_in_progress.as_ref().unwrap().votes),
        1,
        "undo lowers the hand on the TV too"
    );
    r.pick("Sam");
    r.pick("Aisha");
    r.shot("d13-butler");
    r.pick("Aisha");
    assert_eq!(
        r.base(|s| s.vote_in_progress.as_ref().unwrap().votes),
        2,
        "a second tap lowers it"
    );
    r.shot("d15-not-enough");
    r.tap(Act::Main);
    r.shot("d16-counted");
    assert_eq!(r.block(), None);
    r.tap(Act::Undo);
    assert!(
        r.base(|s| s.vote_in_progress.is_some() && s.base.nominations_today.is_empty()),
        "undo reopens the count"
    );
    assert_eq!(r.base(|s| s.vote_in_progress.as_ref().unwrap().votes), 2);
    r.shot("d17-reopened");
    r.draw(6);
    r.tap(Act::Main);
    r.draw(6);
    r.tap(Act::Main);
    r.vote(
        "Priya",
        "Ben",
        &["Maya", "Priya", "Sam", "Jonah", "Elena", "Chloe"],
    );
    r.shot("d18-goes-on");
    r.tap(Act::Main);
    assert_eq!(r.block(), Some(("Ben".into(), Some(6))));
    r.shot("d19-on-block");
    r.draw(6);
    r.tap(Act::Main);
    r.vote(
        "Maya",
        "Jonah",
        &["Maya", "Elena", "Marcus", "Aisha", "Chloe", "Diego"],
    );
    r.shot("d20-tie");
    r.tap(Act::Main);
    assert_eq!(r.block(), None);
    r.shot("d21-tied");
    r.tap(Act::View(View::Town));
    r.shot("d22-town-tied");
    r.tap(Act::View(View::Sundown));
    r.shot("d23-sundown-tie");
    r.tap(Act::Recount("Jonah".into()));
    r.shot("d24-recount");
    r.pick("Nora");
    r.draw(6);
    r.tap(Act::Main);
    assert_eq!(r.block(), Some(("Jonah".into(), Some(7))));
    r.shot("d25-corrected");
    r.tap(Act::Choose(Choice::Player("Ben".into())));
    r.shot("d26-against");
    r.tap(Act::Choose(Choice::Player("Jonah".into())));
    r.draw(6);
    r.tap(Act::Main);
    assert_eq!(r.role("Ben"), "Imp");
    assert!(!r.alive("Jonah"));
    r.shot("d27-executed");
    assert!(!r.shows(Act::KeepPlaying), "the Scarlet Woman took over");
    r.tap(Act::Undo);
    assert_eq!(r.role("Ben"), "Scarlet Woman");
    assert!(r.alive("Jonah"));
    r.shot("d28-undone");
    r.draw(6);
    r.tap(Act::Main);
    r.main();
    r.shot("d29-night2");
    assert_eq!(r.step(), "Dusk");
    r.main();
    println!("night 2: {}", r.step());
    r.go("Scarlet Woman");
    r.shot("d30-told");
    r.go("Imp");
    r.pick("Nora");
    r.main();
    r.act(Act::Dawn);
    r.main();
    r.shot("d31-dawn-death");
    r.tap(Act::MoreWays);
    r.tap(Act::Found(1));
    r.shot("d32-found");
    r.main();
    r.shot("d33-announced");
    r.main();
    // The Virgin, and a shot from the Slayer at the Demon.
    r.main();
    r.pick("Maya");
    r.pick("Diego");
    r.shot("d34-virgin");
    r.tap(Act::HoldVote);
    assert!(r.base(|s| s.vote_in_progress.is_some()));
    r.tap(Act::CancelVote);
    r.shot("d35-cancelled");
    r.pick("Maya");
    r.pick("Diego");
    r.draw(6);
    r.tap(Act::Main);
    assert!(!r.alive("Maya") && r.has("Diego", "No Ability"));
    r.shot("d36-virgin-executed");
    r.tap(Act::Undo);
    assert!(r.alive("Maya") && !r.has("Diego", "No Ability"));
    r.tap(Act::View(View::Town));
    r.pick("Chloe");
    r.shot("d37-sheet");
    r.tap(Act::Peek);
    r.shot("d38-sheet-shown");
    r.tap(Act::Shoot);
    r.shot("d39-shoot");
    r.pick("Theo");
    r.shot("d40-miss");
    r.pick("Ben");
    r.shot("d41-hit");
    r.draw(6);
    r.tap(Act::Main);
    assert!(!r.alive("Ben") && r.has("Chloe", "No Ability"));
    r.shot("d42-told");
    assert!(r.shows(Act::KeepPlaying));
    r.tap(Act::KeepPlaying);
    r.draw(6);
    r.tap(Act::Main);
    r.shot("d43-kept-playing");
    r.tap(Act::Undo);
    assert!(r.shows(Act::KeepPlaying), "it offers to end the game again");
    r.tap(Act::Undo);
    assert!(r.alive("Ben"));
    r.pick("Chloe");
    r.tap(Act::Shoot);
    r.pick("Ben");
    r.draw(6);
    r.tap(Act::Main);
    r.draw(6);
    r.tap(Act::Main);
    assert!(r.base(|s| s.base.winner.is_some()));
    r.shot("d44-good-wins");
    r.tap(Act::Main);
    r.shot("d45-reveal-one");
    r.pick("Theo");
    r.shot("d46-reveal-evil");
    r.tap(Act::CopyJournal);
    r.draw(8);
    r.shot("d47-copied");
    println!(
        "{}",
        r.cx.update(|cx| cx.read_from_clipboard())
            .and_then(|c| c.text())
            .unwrap_or_default()
    );
    r.tap(Act::OtherSide);
    r.shot("d48-evil-wins");
    r.tap(Act::RevealAll);
    r.shot("d49-everyone");
    r.tap(Act::HideAll);
    r.shot("d50-hidden");
}

pub fn dusk(r: &mut Rig) {
    use deaths_door_tablet::ui::today::{Choice, View};
    // Long names, travelers, a Judge, and an execution somebody might survive.
    r.play();
    r.game(
        "bad_moon_rising",
        &[
            ("Maximiliana-Rose", "Pukka"),
            ("Bo", "Sailor"),
            ("Christopher James", "Pacifist"),
            ("Ann", "Gossip"),
            ("Wilhelmina", "Tea Lady"),
            ("Al", "Fool"),
            ("Bartholomew", "Gambler"),
            ("Jo", "Assassin"),
            ("Anneliese", "Goon"),
            ("Theo", "Courtier"),
            ("Guinevere", "Innkeeper"),
            ("Sam", "Professor"),
            ("Priya", "Minstrel"),
        ],
    );
    r.post(
        "/players/add_traveler",
        json!({"name":"Judy","traveler":"Judge","alignment":"good"}),
    );
    r.post(
        "/players/add_traveler",
        json!({"name":"Trav","traveler":"Matron","alignment":"evil"}),
    );
    r.draw(8);
    r.act(Act::Play);
    r.act(Act::Dawn);
    r.main();
    r.main();
    r.shot("e01-town-15");
    r.main();
    r.shot("e02-who-15");
    r.tap(Act::Exile);
    r.pick("Trav");
    r.shot("e03-exile");
    r.draw(6);
    r.tap(Act::Main);
    r.shot("e04-exile-count");
    for n in [
        "Maximiliana-Rose",
        "Bo",
        "Christopher James",
        "Ann",
        "Wilhelmina",
        "Al",
        "Bartholomew",
        "Jo",
        "Trav",
    ] {
        r.pick(n);
    }
    r.shot("e05-exiled");
    r.tap(Act::Main);
    r.shot("e06-gone");
    assert!(!r.alive("Trav"));
    r.draw(6);
    r.tap(Act::Main);
    r.vote("Maximiliana-Rose", "Christopher James", &["Bo", "Ann"]);
    r.shot("e07-judge");
    r.tap(Act::Judge(deaths_door::game_state::JudgeRuling::Pass));
    println!("{:?} {:?}", r.block(), r.error());
    r.shot("e08-judged");
    r.tap(Act::Main);
    r.shot("e09-sundown");
    r.tap(Act::Fate(Some(
        deaths_door::game_state::ExecutionResult::Survived,
    )));
    r.draw(6);
    r.shot("e10-survives");
    r.tap(Act::Main);
    assert!(r.alive("Christopher James"));
    r.shot("e11-survived");
    r.main();
    // Two deaths, and nominations enough to fill the list.
    r.post("/players/set_alive", json!({"name":"Bo","is_alive":false}));
    r.post(
        "/players/set_alive",
        json!({"name":"Guinevere","is_alive":false}),
    );
    r.draw(6);
    r.act(Act::Dawn);
    r.main();
    r.shot("e12-two");
    r.main();
    r.shot("e13-second");
    r.main();
    r.shot("e14-both");
    r.main();
    for (by, who) in [
        ("Ann", "Theo"),
        ("Theo", "Ann"),
        ("Al", "Jo"),
        ("Jo", "Al"),
        ("Sam", "Priya"),
        ("Priya", "Sam"),
        ("Judy", "Anneliese"),
        ("Anneliese", "Bo"),
    ] {
        r.post(
            "/game/nominations",
            json!({"player_name":who,"nominator":by,"voters":["Ann","Al"]}),
        );
    }
    r.draw(8);
    r.shot("e15-town");
    r.act(Act::View(View::Sundown));
    r.shot("e16-many");
    r.tap(Act::Choose(Choice::Player("Bo".into())));
    r.draw(6);
    r.tap(Act::Main);
    r.shot("e17-already-dead");
    r.tap(Act::Undo);
    r.act(Act::View(View::Nominate));
    r.shot("e18-most-used");
    // Down to the last three.
    for n in [
        "Christopher James",
        "Ann",
        "Wilhelmina",
        "Al",
        "Bartholomew",
        "Jo",
        "Theo",
        "Sam",
        "Judy",
    ] {
        r.post("/players/set_alive", json!({"name":n,"is_alive":false}));
    }
    r.draw(8);
    r.act(Act::View(View::Town));
    r.shot("e19-three-left");
    println!("{:?}", r.base(|s| s.base.game_over.clone()));
    r.tap(Act::View(View::Sundown));
    r.tap(Act::Choose(Choice::Player("Anneliese".into())));
    r.draw(6);
    r.tap(Act::Main);
    r.shot("e20-evil");
    r.main();
    r.shot("e21-evil-wins");
    r.tap(Act::Main);
    r.shot("e22-reveal-15");
}
use deaths_door_tablet::ui::{plan::Step, setup::Do};
pub const REGULARS: [&str; 12] = [
    "Theo", "Maya", "Nora", "Diego", "Chloe", "Ben", "Aisha", "Marcus", "Elena", "Jonah", "Sam",
    "Priya",
];
impl Rig {
    fn set(&mut self, act: Do) {
        self.tap(Act::Setup(act));
    }
    fn has_button(&self, act: Do) -> bool {
        self.shows(Act::Setup(act))
    }
    fn typed(&mut self, name: &str) {
        self.letters(name);
        self.key("enter");
    }
    fn letters(&mut self, name: &str) {
        for c in name.chars() {
            let k = Keystroke {
                modifiers: Modifiers::default(),
                key: c.to_string(),
                key_char: Some(c.to_string()),
            };
            self.cx
                .update_window(self.w, |_, window, cx| {
                    window.dispatch_keystroke(k, cx);
                })
                .unwrap();
        }
        self.draw(1);
    }
    /// Through the keyboard on the screen.
    fn written(&mut self, name: &str) {
        self.cx.simulate_input(self.w, name);
        self.draw(2);
    }
    fn drag(&mut self, act: Act, to: Act, shot: Option<&str>) {
        let (a, b) = (self.at(&act), self.at(&to));
        self.touch(TouchPhase::Started, a);
        for i in 1..=6 {
            self.touch(TouchPhase::Moved, a + (b - a) * (i as f32 / 6.));
            self.draw(1);
        }
        if let Some(s) = shot {
            self.shot(s);
        }
        self.touch(TouchPhase::Ended, b);
        self.draw(12);
    }
    fn bag(&mut self, names: &[&str]) {
        for n in names {
            self.set(Do::Put((*n).into()));
        }
    }
    fn names(&self) -> Vec<String> {
        self.base(|s| s.base.players.iter().map(|p| p.name.clone()).collect())
    }
}

pub fn plan(r: &mut Rig, port: u16) {
    r.play();
    r.shot("p01-first-start");
    assert!(r.shows(Act::NewGame));
    r.tap(Act::NewGame);
    r.shot("p02-script");
    r.set(Do::Expect(-1));
    r.set(Do::Expect(1));
    r.main();
    r.shot("p03-players-none");
    r.tap(Act::Setup(Do::Field));
    r.shot("p04-field-open");
    r.written("Theo");
    r.shot("p05-typing");
    r.set(Do::Enter);
    for n in &REGULARS[1..4] {
        r.typed(n);
    }
    r.typed("maya");
    r.shot("p06-duplicate");
    r.key("backspace backspace backspace backspace");
    r.draw(4);
    for n in &REGULARS[4..9] {
        r.typed(n);
    }
    r.shot("p07-nine");
    r.set(Do::Seat(2));
    r.shot("p08-changing");
    r.key("backspace backspace backspace backspace");
    r.typed("Eleanor");
    r.set(Do::Seat(2));
    r.set(Do::Along(1));
    r.shot("p09-moved");
    r.tap(Act::Undo);
    r.tap(Act::Undo);
    r.shot("p10-undone");
    r.set(Do::CloseUp);
    r.shot("p11-closed-up");
    r.tap(Act::Undo);
    r.drag(
        Act::Setup(Do::Seat(7)),
        Act::Setup(Do::Seat(1)),
        Some("p12-dragging"),
    );
    r.shot("p13-dropped");
    r.tap(Act::Undo);
    // Closed in the middle, and opened again.
    let old = std::mem::replace(r, Rig::again("plan", port).unwrap());
    drop(old);
    std::thread::sleep(Duration::from_millis(300));
    r.play();
    r.shot("p14-again");
    r.tap(Act::NewGame);
    r.shot("p15-kept");
    for n in &REGULARS[9..] {
        r.typed(n);
    }
    r.shot("p16-full");
    r.main();
    r.shot("p17-bag-empty");
    r.bag(&["Chef", "Empath", "Fortune Teller", "Washerwoman", "Virgin"]);
    r.shot("p18-some");
    r.bag(&["Drunk"]);
    r.shot("p19-drunk-asks");
    r.set(Do::Believe("Monk".into()));
    r.bag(&["Baron"]);
    r.shot("p20-baron");
    r.hold(Act::Setup(Do::Put("Soldier".into())), 500);
    r.shot("p21-about");
    r.set(Do::CloseAbout);
    r.hold(Act::Setup(Do::Put("Imp".into())), 500);
    r.shot("p22-about-demon");
    r.set(Do::CloseAbout);
    r.set(Do::Fill);
    r.shot("p23-filled");
    r.set(Do::Empty);
    r.tap(Act::Undo);
    r.hold(Act::Setup(Do::Put("Drunk".into())), 500);
    r.set(Do::CloseAbout);
    r.set(Do::Deceive("Drunk".into()));
    r.shot("p24-change-belief");
    r.set(Do::CloseBeliefs);
    r.main();
    r.draw(6);
    r.shot("p25-seats");
    assert_eq!(r.names(), REGULARS);
    assert!(r.has_button(Do::Roles), "{:?}", r.error());
    r.set(Do::Roles);
    r.shot("p26-roles");
    r.set(Do::Roles);
    r.drag(
        Act::Setup(Do::Seat(0)),
        Act::Setup(Do::Seat(3)),
        Some("p27-seat-drag"),
    );
    r.shot("p28-seat-moved");
    println!("{:?}", r.names());
    assert_eq!(r.names()[3], "Theo");
    r.set(Do::PutBack);
    assert_eq!(r.names(), REGULARS);
    r.set(Do::Seat(5));
    r.shot("p29-lifted");
    r.set(Do::Seat(9));
    assert_eq!(r.names()[9], "Ben");
    r.set(Do::PutBack);
    r.main();
    r.shot("p30-hand-to");
    r.draw(6);
    r.main();
    r.shot("p31-role-card");
    r.draw(6);
    r.main();
    r.shot("p32-next");
    r.set(Do::StopHanding);
    r.shot("p33-one-seen");
    // A new spelling after dealing isn't another deal.
    r.set(Do::Go(Step::Players));
    r.set(Do::Seat(0));
    r.typed("o");
    r.draw(6);
    assert_eq!(r.names()[0], "Theoo");
    r.set(Do::Go(Step::Seats));
    r.shot("p34-renamed");
    r.set(Do::Phones(true));
    r.shot("p35-phones");
    r.set(Do::ShowOnPhones(true));
    r.draw(4);
    assert!(r.base(|s| s.base.should_reveal_roles));
    r.set(Do::Seen("Maya".into(), true));
    r.shot("p36-on-phones");
    // Closed and opened again between dealing and the night.
    let old = std::mem::replace(r, Rig::again("plan", port).unwrap());
    drop(old);
    std::thread::sleep(Duration::from_millis(300));
    r.play();
    r.shot("p37-again-dealt");
    r.tap(Act::Play);
    r.shot("p38-back-on-seats");
    r.set(Do::Go(Step::Characters));
    r.shot("p39-bag-dealt");
    r.main();
    for _ in 0..12 {
        if !r.has_button(Do::Begin) {
            break;
        }
        r.main();
        r.draw(6);
        r.main();
        r.draw(6);
        r.main();
        r.draw(6);
        if r.has_button(Do::StopHanding) {
            r.set(Do::StopHanding);
        }
    }
    r.shot("p40-all-seen");
    r.main();
    r.draw(6);
    assert_eq!(r.step(), "Dusk");
    assert!(!r.base(|s| s.base.should_reveal_roles));
    r.shot("p41-first-night");
    r.tap(Act::Tv);
    r.shot("p42-tv");
    r.tap(Act::NewGame);
    r.shot("p43-new-game-over-old");
    r.set(Do::Go(Step::Players));
    r.shot("p44-regulars");
    r.set(Do::Regular("Nora".into()));
    r.shot("p45-one-regular");
    r.tap(Act::Undo);
    r.set(Do::LastGame);
    r.shot("p46-last-game");
    r.set(Do::Go(Step::Script));
    r.set(Do::Resume);
    assert_eq!(r.step(), "Dusk");
    r.shot("p47-resumed");
    r.post("/game/end", json!({"winner":"good"}));
    r.draw(8);
    r.shot("p48-over");
    r.act(Act::RevealAll);
    r.shot("p49-play-again");
    r.draw(6);
    r.tap(Act::PlayAgain);
    r.shot("p50-again");
    assert!(r.shows(Act::Main));
}

pub fn tables(r: &mut Rig, port: u16) {
    use deaths_door::script_name::ScriptName;
    let long = [
        "Maximiliana-Rose",
        "Bo",
        "Christopher James",
        "Ann",
        "Wilhelmina",
        "Al",
        "Bartholomew",
        "Theo",
        "Anneliese",
        "Jo",
        "Guinevere",
        "Sam",
        "Oluwaseun",
        "Priya",
        "Alexandra",
    ];
    let folder = std::env::current_dir()
        .unwrap()
        .join("target/data/tables-host");
    let _ = std::fs::remove_dir_all(&folder);
    let host = Session::host(&folder.join("games.db"), port + 50).unwrap();
    r.port = port + 50;
    r.act(Act::Elsewhere);
    for c in format!("127.0.0.1:{}", port + 50).chars() {
        r.act(Act::Type(c));
    }
    r.key("enter");
    r.draw(8);
    r.shot("q01-connected");
    r.tap(Act::NewGame);
    for _ in 0..8 {
        r.set(Do::Expect(-1));
    }
    r.shot("q02-five");
    r.main();
    for n in &long[..5] {
        r.typed(n);
    }
    r.shot("q03-five-players");
    r.main();
    r.shot("q04-five-bag");
    r.set(Do::Fill);
    r.shot("q05-five-filled");
    r.main();
    r.draw(6);
    r.shot("q06-five-seats");
    r.set(Do::Roles);
    r.shot("q07-five-roles");
    r.main();
    r.draw(6);
    r.main();
    r.shot("q08-card");
    r.main();
    r.draw(6);
    r.set(Do::StopHanding);
    r.set(Do::Go(Step::Players));
    for n in &long[5..7] {
        r.typed(n);
    }
    r.shot("q09-seven");
    r.main();
    r.shot("q10-seven-bag");
    r.set(Do::Empty);
    r.set(Do::Fill);
    r.shot("q11-seven-filled");
    for (i, script) in [ScriptName::SectsAndViolets, ScriptName::BadMoonRising]
        .into_iter()
        .enumerate()
    {
        r.set(Do::Go(Step::Script));
        r.set(Do::Script(script));
        r.shot(&format!("q2{i}-script"));
        r.set(Do::Go(Step::Characters));
        r.shot(&format!("q3{i}-bag"));
        r.set(Do::Fill);
        r.shot(&format!("q4{i}-filled"));
        r.set(Do::Empty);
        r.bag(&[["Fang Gu", "Vigormortis"], ["Lunatic", "Godfather"]][i]);
        r.shot(&format!("q5{i}-odd"));
        if r.has_button(Do::CloseBeliefs) {
            r.set(Do::CloseBeliefs);
        }
        r.set(Do::Empty);
    }
    r.set(Do::Go(Step::Players));
    for n in &long[7..] {
        r.typed(n);
    }
    r.shot("q60-fifteen");
    r.typed("Zed");
    r.shot("q61-sixteenth");
    r.key("backspace backspace backspace");
    r.set(Do::Seat(0));
    r.shot("q62-changing-15");
    r.set(Do::CloseSeat);
    r.drag(
        Act::Setup(Do::Seat(14)),
        Act::Setup(Do::Seat(1)),
        Some("q63-drag-15"),
    );
    r.tap(Act::Undo);
    r.main();
    r.bag(&["Lunatic"]);
    r.shot("q64-lunatic");
    r.hold(Act::Setup(Do::Believe("Pukka".into())), 500);
    r.shot("q65-about-right");
    r.set(Do::CloseAbout);
    r.set(Do::Believe("Pukka".into()));
    r.set(Do::Fill);
    r.shot("q66-bmr-15");
    // The server goes away before dealing, and comes back.
    drop(host);
    r.draw(20);
    r.shot("q67-offline");
    r.main();
    r.draw(24);
    r.shot("q68-deal-failed");
    let _host = Session::host(&folder.join("games.db"), port + 50).unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    r.draw(30);
    r.tap(Act::TryAgain);
    r.draw(16);
    r.shot("q69-dealt-15");
    assert_eq!(r.names(), long, "{:?}", r.error());
    r.set(Do::Roles);
    r.shot("q70-roles-15");
    r.set(Do::Phones(true));
    r.shot("q71-phones-15");
    r.set(Do::Phones(false));
    let lunatic = r.base(|s| {
        s.base
            .players
            .iter()
            .find(|p| p.true_character == "Lunatic")
            .unwrap()
            .name
            .clone()
    });
    println!("lunatic {lunatic}");
    r.act(Act::Setup(Do::Roles));
    r.post("/players/rename", json!({"name":"Bo","new_name":"Beau"}));
    r.draw(8);
    assert!(r.has_button(Do::Begin), "still dealt");
    r.shot("q72-renamed-elsewhere");
    r.post("/game/new", json!({"script_name":"trouble_brewing"}));
    r.draw(8);
    r.shot("q73-other-game");
    assert!(!r.has_button(Do::Begin));
}
use deaths_door_tablet::ui::{
    compose::{Compose, Kind},
    rewind::Do as Back,
    sheet::Leaf,
};
impl Rig {
    fn back(&mut self, act: Back) {
        self.tap(Act::Rewind(act));
    }
    fn choose(&mut self, i: usize) {
        self.act(Act::Rewind(Back::Pick(i)));
    }
    fn shown(&self, what: Act) -> bool {
        self.shows(what)
    }
}

pub fn rewind(r: &mut Rig) {
    use deaths_door_tablet::ui::today::View;
    r.play();
    r.game("trouble_brewing", &TOWN);
    r.act(Act::Play);
    r.main();
    r.go("Poisoner");
    r.pick("Maya");
    r.main();
    r.go("Empath");
    r.tap(Act::Answer(Answer::Number(1)));
    r.tap(Act::Show);
    r.hold(Act::Card, 700);
    r.draw(8);
    r.tap(Act::ToSleep);
    r.go("Fortune Teller");
    println!("at {}", r.step());
    r.act(Act::Mark("Fortune Teller's Red Herring".into()));
    r.pick("Diego");
    r.pick("Maya");
    r.pick("Ben");
    r.main();
    r.go("Butler");
    r.pick("Priya");
    r.main();
    r.tap(Act::FixMistake);
    r.shot("r01-night");
    let v = r.version();
    // At night nothing is covered. Back to before the Fortune Teller chose.
    r.choose(2);
    r.shot("r02-picked");
    r.draw(6);
    r.tap(Act::Main);
    r.shot("r03-done");
    println!("{} -> {}", v, r.version());
    assert_eq!(r.step(), "Fortune Teller");
    assert!(!r.has("Priya", "Butler's Master"));
    r.back(Back::PutBack);
    assert_eq!(r.version(), v, "{:?}", r.error());
    assert!(r.has("Priya", "Butler's Master"));
    r.shot("r04-put-back");
    // A real tap on a row, and the same one again.
    let at = point(px(180.), px(250.));
    r.touch(TouchPhase::Started, at);
    r.touch(TouchPhase::Ended, at);
    r.draw(12);
    assert!(r.shown(Act::Rewind(Back::Cancel)), "a tap picks");
    r.touch(TouchPhase::Started, at);
    r.touch(TouchPhase::Ended, at);
    r.draw(12);
    assert!(!r.shown(Act::Rewind(Back::Cancel)), "again lets go");
    r.key("up");
    r.key("up");
    r.shot("r05-keys");
    r.key("escape");
    r.key("escape");
    assert!(r.shown(Act::FixMistake));
    println!("back at {}", r.step());
    // Undo, then undo again, then put both back.
    r.tap(Act::FixMistake);
    r.draw(6);
    r.tap(Act::Main);
    let one = r.version();
    r.draw(6);
    r.back(Back::UndoOne);
    let two = r.version();
    assert!(two < one && one < v, "{two} {one} {v}");
    r.back(Back::PutBack);
    assert_eq!(r.version(), one);
    r.back(Back::PutBack);
    assert_eq!(r.version(), v);
    r.draw(6);
    r.back(Back::Close);
    // Through a day and a night to the second day.
    r.act(Act::Dawn);
    r.main();
    r.main();
    r.main();
    r.vote(
        "Elena",
        "Sam",
        &["Maya", "Elena", "Theo", "Aisha", "Ben", "Chloe", "Diego"],
    );
    r.draw(6);
    r.tap(Act::Main);
    r.draw(6);
    r.tap(Act::View(View::Sundown));
    r.draw(6);
    r.tap(Act::Main);
    assert!(!r.alive("Sam"));
    r.main();
    r.main();
    r.go("Poisoner");
    r.pick("Elena");
    r.main();
    r.go("Imp");
    r.pick("Nora");
    r.main();
    r.pick("Ben");
    r.main();
    r.hold(Act::Card, 700);
    r.draw(8);
    r.tap(Act::ToSleep);
    r.go("Undertaker");
    r.main();
    r.hold(Act::Card, 700);
    r.draw(8);
    r.tap(Act::ToSleep);
    r.go("Fortune Teller");
    r.pick("Jonah");
    r.pick("Chloe");
    r.main();
    r.act(Act::Dawn);
    r.main();
    r.shot("r10-dawn");
    r.tap(Act::FixMistake);
    r.shot("r11-dawn-covered");
    r.back(Back::Close);
    r.main();
    r.main();
    r.shot("r12-town");
    r.main();
    r.vote("Elena", "Theo", &["Elena", "Priya", "Chloe", "Diego"]);
    r.draw(6);
    r.tap(Act::Main);
    r.draw(6);
    r.tap(Act::Main);
    r.vote(
        "Priya",
        "Ben",
        &["Maya", "Priya", "Sam", "Jonah", "Elena", "Chloe"],
    );
    r.draw(6);
    r.tap(Act::Main);
    r.tap(Act::View(View::Town));
    r.pick("Chloe");
    r.tap(Act::Peek);
    r.tap(Act::Reminder("Poisoned".into()));
    r.tap(Act::CloseSheet);
    r.tap(Act::FixMistake);
    r.shot("r13-day");
    r.tap(Act::Peek);
    r.shot("r14-day-shown");
    r.draw(2);
    let last = 12;
    r.choose(last);
    r.shot("r15-day-picked");
    r.cx.executor().advance_clock(Duration::from_secs(11));
    r.draw(3);
    r.shot("r16-covered-picked");
    // Play on in a copy, then compare the two.
    let v = r.version();
    r.draw(6);
    r.back(Back::Copy);
    r.shot("r17-copy");
    let copied = r.version();
    assert!(copied < v);
    assert!(r.base(|s| s.base.day_number) >= 1);
    r.back(Back::Switch);
    assert_eq!(r.version(), v, "{:?}", r.error());
    r.shot("r18-first");
    r.back(Back::Switch);
    assert_eq!(r.version(), copied);
    r.back(Back::Switch);
    r.draw(6);
    r.back(Back::Close);
    r.shot("r19-town-again");
    // The other device goes on while the list is open.
    r.tap(Act::FixMistake);
    r.choose(5);
    r.post(
        "/players/set_has_used_dead_vote",
        json!({"name":"Nora","has_used_dead_vote":true}),
    );
    r.draw(12);
    r.shot("r20-changed-meanwhile");
    assert!(!r.shown(Act::Rewind(Back::Cancel)));
    // To the end, and back out of it.
    r.back(Back::Close);
    r.post("/game/end", json!({"winner":"good"}));
    r.draw(8);
    r.shot("r21-end");
    r.tap(Act::FixMistake);
    r.shot("r22-end-list");
    r.draw(6);
    r.tap(Act::Main);
    assert!(r.base(|s| s.base.winner.is_none()));
    r.shot("r23-goes-on");
    r.draw(6);
    r.tap(Act::Main);
    assert!(r.shown(Act::FixMistake));
    r.shot("r24-day-again");
}

pub fn elsewhere(r: &mut Rig) {
    // Another device ends the night, or removes the player, while a card is made or shown.
    let yes = |to| Compose {
        to,
        kind: Kind::YesNo,
        character: None,
        number: 0,
        yes: true,
    };
    let notes = |r: &mut Rig| {
        r.rt.block_on(async {
            let url = format!("http://127.0.0.1:{}/game/journal", r.port);
            reqwest::get(url)
                .await
                .unwrap()
                .text()
                .await
                .unwrap()
                .matches("shown")
                .count()
        })
    };
    r.play();
    r.game("trouble_brewing", &TOWN);
    r.act(Act::Play);
    r.main();
    r.go("Empath");
    let id = r.id("Elena");
    r.act(Act::Compose(yes(id)));
    r.draw(6);
    r.tap(Act::Main);
    r.post("/game/day/begin", json!({}));
    r.draw(8);
    r.shot("u1-card-stays");
    assert!(r.shows(Act::Card));
    r.hold(Act::Card, 700);
    r.draw(8);
    r.shot("u2-after");
    assert!(r.shows(Act::FixMistake), "the day");
    assert_eq!(notes(r), 0, "nothing noted by day");
    r.post("/game/night/begin", json!({}));
    r.draw(8);
    r.act(Act::Compose(yes(id)));
    r.draw(6);
    assert!(r.shows(Act::Main));
    r.post("/players/remove", json!({"name":"Elena"}));
    r.draw(8);
    r.shot("u4-removed");
    assert!(r.shows(Act::FixMistake), "back to the night");
    let id = r.id("Maya");
    r.act(Act::Compose(yes(id)));
    r.draw(6);
    r.post("/game/day/begin", json!({}));
    r.draw(8);
    r.shot("u5-day");
    assert!(r.shows(Act::FixMistake));
}

pub fn hands(r: &mut Rig) {
    r.act(Act::Start);
    r.draw(8);
    r.tap(Act::NewGame);
    r.act(Act::Setup(Do::Go(Step::Script)));
    r.set(Do::Script(
        deaths_door::script_name::ScriptName::SectsAndViolets,
    ));
    r.set(Do::Go(Step::Players));
    for _ in 0..12 {
        r.act(Act::Setup(Do::Expect(-1)));
    }
    for n in ["Ann", "Bo", "Cy", "Di", "Ed", "Flo"] {
        r.typed(n);
    }
    r.set(Do::Go(Step::Characters));
    for c in ["Fang Gu", "Barber", "Evil Twin"] {
        r.act(Act::Setup(Do::Put(c.into())));
    }
    r.draw(4);
    r.act(Act::Setup(Do::Fill));
    r.draw(4);
    r.shot("v0-bag");
    r.main();
    r.draw(8);
    for n in ["Ann", "Bo", "Cy", "Di", "Ed", "Flo"] {
        r.main();
        r.draw(6);
        let role = r.role(n);
        r.main();
        r.draw(6);
        println!("{n} {role}");
        r.shot(&format!("v-{}", role.replace(' ', "")));
        r.main();
        r.draw(6);
    }
}

pub fn marks(r: &mut Rig) {
    r.play();
    r.game(
        "trouble_brewing",
        &[
            ("Mark", "Librarian"),
            ("Ryan", "Chef"),
            ("Yash", "Baron"),
            ("Bryan", "Imp"),
            ("Josh", "Empath"),
            ("Tom", "Recluse"),
            ("Matthew", "Washerwoman"),
            ("Luke", "Saint"),
        ],
    );
    r.post(
        "/players/add_status_effect",
        json!({"name":"Matthew","status_effect":"Is the Drunk"}),
    );
    r.draw(6);
    r.act(Act::Play);
    r.go("Librarian");
    r.shot("m1-which-outsider");
    r.pick("Mark");
    r.pick("Mark");
    r.pick("Josh");
    for n in ["Mark", "Josh"] {
        assert!(
            !r.has(n, "Librarian's Outsider") && !r.has(n, "Librarian's Wrong"),
            "{n}"
        );
    }
    r.tap(Act::Rule("Librarian".into()));
    r.shot("m2-rule");
    r.key("escape");
    r.draw(4);
    r.tap(Act::Rule("Librarian".into()));
    r.tap(Act::CloseSheet);
    assert!(r.shows(Act::Rule("Librarian".into())));
    r.pick("Luke");
    assert!(r.has("Luke", "Librarian's Outsider"));
    r.shot("m3-which-wrong");
    r.pick("Luke");
    assert!(!r.has("Luke", "Librarian's Wrong"));
    r.pick("Tom");
    assert!(r.has("Tom", "Librarian's Wrong"));
    r.shot("m4-ready");
    // Taking the other one over frees them for it.
    r.tap(Act::Mark("Librarian's Outsider".into()));
    r.shot("m5-change");
    r.pick("Tom");
    assert!(
        r.has("Tom", "Librarian's Outsider")
            && !r.has("Tom", "Librarian's Wrong")
            && !r.has("Luke", "Librarian's Outsider")
    );
    r.tap(Act::Undo);
    assert!(r.has("Tom", "Librarian's Wrong") && r.has("Luke", "Librarian's Outsider"));
    r.go("Washerwoman");
    r.shot("m6-drunk");
    r.tap(Act::Rule("Washerwoman".into()));
    r.shot("m7-drunk-rule");
}

pub fn phones(r: &mut Rig) {
    r.act(Act::Start);
    r.draw(8);
    r.tap(Act::NewGame);
    r.act(Act::Setup(Do::Go(Step::Players)));
    let names = [
        "Maximiliana-Rose",
        "Bo",
        "Christopher James",
        "Ann",
        "Wilhelmina",
        "Al",
        "Bartholomew",
        "Theo",
        "Anneliese",
        "Jo",
        "Guinevere",
        "Sam",
        "Oluwaseun",
        "Priya",
        "Alexandra",
    ];
    for n in names {
        r.typed(n);
    }
    r.set(Do::Go(Step::Characters));
    r.act(Act::Setup(Do::Fill));
    r.draw(4);
    r.main();
    r.draw(8);
    r.set(Do::Phones(true));
    r.shot("w1-phones");
    r.set(Do::Code(true));
    r.shot("w2-code");
    assert!(!r.shows(Act::Setup(Do::Roles)));
    r.key("enter");
    r.draw(6);
    assert!(r.shows(Act::Setup(Do::Code(true))), "enter only closes it");
    r.set(Do::Code(true));
    r.set(Do::Code(false));
    r.set(Do::Code(true));
    r.key("escape");
    r.draw(4);
    r.set(Do::ShowOnPhones(true));
    r.draw(6);
    for n in &names[..4] {
        r.post("/players/saw_role", json!({"name": n}));
    }
    r.draw(10);
    r.shot("w3-four-looked");
    assert!(r.shows(Act::Setup(Do::Seen("Bo".into(), false))));
    // Taken back by hand, and the next look elsewhere doesn't bring it back.
    r.set(Do::Seen("Bo".into(), false));
    r.post("/players/saw_role", json!({"name": "Theo"}));
    r.draw(10);
    assert!(r.shows(Act::Setup(Do::Seen("Bo".into(), true))));
    assert!(r.shows(Act::Setup(Do::Seen("Theo".into(), false))));
    for n in names {
        r.post("/players/saw_role", json!({"name": n}));
    }
    r.set(Do::Seen("Bo".into(), true));
    r.draw(10);
    r.shot("w4-everyone");
}

pub fn long(r: &mut Rig) {
    // Many days, a busy night, long names.
    let names = [
        "Maximiliana-Rose",
        "Bo",
        "Christopher James",
        "Ann",
        "Wilhelmina",
        "Al",
        "Bartholomew",
        "Theo",
        "Anneliese",
        "Jo",
        "Guinevere",
        "Sam",
        "Oluwaseun",
        "Priya",
        "Alexandra",
    ];
    let roles = [
        "Fortune Teller",
        "Imp",
        "Washerwoman",
        "Poisoner",
        "Ravenkeeper",
        "Baron",
        "Investigator",
        "Empath",
        "Undertaker",
        "Scarlet Woman",
        "Butler",
        "Chef",
        "Librarian",
        "Saint",
        "Virgin",
    ];
    let all: Vec<(&str, &str)> = names.iter().copied().zip(roles).collect();
    r.play();
    r.game("trouble_brewing", &all);
    r.act(Act::Play);
    for day in 0..6 {
        for i in 0..(if day == 5 { 14 } else { 3 }) {
            r.post("/game/night/shown", json!({"step":"Empath","players":[names[(i*3+day)%15]],"shown":format!("{} and {}", names[(i+1)%15], names[(i+2)%15])}));
        }
        if day == 5 {
            break;
        }
        r.post("/game/day/begin", json!({}));
        r.post("/game/nominations", json!({"player_name":names[(day+4)%15],"nominator":names[(day+2)%15],"voters":["Ann","Al"]}));
        r.post("/game/day/end?nobody=true", json!({}));
        r.post("/game/night/begin", json!({}));
    }
    r.draw(10);
    r.tap(Act::FixMistake);
    r.shot("r30-long");
    r.back(Back::Earlier);
    r.shot("r31-earlier");
    r.back(Back::Earlier);
    r.back(Back::Earlier);
    r.shot("r32-earliest");
    assert!(!r.shown(Act::Rewind(Back::Earlier)));
    r.choose(4);
    r.shot("r33-far-back");
    r.back(Back::Later);
}
/// One of each kind of screen, each a step or two from a game that is dealt.
pub fn mayor(r: &mut Rig) {
    r.play();
    r.game("trouble_brewing", &TOWN);
    r.act(Act::Play);
    r.main();
    r.post(
        "/players/set_character",
        serde_json::json!({"name":"Sam","character":"Mayor"}),
    );
    r.act(Act::Dawn);
    r.main();
    r.post("/game/night/begin", serde_json::json!({}));
    r.draw(12);
    r.go("Imp");
    r.pick("Sam");
    r.shot("m1-mayor");
    r.tap(Act::Dies("Sam".into(), false));
    r.shot("m2-spared");
    let before = r.step();
    r.key("enter");
    assert_eq!(r.step(), before, "stuck until someone is chosen");
    r.pick("Marcus");
    r.shot("m3-instead");
    r.act(Act::Undo);
    r.shot("m4-undone");
    r.pick("Nora");
    r.pick("Marcus");
    r.main();
    assert!(r.alive("Sam") && r.alive("Nora") && !r.alive("Marcus"));
    r.shot("m5-after");
    r.act(Act::Undo);
    assert!(r.alive("Marcus"));
}

pub fn look(r: &mut Rig) {
    r.play();
    r.shot("look-setup");
    r.game("trouble_brewing", &TOWN);
    r.act(Act::Play);
    r.main();
    r.go("Fortune Teller");
    r.shot("look-night");
    let s = Act::Sheet(r.id("Elena"));
    r.act(s);
    r.act(Act::Reminder("Poisoned".into()));
    r.shot("look-sheet");
    for m in [
        "Safe",
        "No Ability",
        "Butler's Master",
        "Fortune Teller's Red Herring",
        "Washerwoman's Townsfolk",
        "Washerwoman's Wrong",
        "Librarian's Outsider",
        "Librarian's Wrong",
        "Investigator's Minion",
        "Investigator's Wrong",
        "Ravenkeeper's Target",
        "Is the Demon",
        "Died Today",
    ] {
        r.act(Act::Reminder(m.into()));
    }
    r.tap(Act::Leaf(Leaf::Reminders));
    r.shot("look-colors");
    r.act(Act::CloseSheet);
    r.act(Act::CloseSheet);
    r.act(Act::Dawn);
    r.main();
    r.shot("look-day");
}

pub fn colors(r: &mut Rig) {
    r.play();
    r.game("trouble_brewing", &TOWN);
    r.act(Act::Play);
    r.main();
    r.go("Fortune Teller");
    let put = |r: &mut Rig, who: &str, marks: &[&str]| {
        let s = r.seat(who);
        r.hold(s, 500);
        for m in marks {
            r.act(Act::Reminder(m.to_string()));
        }
        if who == "Elena" {
            r.shot("c1-sheet");
        }
        r.key("escape");
    };
    put(r, "Elena", &["Poisoned", "Butler's Master"]);
    put(
        r,
        "Diego",
        &[
            "Washerwoman's Townsfolk",
            "Fortune Teller's Red Herring",
            "Safe",
        ],
    );
    put(r, "Chloe", &["No Ability", "Poisoned"]);
    put(r, "Sam", &["Librarian's Wrong", "Investigator's Wrong"]);
    put(
        r,
        "Maya",
        &["Ravenkeeper's Target", "Safe", "Poisoned", "Died Today"],
    );
    r.shot("c2-many");
}

pub fn sheets(r: &mut Rig) {
    r.play();
    r.game("trouble_brewing", &TOWN);
    r.act(Act::Play);
    r.main();
    r.go("Poisoner");
    r.pick("Elena");
    r.main();
    r.go("Fortune Teller");
    r.act(Act::Mark("Fortune Teller's Red Herring".into()));
    r.pick("Diego");
    r.pick("Maya");
    r.pick("Ben");
    r.shot("t00-ft");
    r.main();
    let s = r.seat("Elena");
    r.hold(s, 500);
    r.shot("t01-sheet");
    r.tap(Act::Leaf(Leaf::Reminders));
    r.shot("t02-all-reminders");
    r.key("escape");
    r.tap(Act::Leaf(Leaf::Change));
    r.shot("t03-change");
    r.tap(Act::Become("Monk".into()));
    assert_eq!(r.role("Elena"), "Monk");
    r.shot("t04-monk");
    // The Drunk needs something to believe in.
    r.tap(Act::Leaf(Leaf::Change));
    r.tap(Act::Become("Drunk".into()));
    r.shot("t05-believes");
    r.tap(Act::Become("Chef".into()));
    assert_eq!(r.role("Elena"), "Drunk");
    assert!(r.has("Elena", "Is the Drunk"));
    r.shot("t06-drunk");
    r.key("ctrl-z");
    println!("after undo: {}", r.role("Elena"));
    assert_eq!(r.role("Elena"), "Monk");
    r.key("ctrl-z");
    assert_eq!(r.role("Elena"), "Fortune Teller");
    // A card of one's own.
    let id = r.id("Elena");
    let step = r.step();
    r.tap(Act::Compose(Compose {
        to: id,
        kind: Kind::ThisPlayer,
        character: None,
        number: 0,
        yes: false,
    }));
    r.shot("t07-compose-empty");
    let blank = Compose {
        to: id,
        kind: Kind::ThisPlayer,
        character: None,
        number: 0,
        yes: false,
    };
    r.tap(Act::Compose(Compose {
        character: Some("Scarlet Woman".into()),
        ..blank.clone()
    }));
    r.shot("t08-compose");
    for kind in Kind::ALL {
        r.act(Act::Compose(Compose {
            kind,
            character: Some("Imp".into()),
            ..blank.clone()
        }));
        r.shot(&format!("t09-{kind:?}"));
    }
    r.act(Act::Compose(Compose {
        character: Some("Scarlet Woman".into()),
        ..blank.clone()
    }));
    r.draw(6);
    r.tap(Act::Main);
    r.shot("t10-own-card");
    r.hold(Act::Card, 700);
    r.draw(8);
    r.shot("t11-asleep");
    r.tap(Act::ToSleep);
    assert_eq!(r.step(), step, "the night stays where it was");
    let s = r.seat("Elena");
    r.hold(s, 500);
    r.shot("t12-told");
    r.tap(Act::CloseSheet);
    // By day.
    r.act(Act::Dawn);
    r.main();
    r.main();
    r.pick("Elena");
    assert!(!r.shows(Act::Leaf(Leaf::Change)));
    r.tap(Act::Peek);
    r.shot("t13-day-sheet");
    r.tap(Act::Leaf(Leaf::Change));
    r.shot("t14-day-change");
    r.cx.executor().advance_clock(Duration::from_secs(11));
    r.draw(3);
    r.shot("t15-hidden");
    assert!(!r.shows(Act::Become("Monk".into())));
    r.tap(Act::CloseSheet);
    r.tap(Act::Characters);
    r.shot("t20-characters");
    r.tap(Act::About("Scarlet Woman".into()));
    r.shot("t21-about");
    r.tap(Act::Characters);
    r.tap(Act::About("Fortune Teller".into()));
    r.shot("t22-about-ft");
    r.key("escape");
    r.key("escape");
    assert!(r.shows(Act::Characters));
    for (script, who, tag) in [
        (
            "sects_and_violets",
            [
                ("Dee", "Dreamer"),
                ("Sea", "Seamstress"),
                ("Wit", "Witch"),
                ("Fan", "Fang Gu"),
                ("Clo", "Clockmaker"),
            ],
            "s",
        ),
        (
            "bad_moon_rising",
            [
                ("Ola", "Pukka"),
                ("Sal", "Sailor"),
                ("Gus", "Gossip"),
                ("Exo", "Exorcist"),
                ("Inn", "Innkeeper"),
            ],
            "b",
        ),
    ] {
        r.game(script, &who);
        r.act(Act::Play);
        r.main();
        let s = Act::Sheet(r.id(who[0].0));
        r.act(s);
        r.shot(&format!("t3{tag}-sheet"));
        r.tap(Act::Leaf(Leaf::Reminders));
        r.shot(&format!("t3{tag}-reminders"));
        r.tap(Act::Leaf(Leaf::Reminders));
        r.tap(Act::Leaf(Leaf::Change));
        r.shot(&format!("t3{tag}-change"));
        r.tap(Act::Leaf(Leaf::Change));
        let id = r.id(who[0].0);
        r.act(Act::Compose(Compose {
            to: id,
            ..blank.clone()
        }));
        r.shot(&format!("t3{tag}-compose"));
        r.key("escape");
        r.tap(Act::CloseSheet);
        if tag == "b" {
            r.post(
                "/players/add_traveler",
                json!({"name":"Judy","traveler":"Judge","alignment":"good"}),
            );
            r.post(
                "/players/add_traveler",
                json!({"name":"Trav","traveler":"Matron","alignment":"evil"}),
            );
        }
        r.act(Act::Dawn);
        r.main();
        r.draw(6);
        r.main();
        r.tap(Act::Characters);
        r.shot(&format!("t3{tag}-characters"));
        let long = if tag == "b" { "Zombuul" } else { "Vigormortis" };
        r.tap(Act::About(long.into()));
        r.shot(&format!("t3{tag}-about"));
    }
}

/// Moving about in a night, closing the app in the middle of it, and undoing.
pub fn flow(r: &mut Rig, port: u16) {
    let town = [
        ("Ivy", "Imp"),
        ("Pam", "Poisoner"),
        ("Rav", "Ravenkeeper"),
        ("Erin", "Empath"),
        ("Fae", "Fortune Teller"),
        ("Cho", "Chef"),
        ("Mo", "Monk"),
        ("Sam", "Soldier"),
    ];
    r.play();
    r.game("trouble_brewing", &town);
    r.act(Act::Play);
    let dealt = r.version();
    r.post("/game/day/begin", json!({}));
    r.post("/game/night/begin", json!({}));
    r.draw(12);

    // Going on by the row at the top still kills.
    r.go("Imp");
    r.pick("Rav");
    r.go("Empath");
    assert!(!r.alive("Rav"), "the attack happened on the way");
    assert_eq!(r.step(), "Empath");
    r.go("Imp");
    assert_eq!(r.step(), "Imp", "going back does nothing else");
    r.go("Ravenkeeper");
    r.act(Act::Dawn);
    r.shot("f1-dawn-unfinished");

    // Closed and opened again, the night knows what was done.
    let port = port + 100;
    *r = Rig::again("flow", port).unwrap();
    r.play();
    r.act(Act::Play);
    r.go("Imp");
    r.shot("f2-imp-after-restart");
    r.pick("Sam");
    r.act(Act::Dawn);
    assert!(r.alive("Sam"), "one kill is enough");

    // Undo takes back what happened, and stops at the deal.
    for _ in 0..30 {
        r.act(Act::Undo);
    }
    assert!(r.version() >= dealt, "the deal stands");
    assert!(r.alive("Rav"));
    r.shot("f3-undone");
}

/// An Imp who passes it on, and a Minion who has to hear of it.
pub fn starpass(r: &mut Rig) {
    let town = [
        ("Ivy", "Imp"),
        ("Pam", "Poisoner"),
        ("Bo", "Baron"),
        ("Erin", "Empath"),
        ("Cho", "Chef"),
        ("Mo", "Monk"),
    ];
    r.play();
    r.game("trouble_brewing", &town);
    r.act(Act::Play);
    r.post("/game/day/begin", json!({}));
    r.post("/game/night/begin", json!({}));
    r.draw(12);
    r.go("Imp");
    r.pick("Ivy");
    r.go("Empath");
    assert!(r.alive("Ivy"), "nobody was chosen to take over");
    r.act(Act::Dawn);
    r.shot("p1-dawn-without-heir");
    r.go("Imp");
    r.act(Act::Heir("Pam".into()));
    r.act(Act::Dawn);
    assert_eq!(r.role("Pam"), "Imp");
    r.shot("p2-new-imp");
    r.act(Act::Back);
    r.shot("p3-old-imp");
    r.act(Act::Dawn);
    r.shot("p4-new-imp-again");
    r.go("Empath");
    r.act(Act::Dawn);
    r.shot("p5-dawn-untold");
    r.act(Act::Tell("Imp".into(), 0));
    r.main();
    r.act(Act::CloseCard);
    r.act(Act::ToSleep);
    r.act(Act::Dawn);
    r.shot("p6-dawn-told");
}

/// A curse, a Fool, a Minion's death with a Minstrel, and a storyteller who
/// ends the game.
pub fn witch(r: &mut Rig) {
    use deaths_door::alignment::Alignment;
    use deaths_door_tablet::ui::today::View;
    r.play();
    let town = [
        ("Wes", "Witch"),
        ("Vic", "Vortox"),
        ("Oz", "Oracle"),
        ("Sid", "Sage"),
        ("Kim", "Klutz"),
        ("Mu", "Mutant"),
        ("Jo", "Juggler"),
    ];
    r.game("sects_and_violets", &town);
    r.act(Act::Play);
    r.post(
        "/players/add_status_effect",
        json!({ "name": "Oz", "status_effect": "Cursed", "source": "Wes" }),
    );
    r.post("/game/day/begin", json!({}));
    r.draw(8);
    r.main();
    r.tap(Act::Peek);
    r.shot("u01-town-notes");
    r.tap(Act::Peek);
    r.main();
    r.pick("Oz");
    r.pick("Sid");
    r.draw(9);
    r.shot("u02-cursed");
    let before = r.version();
    r.tap(Act::Main);
    assert!(!r.alive("Oz"), "the curse kills");
    r.shot("u03-vote-goes-on");
    r.tap(Act::Undo);
    assert!(
        r.alive("Oz") && r.version() == before,
        "undo brings them back"
    );
    r.draw(9);
    r.tap(Act::Main);
    for name in ["Wes", "Vic", "Kim"] {
        r.pick(name);
    }
    r.draw(9);
    r.tap(Act::Main);
    assert!(r.error().is_none(), "{:?}", r.error());
    assert_eq!(r.block().map(|(name, _)| name), Some("Sid".into()));
    r.act(Act::View(View::Sundown));
    r.tap(Act::SomeoneElse);
    r.shot("u04-someone");
    r.pick("Mu");
    r.tap(Act::Peek);
    r.draw(9);
    r.shot("u05-the-mutant");
    r.tap(Act::Main);
    assert!(!r.alive("Mu") && r.alive("Sid"));
    r.shot("u06-executed");
    r.tap(Act::View(View::Ending));
    r.shot("u07-who-won");
    r.key("escape");
    r.tap(Act::View(View::Ending));
    r.tap(Act::Wins(Alignment::Evil));
    r.draw(9);
    r.shot("u08-evil");
    r.tap(Act::Main);
    assert_eq!(r.base(|s| s.base.winner), Some(Alignment::Evil));
}

/// What saves people from execution, and what follows it.
pub fn moon(r: &mut Rig) {
    use deaths_door_tablet::ui::today::{Choice, View};
    r.play();
    let town = [
        ("Ann", "Devil's Advocate"),
        ("Zed", "Zombuul"),
        ("Fay", "Fool"),
        ("Min", "Minstrel"),
        ("Gil", "Gambler"),
        ("Pat", "Pacifist"),
        ("Max", "Mastermind"),
    ];
    r.game("bad_moon_rising", &town);
    r.act(Act::Play);
    r.post("/game/day/begin", json!({}));
    r.draw(8);
    r.main();
    let execute = |r: &mut Rig, name: &str| {
        r.act(Act::View(View::Sundown));
        r.tap(Act::SomeoneElse);
        r.pick(name);
        r.tap(Act::Peek);
        r.draw(9);
    };
    execute(r, "Fay");
    r.shot("v01-the-fool");
    r.tap(Act::Main);
    assert!(r.alive("Fay") && r.has("Fay", "No Ability"));
    r.shot("v02-spared");
    r.main();
    r.post("/game/day/begin", json!({}));
    r.draw(8);
    r.main();
    execute(r, "Ann");
    r.shot("v03-a-minion");
    r.tap(Act::Main);
    assert!(!r.alive("Ann") && r.has("Min", "Everyone Is Drunk"));
    r.main();
    r.post("/game/day/begin", json!({}));
    r.draw(8);
    r.main();
    execute(r, "Zed");
    r.tap(Act::Choose(Choice::Nobody));
    r.draw(9);
    r.shot("v04-nobody");
}

/// A night on Bad Moon Rising, where most steps lead to something more.
pub fn moonlit(r: &mut Rig) {
    r.play();
    let town = [
        ("Po", "Po"),
        ("Ann", "Assassin"),
        ("Gil", "Gambler"),
        ("Cor", "Courtier"),
        ("Pat", "Professor"),
        ("Goo", "Goon"),
        ("Tin", "Tinker"),
        ("Exa", "Exorcist"),
        ("Gos", "Gossip"),
    ];
    r.game("bad_moon_rising", &town);
    r.act(Act::Play);
    r.post("/game/day/begin", json!({}));
    r.post("/game/night/begin", json!({}));
    r.draw(12);

    r.go("Courtier");
    r.tap(Act::Edit(Edit::Name));
    r.shot("w01-courtier-choosing");
    r.tap(Act::Pick("Gossip".into()));
    r.draw(9);
    r.shot("w02-courtier");
    r.tap(Act::Main);
    assert!(r.has("Cor", "No Ability") && r.has("Gos", "Drunk 1"));
    r.tap(Act::Undo);
    assert!(!r.has("Cor", "No Ability") && !r.has("Gos", "Drunk 1"));

    r.go("Gambler");
    r.pick("Goo");
    r.shot("w03-gambler-asks");
    r.tap(Act::Edit(Edit::Name));
    r.tap(Act::Pick("Fool".into()));
    r.draw(9);
    r.shot("w04-gambler-wrong");
    r.tap(Act::Undo);
    r.tap(Act::Undo);

    r.go("Exorcist");
    r.pick("Po");
    r.draw(9);
    r.shot("w05-exorcist");
    r.tap(Act::Main);
    r.shot("w06-the-demon-is-told");
    r.act(Act::Dawn);
    r.shot("w07-dawn-untold");
    r.act(Act::Tell("Exorcist".into(), 0));
    r.draw(9);
    r.tap(Act::Main);
    r.shot("w08-card");
    r.act(Act::CloseCard);
    r.draw(9);
    r.act(Act::ToSleep);
    r.draw(9);
    assert_ne!(r.step(), "Po", "the Demon doesn't wake");
    // Back before the choice.
    while r.has("Po", "Chosen") {
        r.act(Act::Undo);
    }

    r.go("Po");
    r.shot("w09-po");
    r.act(Act::Dawn);
    assert!(r.has("Po", "3 Attacks"));
    r.shot("w10-dawn");
    r.act(Act::Undo);
    r.go("Po");
    r.pick("Goo");
    r.draw(9);
    r.shot("w11-goon");
    r.act(Act::Dawn);
    assert!(r.alive("Goo") && r.has("Po", "Drunk"));
    r.act(Act::Undo);
    r.go("Tinker");
    r.shot("w12-tinker");
}

/// Characters who turn into others.
pub fn violets(r: &mut Rig) {
    r.play();
    let town = [
        ("Fan", "Fang Gu"),
        ("Pit", "Pit-Hag"),
        ("Clo", "Clockmaker"),
        ("Cer", "Cerenovus"),
        ("Phil", "Philosopher"),
        ("Mut", "Mutant"),
        ("Ora", "Oracle"),
        ("Jug", "Juggler"),
    ];
    r.game("sects_and_violets", &town);
    r.act(Act::Play);
    r.post("/game/day/begin", json!({}));
    r.post("/game/night/begin", json!({}));
    r.draw(12);
    r.go("Philosopher");
    r.shot("y01-philosopher");
    r.tap(Act::Edit(Edit::Name));
    r.tap(Act::Pick("Oracle".into()));
    r.draw(9);
    r.shot("y02-philosopher-oracle");
    r.tap(Act::Main);
    assert_eq!(r.role("Phil"), "Oracle");
    assert!(r.has("Ora", "Drunk"));
    assert_eq!(r.step(), "Cerenovus", "the night goes on");
    r.tap(Act::Undo);
    assert_eq!(r.role("Phil"), "Philosopher");

    r.go("Cerenovus");
    r.pick("Ora");
    r.tap(Act::Edit(Edit::Name));
    r.tap(Act::Pick("Mutant".into()));
    r.draw(9);
    r.shot("y05-cerenovus");
    r.tap(Act::Main);
    r.draw(9);
    r.tap(Act::Main);
    r.shot("y06-mad-card");
    r.act(Act::CloseCard);
    r.draw(9);
    r.act(Act::ToSleep);
    r.draw(9);

    r.go("Pit-Hag");
    r.pick("Clo");
    r.tap(Act::Edit(Edit::Name));
    r.tap(Act::Pick("Sage".into()));
    r.draw(9);
    r.shot("y03-pit-hag");
    r.tap(Act::Main);
    assert_eq!(r.role("Clo"), "Sage");
    r.draw(9);
    r.shot("y04-told-first");
    r.go("Fang Gu");
    r.pick("Mut");
    r.draw(9);
    r.shot("y07-fang-gu");
    r.tap(Act::Main);
    assert!(!r.alive("Fan") && r.role("Mut") == "Fang Gu");
    r.draw(9);
    r.tap(Act::Main);
    r.shot("y08-now-the-fang-gu");
    r.act(Act::CloseCard);
    r.draw(9);
    r.act(Act::ToSleep);
    r.draw(9);
    r.go("Juggler");
    r.shot("y09-juggler");
}

/// Taking things back, and changing who sits where, once the game is going.
pub fn mend(r: &mut Rig) {
    use deaths_door_tablet::ui::sheet::Leaf;
    r.play();
    let names = [
        "Theo", "Maya", "Nora", "Diego", "Chloe", "Ben", "Aisha", "Sam",
    ];
    if r.shows(Act::NewGame) {
        r.tap(Act::NewGame);
    }
    r.set(Do::Go(Step::Players));
    for name in &names[..7] {
        r.typed(name);
    }
    // Still in the field when going on.
    r.letters(names[7]);
    r.tap(Act::Setup(Do::CloseUp));
    r.main();
    r.draw(6);
    r.set(Do::Fill);
    r.main();
    r.draw(6);
    assert_eq!(r.names(), names);
    r.shot("x01-names-to-tap");
    r.set(Do::HandTo("Diego".into()));
    r.shot("x02-diego-first");
    for _ in 0..2 {
        r.draw(9);
        r.main();
    }
    r.shot("x03-then-chloe");
    r.set(Do::StopHanding);
    // Another bluff doesn't deal again.
    r.set(Do::Go(Step::Characters));
    let bluffs = |r: &Rig| {
        r.base(|s| {
            let bluffs = s.base.demon_bluffs.iter();
            bluffs.map(|b| b.name.clone()).collect::<Vec<_>>()
        })
    };
    let roles: Vec<String> = r.names().iter().map(|n| r.role(n)).collect();
    let old = bluffs(r);
    r.set(Do::Bluff(old[0].clone()));
    r.shot("x04-a-bluff-short");
    r.set(Do::Fill);
    r.draw(6);
    r.main();
    assert!(r.has_button(Do::Begin));
    assert_eq!(bluffs(r)[..2], old[1..]);
    let now: Vec<String> = r.names().iter().map(|n| r.role(n)).collect();
    assert_eq!(now, roles, "nobody was dealt again");
    r.set(Do::Begin);
    r.draw(9);
    r.shot("x05-dusk");
    r.tap(Act::Back);
    r.shot("x06-seats-again");
    assert!(r.has_button(Do::Begin));
    r.set(Do::Begin);
    r.draw(9);

    // A new name and seat, and out of the game.
    let maya = r.id("Maya");
    r.act(Act::Sheet(maya));
    r.shot("x07-sheet");
    r.tap(Act::Leaf(Leaf::Seat));
    r.shot("x08-name-or-seat");
    r.typed("n");
    r.draw(6);
    assert_eq!(r.names()[1], "Mayan");
    r.tap(Act::Along(1));
    r.draw(6);
    assert_eq!(r.names()[2], "Mayan");
    for _ in 0..5 {
        r.key("backspace");
    }
    r.typed("ben");
    r.shot("x09-taken");
    r.key("escape");
    r.tap(Act::Leaf(Leaf::Seat));
    r.tap(Act::RemovePlayer);
    r.draw(6);
    assert_eq!(r.names().len(), 7);
    r.shot("x10-removed");
    r.tap(Act::Undo);
    r.draw(6);
    assert_eq!(r.names().len(), 8);
    r.shot("x11-put-it-back");
    r.tap(Act::Redo);
    r.draw(6);
    assert_eq!(r.names().len(), 7);
    r.tap(Act::Undo);
    r.draw(6);

    // Dead by mistake: what ended with them comes back.
    r.game(
        "sects_and_violets",
        &[
            ("Vig", "Vortox"),
            ("Wit", "Witch"),
            ("Clo", "Clockmaker"),
            ("Mut", "Mutant"),
            ("Ora", "Oracle"),
            ("Sag", "Sage"),
        ],
    );
    r.act(Act::Play);
    r.post(
        "/players/add_status_effect",
        json!({ "name": "Clo", "status_effect": "Cursed", "source": "Wit" }),
    );
    r.draw(6);
    let witch = r.id("Wit");
    r.act(Act::Sheet(witch));
    r.tap(Act::Alive(false));
    r.draw(6);
    assert!(!r.alive("Wit") && !r.has("Clo", "Cursed"));
    r.tap(Act::Alive(true));
    r.draw(6);
    assert!(r.alive("Wit") && r.has("Clo", "Cursed"));
    r.tap(Act::CloseSheet);

    // Where nobody is chosen, a name opens its sheet.
    r.go("Clockmaker");
    r.pick("Ora");
    assert!(r.shows(Act::CloseSheet));
    r.tap(Act::CloseSheet);

    // A death nobody knows of yet looks and stays the same by day.
    r.post(
        "/players/set_alive",
        json!({ "name": "Sag", "is_alive": false }),
    );
    r.post("/game/day/begin", json!({}));
    r.draw(9);
    let sage = r.id("Sag");
    r.act(Act::Sheet(sage));
    r.tap(Act::Alive(true));
    r.draw(6);
    assert!(!r.alive("Sag"));
    r.tap(Act::Alive(false));
    r.draw(6);
    assert!(r.base(|s| s.base.deaths_to_announce.is_empty()));
    r.shot("x12-announced");
    r.tap(Act::CloseSheet);

    // Where it runs is only changed once it runs elsewhere.
    r.tap(Act::Tv);
    r.tap(Act::Leave);
    r.shot("x13-leaving");
    r.post(
        "/players/set_alive",
        json!({ "name": "Ora", "is_alive": false }),
    );
    r.draw(6);
    r.tap(Act::Elsewhere);
    r.shot("x14-elsewhere");
    r.tap(Act::Stay);
    r.act(Act::Play);
    assert!(!r.alive("Ora"), "it kept up meanwhile");
}

/// Everything that moves, on film.
pub fn motion(r: &mut Rig) {
    use deaths_door_tablet::ui::today::View;
    const TIMES: [u64; 6] = [0, 32, 80, 150, 260, 420];
    r.play();
    r.game(
        "trouble_brewing",
        &[
            ("Theo", "Washerwoman"),
            ("Ivy", "Imp"),
            ("Sam", "Soldier"),
            ("Pam", "Poisoner"),
            ("Cho", "Chef"),
            ("Mo", "Monk"),
            ("Bart", "Butler"),
            ("Una", "Undertaker"),
            ("Rae", "Ravenkeeper"),
        ],
    );
    r.film("m-night", Act::Play, &TIMES);
    r.go("Poisoner");
    r.film("m-ring", r.seat("Cho"), &TIMES);
    r.film("m-step", Act::Main, &TIMES);
    r.film("m-sheet", Act::Sheet(r.id("Sam")), &TIMES);
    r.film("m-dead", Act::Alive(false), &TIMES);
    r.film("m-close", Act::CloseSheet, &TIMES);
    r.film("m-day", Act::Dawn, &TIMES);
    r.film("m-dawn", Act::Main, &TIMES);
    r.film("m-announce", Act::Main, &TIMES);
    r.film("m-town", Act::Main, &TIMES);
    r.film("m-peek", Act::Peek, &TIMES);
    r.film("m-hide", Act::Peek, &TIMES);
    r.film("m-nominate", Act::Main, &TIMES);
    r.pick("Pam");
    r.pick("Ivy");
    r.main();
    r.film("m-hand", r.seat("Cho"), &TIMES);
    for name in ["Una", "Rae", "Mo"] {
        r.pick(name);
    }
    r.film("m-counted", Act::Main, &TIMES);
    r.act(Act::View(View::Sundown));
    r.film("m-execute", Act::Main, &[0, 120, 300, 480, 600, 900]);
    r.film("m-won", Act::Main, &[0, 120, 300, 480, 720, 1100]);
    r.film("m-reveal", Act::Main, &TIMES);
    r.film("m-next", Act::Main, &TIMES);
    r.film("m-all", Act::RevealAll, &TIMES);
}

/// Setting up a game, on film.
pub fn motion_setup(r: &mut Rig) {
    use deaths_door::script_name::ScriptName;
    const TIMES: [u64; 6] = [0, 32, 80, 150, 260, 420];
    r.play();
    r.act(Act::NewGame);
    r.film("m-expect", Act::Setup(Do::Expect(1)), &TIMES);
    r.film(
        "m-script",
        Act::Setup(Do::Script(ScriptName::BadMoonRising)),
        &TIMES,
    );
    r.act(Act::Setup(Do::Script(ScriptName::TroubleBrewing)));
    r.main();
    for name in ["Ann", "Bo", "Cy", "Di", "Eve", "Flo", "Gus"] {
        r.typed(name);
    }
    r.film("m-close-up", Act::Setup(Do::CloseUp), &TIMES);
    r.main();
    r.film("m-put", Act::Setup(Do::Put("Chef".into())), &TIMES);
    r.film("m-fill", Act::Setup(Do::Fill), &TIMES);
    r.film("m-about", Act::Setup(Do::About("Soldier".into())), &TIMES);
}
