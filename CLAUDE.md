# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Development Commands

### Backend (Rust / axum)
```bash
cd backend

# Run development server (serves on 0.0.0.0:8000; resumes the most recent game)
make run
# resume the most recent saved game (alias for run)
make resume
# or with a fresh sample game:
make sample
# or directly:
cargo run
SAMPLE_GAME=true cargo run

make help          # list all targets with descriptions (the default target)

# Testing
make test
# or directly:
cargo test

# Linting and formatting
cargo fmt
cargo fmt --check
cargo clippy --all-targets
```

`cargo test --no-default-features` builds without the `sound` and `lights` features, as the tablet app does.

Useful env vars: `PORT` (default 8000), `DATABASE_PATH` (default `games.db`), `SAMPLE_GAME=true`, `LIGHTING_POSITIONS_PATH` (default `assets/lighting_positions.json`), `DEATHS_DOOR_RESOURCES` (the folder with `static/` and `assets/`; found by itself otherwise, see `config::resource_dir`), `DEATHS_DOOR_MUTE=1` (skip all audio playback; lights/overlay unaffected), `RUST_LOG` (e.g. `info`, `debug`).

### Frontend (Vite + React)
```bash
cd frontend
npm install
npm run dev      # dev server at :5173 (proxies /api/* to backend:8000)
npm run build
npm run lint
```

### Tablet app (Rust / GPUI)
```bash
cd tablet
cargo run        # run it on the Mac (PORT=8010 if 8000 is taken)
cargo test
pictures/look   # after an edit: one of each kind of screen, in pictures/target/look.png
pictures/film m-ring m-sheet  # six frames of each movement the "motion" scenarios filmed, in pictures/target/film.png
pictures/play   # play every scenario without a window; pictures in pictures/target/out
./build          # cross-build for the tablet, with the TV page, into target/tablet
./install        # copy that to the tablet over USB (PAD_HOST=ADDRESS for Wi-Fi); "install off" removes it
```
Needs the `pad3-os` repository cloned next to this one: GPUI, the cross-compiler, and SSH to the tablet come from there. CI doesn't build it.

### Root level
```bash
make help        # list available targets (the default target)
make run         # run backend (resumes the most recent game)
make resume      # resume the most recent saved game (alias for run)
make test        # run backend tests
make sample      # run backend with a fresh sample game
make build       # build frontend into backend/static/app/
```

## Architecture Overview

