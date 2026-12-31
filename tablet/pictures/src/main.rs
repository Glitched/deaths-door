//! Plays the tablet app from start to finish, without a window, and saves
//! pictures of it in `target/out`. `./play` builds this and runs it.

mod rig;
mod scenarios;

use std::time::Duration;

use rig::Rig;
use scenarios::*;

type Scenario = fn(&mut Rig, u16);

/// By name. Each has a port of its own, so they can be played side by side.
const SCENARIOS: &[(&str, Scenario)] = &[
    ("first", |r, _| first(r)),
    ("second", |r, _| second(r)),
    ("third", |r, _| third(r)),
    ("sizes", |r, _| sizes(r)),
    ("trouble", |r, port| trouble(r, port)),
    ("rules", |r, _| rules(r)),
    ("day", |r, _| day(r)),
    ("dusk", |r, _| dusk(r)),
    ("plan", |r, port| plan(r, port)),
    ("tables", |r, port| tables(r, port)),
    ("rewind", |r, _| rewind(r)),
    ("long", |r, _| long(r)),
    ("sheets", |r, _| sheets(r)),
    ("elsewhere", |r, _| elsewhere(r)),
    ("hands", |r, _| hands(r)),
    ("phones", |r, _| phones(r)),
    ("marks", |r, _| marks(r)),
    ("colors", |r, _| colors(r)),
    ("look", |r, _| look(r)),
    ("mayor", |r, _| mayor(r)),
    ("flow", |r, port| flow(r, port)),
    ("starpass", |r, _| starpass(r)),
    ("witch", |r, _| witch(r)),
    ("moon", |r, _| moon(r)),
    ("moonlit", |r, _| moonlit(r)),
    ("violets", |r, _| violets(r)),
    ("mend", |r, _| mend(r)),
    ("motion", |r, _| motion(r)),
    ("motion_setup", |r, _| motion_setup(r)),
    ("snv", |r, _| {
        edition(r, "sects_and_violets", SECTS_AND_VIOLETS, "s")
    }),
    ("bmr", |r, _| {
        edition(r, "bad_moon_rising", BAD_MOON_RISING, "b")
    }),
];

fn main() -> anyhow::Result<()> {
    let Some(name) = std::env::args().nth(1) else {
        for (name, _) in SCENARIOS {
            println!("{name}");
        }
        return Ok(());
    };
    let Some(at) = SCENARIOS.iter().position(|(n, _)| *n == name) else {
        anyhow::bail!("there is no scenario called {name}");
    };
    // One that hangs is a failure, too.
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(200));
        eprintln!("gave up waiting");
        std::process::exit(1);
    });
    let port = 8807 + at as u16;
    let mut rig = Rig::new(&name, port)?;
    SCENARIOS[at].1(&mut rig, port);
    println!("{name} finished");
    Ok(())
}