This is a **Blood on the Clocktower game management system** with a real-time overlay projected on the wall during in-person games. The backend is an axum application using **event sourcing** for game state; the web frontend is a React overlay. An iOS app is the primary storyteller interface; it lives in a separate repo, [yashsahota/DeathsDoor](https://github.com/yashsahota/DeathsDoor), normally cloned next to this one as `../DeathsDoor`. It decodes `/game/state` strictly, so keep API changes additive, and record them in its `apichanges.md`.

### Core Components

**Event Sourcing**: All game state mutations are persisted as events to SQLite. A pure `apply(state, event) -> GameState` function rebuilds state from events. This enables game reload, rewind (undo), and forking (branching alternate timelines).

**Game State** (`game_state.rs`): Immutable `GameState`/`PlayerState` structs (owned, cloned on update). Players are identified by a `PlayerId` assigned in join order (never reused) and stored in seating order; state refers to players by ID, while events and the API use names, resolved against the state an event applies to. Derived methods include `living_player_count()`, `execution_threshold()`, and `get_dead_players_with_vote()`. Also tracks an optional chopping block (`block`: player up for execution + optional vote count) that auto-clears in `apply()` when that player dies or is removed, or when night begins. Updated via `GameManager::execute(|state| ...)`, which validates a command and records the event it returns under one lock (put checks inside the closure, not before it), then notifies SSE subscribers; `dispatch()` does the same for an event that needs no checks.

**Day/night cycle** (`apply.rs` + `routes/game.rs`): `GameState.phase` (day/night) drives the app's day/night modes; games open on the first night. `POST /game/day/begin` starts a day (increments `day_number`); night deaths queue in `deaths_to_announce` and are announced one at a time via `POST /game/day/announce_death` (fires the death scene). `POST /game/nominations` records a confirmed vote `{player_name, voters, votes?}`: voters must be in `eligible_voters` (living, or dead holding a dead vote — dead votes are spent automatically), each player (alive or dead) can be nominated once per day (`nominations_today`), and the chopping block resolves in `apply()` — meeting `execution_threshold` and beating the standing count (current block votes, or `tied_votes` where earlier nominations tied) takes the block; exactly matching the standing count empties the block and the tie stands for the rest of the day (`votes_to_take_block` surfaces the live number to beat); fewer votes change nothing. `POST /game/day/end` executes whoever is on the block (`PlayerExecuted` event, public — not queued for announcement) and sets `executed_today`, which closes nominations until the next day; `POST /game/night/begin` enters night (clears nominations/block; a night after any day is not the first night). Setting the night-step bookmark directly drives the same cycle ("Dawn" begins a day, "Dusk" begins a night); going from "Dawn" back to another step before anything happened that day resumes the same night. The overlay keeps `deaths_to_announce` players looking alive until they are announced or nominations begin; leftovers are dropped at dusk. The auto death effect only fires for daytime deaths — night kills stay silent. Vote outcomes are stored in the event (`outcome`) so rule changes don't alter old games; logs without one are resolved on replay. Day-cycle/nomination routes live in `routes/day.rs`.

**Dealing a game**: `POST /game/deal` starts a game with everyone seated and dealt a character in one call (`believes` for the Drunk and Lunatic, `bluffs` for the Demon); nothing changes unless all of it is valid. The step-by-step workflow below still works.

**Ending a day**: `POST /game/day/end` takes `?result=died|survived|appears_dead` (Devil's Advocate/Pacifist/Fool survive; a Zombuul `appears_dead`, setting `secretly_alive`), and records `DayEnded` when nobody is on the block. `?player=NAME` executes someone else than the block, and `?nobody=true` nobody. Either way nominations close (`nominations_closed`), except for a living Butcher after one execution. The day's executions, nominations (`last_day_nominations`), and deaths are kept through the following night for abilities that ask about them, and lapse at dawn.

**Who has seen their role** (`looks.rs`): the phone page sends `POST /players/saw_role` once a role is on its screen, and the state lists them in `saw_role`. Like the live vote it isn't an event, so undo never takes a look back.

**Correcting a vote**: `POST /game/nominations/correct` changes whose hands were up in one of today's nominations, then works out the block again from all of them, each against the `threshold` it had at the time, and spends or returns dead votes to match. The outcomes are stored in the event.

**Nominators and exile**: nominations and `vote/start` take an optional `nominator` (living, once per day; see `eligible_nominators`). Nominating a traveler is a call for exile: everyone may support it, no dead votes are spent, it needs half of all players (`exile_threshold`), and it never touches the block (`outcome` is `exiled`/`exile_failed`).

**Travelers that change voting** apply while the traveler is alive and not drunk, poisoned, or spent (`GameState::active`): a Voudon limits votes to themself and the dead, spends no dead votes, and drops the threshold to one (`majority_required: false`); a Bishop rejects player nominators and raises a `storyteller_note` until an opposing player is nominated; a Judge can force a result with `judge: "pass"|"fail"` on `nominations` or `vote/confirm`, once per game, and a forced pass closes nominations.

**Characters and reminders**: `POST /players/set_character` turns one player into another character (Scarlet Woman → Imp); `/players/swap_character` trades two, moving alignments too before day 1 unless `swap_alignments` says otherwise. `POST /players/reorder` sets the seating, which decides `living_neighbors`. Status effects carry a source player and an expiry (`reminders`; `status_effects` stays a plain name list): both default from the character's `effect_rules` in the game data, expired ones are removed by the dusk/dawn event itself (or replaced via `becomes`, which is how the Courtier's "Drunk 1" → 2 → 3 counts its days), and those marked `ends_with_source` end when the source dies or changes character. The Drunk is a Townsfolk with "Is the Drunk"; the Lunatic is a Demon with "Is the Lunatic". Neither is ever dealt from the pool.

**Night cards** (`night_info.rs`): each entry of `night_steps` says who to `wake`, why to `skip` it, what is `missing`, and has `cards` with what to show. A card's `truth` is always the true answer; `honesty` (`must_be_true`/`may_be_false`/`must_be_false`) and `reasons` say when the storyteller may or must lie (drunk, poisoned, the Drunk, a Recluse or Spy who changes the answer, a Vortox). The server never picks the lie. `choose` and `wakes` on a night step come from the game data. `POST /game/night/shown` optionally records what a player saw, for the journal and `previously_shown`; nothing may depend on it.

**Staying in step** (`request_guard.rs`, `game_manager.rs`): every state has a `revision` that only rises (timer and votes included), and a `state_tag` naming the exact point in the game (the last event's ID). `POST`s run one at a time, so a handler must never wait on something slow; any of them accepts `Idempotency-Key` (a retry returns the first reply) and `If-Match: <state_tag>` (412 `stale_state` if the game moved on). Errors carry an `ErrorCode` (`app.rs`) besides `detail`: give new failures one that clients can act on.

**Live vote tally** (`vote.rs`): `POST /game/vote/start` opens an ephemeral tally (not event-sourced, like the timer) surfaced as `vote_in_progress` in `/game/state`/SSE so the overlay shows the count climbing; `POST /game/vote/voter` raises or lowers one hand, `POST /game/vote/voters` replaces the whole selection, `POST /game/vote/cancel` abandons it, and `POST /game/vote/confirm` records the nomination through the same path as `POST /game/nominations`, optionally with the final `voters`. `votes` is the counted total with the "3 Votes" and "Negative Vote" reminders applied (`GameState::count_votes`), unless the request overrides it. The tally clears on phase changes, `day/end`, game switches (new/load/rewind/fork), and game end; a failed confirm restores it.

**Game over & journal**: the state carries a derived `game_over_hint` (demon dead, two players left with the demon standing, or a character's own ending: Saint, Mayor, Vortox, Evil Twin, Mastermind — a hint, never a ruling) and `winner` once `POST /game/end {winner}` records the outcome (400 on re-end, unless `change` is set). `game_over` gives the same hint as `{winner, why}`. `POST /game/reveal {players}` then shows those characters on the projector. `GET /game/journal` renders the event log as Markdown — sections per day/night, one line per event, winner at the bottom — ready to paste into the group chat.

**Events** (`events.rs`): `EventPayload` is an internally-tagged serde enum (`#[serde(tag = "type")]`); the `type` tag values and JSON shape match the on-disk event log exactly. The pure `apply(state, event) -> GameState` and `replay()` functions live in `apply.rs`.

**Event Store** (`event_store.rs`): `rusqlite`-backed persistence. Single `events` table with `game_id`, `sequence`, `event_type`, and JSON `payload`. Supports `get_events()`, `undo_after_sequence()` (rewind), `redo()`, and `fork_game()`. Rewound events move to `undone_events`, grouped by rewind and keyed by the event they followed, so they can be redone from that point.

**Character/Script System**: Character, traveler, and night-step definitions are embedded from `data/botc_data.json` (`include_str!`) and parsed into `Script`/`Character` structs. `scripts.rs` is the registry (`get_script_by_name`); all three base editions (Trouble Brewing, Sects & Violets, Bad Moon Rising) have their character pools, travelers, and night orders wired up. Every character and traveler has an icon in `static/icons`, named after it (`get_icon_path`); a test checks none are missing.

**Real-time Updates**: `GET /game/stream` provides Server-Sent Events (SSE) via a `tokio::sync::broadcast` channel. REST endpoints remain available for polling (used by the iOS app).

**API Architecture**: RESTful endpoints in `routes/` organized by domain (game, players, characters, scripts, sounds, timer, lights). Shared state is an `AppState` injected via axum's `State` extractor. Endpoints/DTOs are annotated with `utoipa`; `GET /openapi.json` serves the full OpenAPI 3.1 spec (with a usage guide in `info.description`).

**DMX Lighting** (`lighting.rs`): Optional serial connection (`serialport`) to OpenDMX/FTDI USB interfaces for moving head lights and a fog machine. Public methods write a shadow copy of the 512-channel DMX universe; a background transmitter thread streams it continuously (~40Hz) with proper BREAK/start-code framing. Player spotlight calibration persists to `LIGHTING_POSITIONS_PATH`. **Sound** (`sound.rs`) uses `rodio`; **APNS** (`apns.rs`) uses `reqwest` + `jsonwebtoken` (ES256). All degrade gracefully when hardware/keys are absent.

**Scene Effects** (`effects.rs`): `POST /lights/scene/{name}` runs a scene as a coordinated effect: a timed DMX cue sequence (`build_cues()`), the scene's paired sound (death→death, drama→drama, goodnight→music_box, morning→rooster, reveal→drumroll, alarm→alarm, sad_trumpet→sad_trumpet, wilhelm→wilhelm; `?silent=true` to skip, `?sound=<name>` to swap in any sound from `/sounds/list`), and an `ActiveEffect {id, scene, duration_ms}` surfaced in `/game/state` and SSE frames so the overlay plays a matching full-screen visual (`EffectOverlay.tsx` + keyframes in `index.css`). Effect length follows the chosen sound's audio duration; dimmer fades are interpolated at ~30 steps/s. A new trigger supersedes any running effect. **Auto-effects** (`GET`/`POST /lights/auto_effects`, all default off, in-memory only): individually togglable hooks that fire death on a player dying, drama on a nomination, and goodnight/morning when the night-step bookmark crosses the day/night boundary (day = "Dawn").

**Tablet app** (`tablet/`): a native storyteller app for a OnePlus Pad 3 running Denial (Arch Linux ARM), as a crate of its own with its own lock file and Rust version. It embeds the backend as a library (`app::serve`) to host a game, or connects to a server elsewhere; either way `link.rs` follows `/game/stream` over HTTP, and the screens (`ui/`) only see `GameStateResponse`, the backend's own type. So types in that response need `Deserialize` too. Dropping a `Session` stops the server. The TV opens `/overlay` from the tablet. Saved games are in `~/.local/share/deaths-door`. In `ui/`, `Act` (`ui.rs`) is everything a press can do and `App::act` the one place it happens, for fingers, keys, and tests alike; `touch.rs` turns touches into presses and holds. `turn.rs` decides what a night step says, asks, and shows, without drawing (tested in `tablet/tests/night.rs`), and `play.rs` keeps the game's local state: drafts of choices the server doesn't hold, undo, and requests. A choice becomes a reminder at once, or an attack when the step ends (`Picks`). `turn/after.rs` works out what else a step leads to when it ends (`Change`: a new character, side, or reminder) and who has to be told (`Tell`, each a stop of its own in the night). Setup (`setup/`, with `plan.rs` for the counts and the deal) sends one `POST /game/deal`. By day the town may see the screen, so nights, characters, and secret changes stay covered except while peeking (10 seconds); keep it that way in new screens. Reminders have colours that hint at what they do (`theme::effect`), so they can be scanned for. On a script, only a character's own reminders share one (Investigator's right and wrong), or those that mean the same: never red or gold, which mean evil and chosen, or grey, which reads as a label. Names and sentences are `line` and `prose` (Spectral, regular); whatever is small is a `label` (Source Sans). Players' names are never labels, even shrunk to fit. Everything that moves goes through `motion.rs`, by name, with one of its curves or springs: a press shows at once and nothing waits for a movement; marks are drawn and fade when taken back; what goes round the table moves by its angle; and **secrets never fade out** (`App::light` drops every movement when they leave the screen), so a new screen with secrets belongs in `shows_secrets`. `Rig::film` takes pictures of a movement, and any screen that never comes to rest fails its scenario. `story.rs` replays `/game/history` with the backend's own `apply` to say what happened, for "Fix a mistake" (`rewind.rs`: go back, put back, or play on in a copy) and the log on a player's sheet. `compose.rs` makes a card for what no night step covers. What a screen decides without drawing belongs in a module with tests in `tablet/tests/`. `tablet/pictures` plays whole games through the real screens, press by press, and takes pictures of them: add a scenario (`scenarios.rs`) for a new flow, use `look` for how something looks, and run all of `play` before installing or committing.

**The projector** (`frontend/src/components/wall/`): `/overlay` is for the whole room, so it shows only what the town knows: never a death in `deaths_to_announce`, a character, a reminder, or `game_over` before there is a `winner`. `sceneOf` (`town.ts`) picks what is up: a title before the first night, nothing at all (scene effects included) at night, then the day, the open vote, the end of the day, and the ending. People may sit in front of the bottom of it, so the clock and the count are at the top, then the players (`flatten`: the tablet's circle as two rows), and only what can be missed is below them. It is drawn for 1920x1080 and scaled in `--u`, in the tablet's typefaces, marks and curves (`wall.css`). The players stay mounted between the day and a vote, so only what changes moves; night is black at once. A player's `death` says when and how they died.

**Served pages** (`app.rs`): besides the JSON API, the backend serves the built React app from `static/app` (fallback route — `/overlay` is the projector overlay), a standalone role-reveal screen at `/reveal` (`static/role.html`), and an interactive dev console at `/debug` (`static/debug.html`). The `/debug` console subscribes to the SSE stream and exposes buttons that drive game state (day cycle, live vote tally, night phase, reveals, etc.) — handy for testing without the iOS app. `/static/*` serves the remaining assets.

### Key Data Flow

1. **Game Creation**: Script selected → Game state initialized → Roles manually included via API → Ready for players
2. **Mutations**: Route handler calls `manager.execute(...)`, which validates and decides on an event → `apply()` produces new immutable state → Event persisted to SQLite → SSE subscribers notified via broadcast
3. **Switching timelines**: new game, load, rewind, and fork also broadcast the resulting state
4. **Frontend**: React overlay connects via `EventSource` to `/game/stream` → Receives full state on connect and after every mutation → Renders the scene for that state (see "The projector") and scene-effect visuals

### Important Game Setup Workflow

**Games start with NO roles included by default.** Roles must be manually selected for each game:

1. Create new game: `POST /game/new` with script name
2. Add roles: `POST /characters/add/multi` with selected character names
3. Add players: `POST /players/add` (players get random roles from included pool)
4. Add travelers: `POST /players/add_traveler` with specific traveler name

### Event Sourcing Endpoints

- `GET /game/history` — Full event log with human-readable descriptions
- `POST /game/rewind` — Rewind to a previous version; the later events can be redone
- `POST /game/undo` / `POST /game/redo` — Step back one event / restore what was undone from here (`GET /game/undone` lists the choices)
- `POST /game/fork` — Branch from a version into a new independent game
- `POST /game/load` — Load a saved game by ID
- `GET /game/list` — List all saved games (IDs, plus script, players, dates, and winner)
- `GET /game/stream` — SSE stream of game state changes

### Environment

- Rust stable (1.94+); `cargo` manages dependencies
- Node.js via mise (pinned to `latest`)
- On startup the server resumes the most recently played game (by event insertion order), or creates an empty game if the database is empty
- Set `SAMPLE_GAME=true` to load fresh sample game data on startup instead
- **Optional:** DMX USB interface for lighting effects; APNS key at `backend/keys/AuthKey_*.p8`

### Source-of-truth note

`data/botc_data.json` was originally dumped from the retired Python backend and is now the canonical source for character/traveler/night-step definitions. Edit it directly to change game data.

### Testing Strategy

Tests live in `backend/tests/`: `night_info.rs` (night cards), `clients.rs` (revisions, retries, undo/redo, error codes, the API spec), `event_sourcing.rs` (unit tests for `apply`/`replay`/store), `api.rs` (HTTP integration tests through the real router via `tower::ServiceExt::oneshot`, backed by an in-memory store), and `effects.rs` (scene/sound pairing and audio durations). Tests that trigger scenes use `?silent=true` so `make test` never plays audio. `tests/common/mod.rs` has helpers:

```rust
let app = test_app();                       // in-memory-backed router
new_game(&app).await;
// Add one role then one player -> deterministic assignment (only role available).
let alice = add_player_with_role(&app, "Alice", "Imp").await;
let (status, body) = get(&app, "/game/state").await;
```

### Code Standards

- **Backend**: `cargo fmt` (rustfmt) and `cargo clippy` clean (CI runs `clippy -D warnings`); proper error enums (`StoreError`, `GameError`) via `thiserror`, mapped to HTTP status by `From<…> for AppError`.
- **Frontend**: ESLint, TypeScript strict mode, Tailwind v4 + shadcn/ui
- **Immutability**: Game state is effectively immutable — all mutations go through `execute()`/`dispatch()`, which produces a new state via the pure `apply()` function.

### API Response Format

Player data is returned with nested character objects:
```json
{
  "id": 1,
  "seat": 1,
  "name": "Alice",
  "character": {
    "name": "Imp",
    "description": "...",
    "icon_path": "imp.png",
    "alignment": "evil",
    "category": "demon"
  },
  "is_alive": true,
  "secretly_alive": false,
  "has_used_dead_vote": false,
  "living_neighbors": ["Carol", "Bob"],
  "status_effects": ["Poisoned"],
  "reminders": [{ "name": "Poisoned", "source": "Bob", "expires": "dusk" }]
}
```

Errors use a `{"detail": "...", "code": "..."}` body.

### Error Handling

- **400 Bad Request**: Validation errors (duplicate players, invalid input, invalid rewind/fork version, unknown game id)
- **404 Not Found**: Resource not found (player, role, script, scene, etc.)
- **408 Request Timeout**: Role reveal timeout
- **409 Conflict**: Duplicate player name
- **412 Precondition Failed**: The game changed since the `If-Match` tag
- Status effect removal is safe (no error if effect doesn't exist)
