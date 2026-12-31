//! HTTP API integration tests, exercised through the real axum router.

mod common;

use axum::http::StatusCode;
use axum::Router;
use common::{
    add_player_with_role, add_roles, find_player, game_with_players, get, get_ok, get_text,
    new_game, post, post_ok, test_app,
};
use serde_json::{json, Value};

/// Extract the `name` field from each element of a JSON array.
fn names_of(v: &Value) -> Vec<&str> {
    v.as_array()
        .expect("expected a JSON array")
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn health_ok() {
    let app = test_app();
    let (status, body) = get(&app, "/health").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
}

#[tokio::test]
async fn new_game_then_script_name() {
    let app = test_app();
    new_game(&app).await;
    let (status, body) = get(&app, "/game/script/name").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!("trouble_brewing"));
}

#[tokio::test]
async fn new_game_unknown_script_is_404() {
    let app = test_app();
    let (status, body) = post(&app, "/game/new", json!({ "script_name": "nope" })).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["detail"], "Script not found");
}

#[tokio::test]
async fn set_demon_bluffs_appears_in_state() {
    let app = test_app();
    new_game(&app).await;

    // Case-insensitive input is canonicalized to the script's character names.
    let (status, body) = post(
        &app,
        "/game/bluffs",
        json!({ "bluffs": ["mayor", "Slayer", "empath"] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let names: Vec<&str> = body["demon_bluffs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Mayor", "Slayer", "Empath"]);

    // Bluffs are resolved to full character objects in the state snapshot.
    let (status, body) = get(&app, "/game/state").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["demon_bluffs"][0]["name"], "Mayor");
    assert!(body["demon_bluffs"][0]["description"]
        .as_str()
        .is_some_and(|d| !d.is_empty()));

    // An empty list clears them.
    let (status, body) = post(&app, "/game/bluffs", json!({ "bluffs": [] })).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["demon_bluffs"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn set_demon_bluffs_validates_input() {
    let app = test_app();
    new_game(&app).await;

    // More than 3 -> 400.
    let (status, _) = post(
        &app,
        "/game/bluffs",
        json!({ "bluffs": ["Mayor", "Slayer", "Empath", "Chef"] }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Unknown role -> 404.
    let (status, _) = post(&app, "/game/bluffs", json!({ "bluffs": ["Nonexistent"] })).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn chopping_block_set_clear_and_validation() {
    let app = test_app();
    new_game(&app).await;
    add_player_with_role(&app, "Alice", "Imp").await;
    add_player_with_role(&app, "Bob", "Chef").await;

    // Nothing on the block initially.
    let (_, body) = get(&app, "/game/state").await;
    assert_eq!(body["chopping_block"], json!(null));

    // Unknown player -> 404.
    let (status, _) = post(
        &app,
        "/game/chopping_block",
        json!({ "player_name": "Nobody" }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Set with votes; appears in the returned (and fetched) state.
    let (status, body) = post(
        &app,
        "/game/chopping_block",
        json!({ "player_name": "Alice", "votes": 4 }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["chopping_block"]["player_name"], "Alice");
    assert_eq!(body["chopping_block"]["votes"], 4);

    // Votes are optional; a new nomination replaces the block.
    let (status, body) = post(
        &app,
        "/game/chopping_block",
        json!({ "player_name": "Bob" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["chopping_block"]["player_name"], "Bob");
    assert_eq!(body["chopping_block"]["votes"], json!(null));

    // Explicit clear; clearing again is safe.
    let (status, body) = post(&app, "/game/chopping_block/clear", json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["chopping_block"], json!(null));
    let (status, _) = post(&app, "/game/chopping_block/clear", json!({})).await;
    assert_eq!(status, StatusCode::OK);

    // Dead players may be nominated too, so they can go on the block.
    post(
        &app,
        "/players/set_alive",
        json!({ "name": "Bob", "is_alive": false }),
    )
    .await;
    let (status, _) = post(
        &app,
        "/game/chopping_block",
        json!({ "player_name": "Bob" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn chopping_block_auto_clears_on_death_and_night() {
    let app = test_app();
    new_game(&app).await;
    add_player_with_role(&app, "Alice", "Imp").await;

    // Killing the player on the block clears it.
    post(
        &app,
        "/game/chopping_block",
        json!({ "player_name": "Alice", "votes": 3 }),
    )
    .await;
    let (status, _) = post(
        &app,
        "/players/set_alive",
        json!({ "name": "Alice", "is_alive": false }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, body) = get(&app, "/game/state").await;
    assert_eq!(body["chopping_block"], json!(null));

    // Night falling clears the block.
    post(
        &app,
        "/players/set_alive",
        json!({ "name": "Alice", "is_alive": true }),
    )
    .await;
    post(
        &app,
        "/game/chopping_block",
        json!({ "player_name": "Alice" }),
    )
    .await;
    let (status, _) = post(&app, "/game/night/phase/step", json!({ "step": "Dusk" })).await;
    assert_eq!(status, StatusCode::OK);
    let (_, body) = get(&app, "/game/state").await;
    assert_eq!(body["chopping_block"], json!(null));
}

#[tokio::test]
async fn scripts_list_contains_trouble_brewing() {
    let app = test_app();
    let (status, body) = get(&app, "/scripts/list").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["scripts"]["trouble_brewing"], "Trouble Brewing");
    assert_eq!(body["scripts"]["bad_moon_rising"], "Bad Moon Rising");
}

#[tokio::test]
async fn script_browsing_endpoints() {
    let app = test_app();

    let roles = get_ok(&app, "/scripts/trouble_brewing/role").await;
    assert_eq!(roles.as_array().unwrap().len(), 22);

    let body = get_ok(&app, "/scripts/trouble_brewing/role/Imp").await;
    assert_eq!(body["name"], "Imp");
    assert_eq!(body["category"], "demon");
    assert_eq!(body["alignment"], "evil");
    assert_eq!(body["icon_path"], "imp.png");

    let travelers = get_ok(&app, "/scripts/trouble_brewing/travelers").await;
    assert_eq!(travelers.as_array().unwrap().len(), 5);

    // Unknown script or role -> 404.
    let (status, _) = get(&app, "/scripts/unknown/role").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = get(&app, "/scripts/trouble_brewing/role/NotARole").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn characters_add_list_remove() {
    let app = test_app();
    new_game(&app).await;

    let (status, body) = post(
        &app,
        "/characters/add/multi",
        json!({ "names": ["Imp", "Chef", "Baron"] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["added_count"], 3);

    let (status, body) = get(&app, "/characters/list").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body.as_array().unwrap().len(), 3);

    let (status, _) = post(&app, "/characters/remove", json!({ "name": "Chef" })).await;
    assert_eq!(status, StatusCode::OK);
    let (_, body) = get(&app, "/characters/list").await;
    assert_eq!(body.as_array().unwrap().len(), 2);

    // Unknown role can't be added.
    let (status, _) = post(&app, "/characters/add", json!({ "name": "NotARole" })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn add_player_deterministic_and_duplicate_and_empty_pool() {
    let app = test_app();
    new_game(&app).await;

    // No roles yet -> 400.
    let (status, _) = post(&app, "/players/add", json!({ "name": "Alice" })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let body = add_player_with_role(&app, "Alice", "Imp").await;
    assert_eq!(body["name"], "Alice");
    assert_eq!(body["character"]["name"], "Imp");
    assert_eq!(body["alignment"], "evil");
    assert_eq!(body["is_alive"], true);

    // Duplicate name -> 409.
    post(&app, "/characters/add", json!({ "name": "Chef" })).await;
    let (status, _) = post(&app, "/players/add", json!({ "name": "Alice" })).await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn add_traveler_valid_and_invalid() {
    let app = test_app();
    new_game(&app).await;

    let (status, body) = post(
        &app,
        "/players/add_traveler",
        json!({ "name": "Wanderer", "traveler": "Beggar" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["character"]["name"], "Beggar");

    let (status, _) = post(
        &app,
        "/players/add_traveler",
        json!({ "name": "Other", "traveler": "NotATraveler" }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn killing_poisoner_clears_poisoned_effect() {
    let app = test_app();
    game_with_players(&app, &[("Pat", "Poisoner"), ("Cara", "Chef")]).await;

    post_ok(
        &app,
        "/players/add_status_effect",
        json!({ "name": "Cara", "status_effect": "Poisoned" }),
    )
    .await;
    post_ok(
        &app,
        "/players/set_alive",
        json!({ "name": "Pat", "is_alive": false }),
    )
    .await;

    let players = get_ok(&app, "/players/list").await;
    let cara = find_player(&players, "Cara");
    assert_eq!(cara["status_effects"].as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn visibility_and_role_reveal() {
    let app = test_app();
    new_game(&app).await;
    add_player_with_role(&app, "Alice", "Imp").await;

    let (_, vis) = get(&app, "/players/visibility").await;
    assert_eq!(vis, json!(false));

    let (status, vis) = post(
        &app,
        "/players/set_visibility",
        json!({ "should_reveal_roles": true }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(vis, json!(true));

    // With visibility on, the reveal endpoint returns immediately.
    let (status, body) = get(&app, "/players/name/Alice").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["character"]["name"], "Imp");

    // Unknown player -> 404.
    let (status, _) = get(&app, "/players/name/Nobody").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn rename_swap_alignment_remove() {
    let app = test_app();
    new_game(&app).await;
    add_player_with_role(&app, "Alice", "Imp").await;
    add_player_with_role(&app, "Bob", "Chef").await;

    // Rename
    let (status, body) = post(
        &app,
        "/players/rename",
        json!({ "name": "Alice", "new_name": "Alice2" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["name"], "Alice2");

    // Swap
    let (status, body) = post(
        &app,
        "/players/swap_character",
        json!({ "name1": "Alice2", "name2": "Bob" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["player1"]["character"]["name"], "Chef");
    assert_eq!(body["player2"]["character"]["name"], "Imp");

    // Set alignment
    let (status, body) = post(
        &app,
        "/players/set_alignment",
        json!({ "name": "Bob", "alignment": "good" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["alignment"], "good");

    // Remove
    let (status, body) = post(&app, "/players/remove", json!({ "name": "Bob" })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["remaining_players"], json!(["Alice2"]));

    // Removing a missing player -> 404.
    let (status, _) = post(&app, "/players/remove", json!({ "name": "Ghost" })).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn game_state_shape() {
    let app = test_app();
    new_game(&app).await;
    add_player_with_role(&app, "Alice", "Imp").await;

    let (status, body) = get(&app, "/game/state").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["script_name"], "trouble_brewing");
    assert_eq!(body["players"].as_array().unwrap().len(), 1);
    assert_eq!(body["living_player_count"], 1);
    assert_eq!(body["execution_threshold"], 1);
    assert!(body["timer"]["is_running"].is_boolean());
    assert!(body["night_steps"].is_array());
    // Day/night cycle fields (games open on the first night).
    assert_eq!(body["phase"], "night");
    assert_eq!(body["day_number"], 0);
    assert_eq!(body["deaths_to_announce"], json!([]));
    assert_eq!(body["nominations_today"], json!([]));
    assert_eq!(body["eligible_voters"], json!(["Alice"]));
}

#[tokio::test]
async fn history_rewind_fork_load_list() {
    let app = test_app();
    new_game(&app).await;
    add_player_with_role(&app, "Alice", "Imp").await;
    add_player_with_role(&app, "Bob", "Chef").await;

    let (status, hist) = get(&app, "/game/history").await;
    assert_eq!(status, StatusCode::OK);
    let version = hist["version"].as_i64().unwrap();
    assert!(version >= 5);
    assert!(hist["events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["description"] == "Alice joined as Imp"));

    // Fork from version 2 into a new game.
    let (status, fork) = post(&app, "/game/fork", json!({ "from_version": 2 })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(fork["version"], 2);

    // List shows at least the original + the fork.
    let (_, list) = get(&app, "/game/list").await;
    assert!(list["game_ids"].as_array().unwrap().len() >= 2);

    // Rewind the (now active, forked) game to version 1.
    let (status, _) = post(&app, "/game/rewind", json!({ "to_version": 1 })).await;
    assert_eq!(status, StatusCode::OK);

    // Out-of-range versions -> 400 for both rewind and fork.
    for body in [json!({ "to_version": 999 }), json!({ "to_version": 0 })] {
        let (status, _) = post(&app, "/game/rewind", body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    for body in [json!({ "from_version": 999 }), json!({ "from_version": 0 })] {
        let (status, _) = post(&app, "/game/fork", body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn night_phase_controls() {
    let app = test_app();
    new_game(&app).await;

    let (status, body) = post(
        &app,
        "/game/night/phase/step",
        json!({ "step": "Poisoner" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["current_night_step"], "Poisoner");

    // Toggling first night resets the step to Dusk.
    let (status, body) = post(
        &app,
        "/game/night/phase/first_night",
        json!({ "is_first_night": false }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["is_first_night"], false);
    assert_eq!(body["current_night_step"], "Dusk");
}

#[tokio::test]
async fn timer_endpoints() {
    let app = test_app();

    let (status, body) = get(&app, "/timer/set/300").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["seconds"], 300);
    assert_eq!(body["is_running"], true);

    let (_, body) = get(&app, "/timer/fetch").await;
    assert_eq!(body["seconds"], 300);

    let (status, body) = get(&app, "/timer/stop").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["is_running"], false);

    // Adding seconds adjusts the countdown; a large negative delta clamps at 0.
    let body = get_ok(&app, "/timer/add/60").await;
    assert_eq!(body["seconds"], 360);
    let body = get_ok(&app, "/timer/add/-3600").await;
    assert_eq!(body["seconds"], 0);

    // It can be set without starting it.
    let body = get_ok(&app, "/timer/stop").await;
    assert_eq!(body["is_running"], false);
    let body = post_ok(&app, "/timer/set/180?start=false", json!({})).await;
    assert_eq!(body["is_running"], false);
    assert_eq!(body["seconds"], 180);

    // Start can set the countdown in the same call.
    let body = get_ok(&app, "/timer/start?seconds=120").await;
    assert_eq!(body["is_running"], true);
    assert_eq!(body["seconds"], 120);

    // Out-of-range -> 400.
    let (status, _) = get(&app, "/timer/set/99999").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = get(&app, "/timer/add/-99999").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Push-token registration is accepted (APNS degrades gracefully sans keys).
    let body = post_ok(&app, "/timer/push_token", json!({ "push_token": "abc" })).await;
    assert_eq!(body["status"], "registered");
}

#[tokio::test]
async fn sounds_and_lights_basics() {
    let app = test_app();

    let (status, body) = get(&app, "/sounds/list").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["death"].is_array());

    let (status, _) = get(&app, "/sounds/play/notasound").await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Lighting degrades gracefully with no hardware.
    let (status, body) = get(&app, "/lights/status").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["connected"], false);

    let (status, body) = get(&app, "/lights/scenes/list").await;
    assert_eq!(status, StatusCode::OK);
    let scenes: Vec<&str> = body["scenes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap())
        .collect();
    for expected in ["death", "drama", "goodnight", "morning", "blackout"] {
        assert!(scenes.contains(&expected), "missing scene {expected}");
    }

    let (status, _) = post(&app, "/lights/scene/notascene", json!({})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = post(&app, "/lights/blackout", json!({})).await;
    assert_eq!(status, StatusCode::OK);

    // Spotlight without a calibrated position -> 404 (player 999 is never calibrated).
    let (status, _) = post(&app, "/lights/spotlight/player/999", json!({})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn scene_effect_lifecycle() {
    let app = test_app();
    new_game(&app).await;

    // Trigger the death scene silently (no audio during tests). Its effect
    // length follows the death.wav audio (~1.5s), not the 3s default.
    let (status, body) = post(&app, "/lights/scene/death?silent=true", json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "success");
    assert_eq!(body["effect"]["scene"], "death");
    assert_eq!(body["sound"], json!(null));
    let duration = body["effect"]["duration_ms"].as_u64().unwrap();
    if cfg!(feature = "sound") {
        assert!(
            (1000..3000).contains(&duration),
            "death effect should follow its ~1.5s audio, got {duration}ms"
        );
    } else {
        assert_eq!(duration, 3000);
    }

    // While playing, the effect is visible in the game state snapshot.
    let (_, state) = get(&app, "/game/state").await;
    assert_eq!(state["active_effect"]["scene"], "death");

    // A new trigger supersedes the old one (id increments, scene swaps).
    let first_id = body["effect"]["id"].as_u64().unwrap();
    let (_, body2) = post(&app, "/lights/scene/morning?silent=true", json!({})).await;
    assert!(body2["effect"]["id"].as_u64().unwrap() > first_id);
    let (_, state) = get(&app, "/game/state").await;
    assert_eq!(state["active_effect"]["scene"], "morning");

    // Blackout is instant: zero duration, no lingering active effect.
    let (status, body) = post(&app, "/lights/scene/blackout", json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["effect"]["duration_ms"], 0);
    let (_, state) = get(&app, "/game/state").await;
    assert_eq!(state["active_effect"], json!(null));

    // The deprecated integrated alias still works. (Fog has no paired sound,
    // so this stays silent during test runs and gets the default duration.)
    let (status, body) = post(&app, "/lights/scene/integrated/fog", json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["effect"]["scene"], "fog");
    assert_eq!(body["sound"], json!(null));
    assert_eq!(body["effect"]["duration_ms"], 3000);
}

#[tokio::test]
async fn auto_effects_toggle_individually_and_fire_on_game_events() {
    // Auto-triggers play real sounds; mute the server so test runs stay quiet.
    std::env::set_var("DEATHS_DOOR_MUTE", "1");

    let app = test_app();
    game_with_players(&app, &[("Alice", "Imp"), ("Bob", "Chef")]).await;

    // Everything defaults off...
    let body = get_ok(&app, "/lights/auto_effects").await;
    assert_eq!(
        body,
        json!({ "death": false, "nomination": false, "goodnight": false, "morning": false })
    );

    // ...so a death fires nothing.
    post_ok(
        &app,
        "/players/set_alive",
        json!({ "name": "Bob", "is_alive": false }),
    )
    .await;
    let state = get_ok(&app, "/game/state").await;
    assert_eq!(state["active_effect"], json!(null));
    post_ok(
        &app,
        "/players/set_alive",
        json!({ "name": "Bob", "is_alive": true }),
    )
    .await;

    // Toggles are individual; omitted fields keep their value.
    let body = post_ok(&app, "/lights/auto_effects", json!({ "death": true })).await;
    assert_eq!(body["death"], true);
    assert_eq!(body["nomination"], false);
    let body = post_ok(
        &app,
        "/lights/auto_effects",
        json!({ "nomination": true, "morning": true, "goodnight": true }),
    )
    .await;
    assert_eq!(body["death"], true);

    // Even with the death toggle on, night deaths stay silent (sneaky).
    post_ok(
        &app,
        "/players/set_alive",
        json!({ "name": "Bob", "is_alive": false }),
    )
    .await;
    let state = get_ok(&app, "/game/state").await;
    assert_eq!(state["active_effect"], json!(null));

    // Day breaks -> morning fires.
    post_ok(&app, "/game/day/begin", json!({})).await;
    let state = get_ok(&app, "/game/state").await;
    assert_eq!(state["active_effect"]["scene"], "morning");

    // A daytime death fires the death scene (revival never does).
    post_ok(
        &app,
        "/players/set_alive",
        json!({ "name": "Bob", "is_alive": true }),
    )
    .await;
    post_ok(
        &app,
        "/players/set_alive",
        json!({ "name": "Bob", "is_alive": false }),
    )
    .await;
    let state = get_ok(&app, "/game/state").await;
    assert_eq!(state["active_effect"]["scene"], "death");

    // A nomination fires drama.
    post_ok(
        &app,
        "/game/chopping_block",
        json!({ "player_name": "Alice" }),
    )
    .await;
    let state = get_ok(&app, "/game/state").await;
    assert_eq!(state["active_effect"]["scene"], "drama");

    // Night falls -> goodnight.
    post_ok(&app, "/game/night/begin", json!({})).await;
    let state = get_ok(&app, "/game/state").await;
    assert_eq!(state["active_effect"]["scene"], "goodnight");
    let goodnight_id = state["active_effect"]["id"].as_u64().unwrap();

    // Moving between two night steps re-fires nothing (same effect id).
    post_ok(&app, "/game/night/phase/step", json!({ "step": "Imp" })).await;
    let state = get_ok(&app, "/game/state").await;
    assert_eq!(state["active_effect"]["id"].as_u64().unwrap(), goodnight_id);

    // Raw step bookmarks still cross phases: Dawn -> morning, and the
    // first-night toggle (resets to Dusk) -> goodnight again.
    post_ok(&app, "/game/night/phase/step", json!({ "step": "Dawn" })).await;
    let state = get_ok(&app, "/game/state").await;
    assert_eq!(state["active_effect"]["scene"], "morning");
    post_ok(
        &app,
        "/game/night/phase/first_night",
        json!({ "is_first_night": false }),
    )
    .await;
    let state = get_ok(&app, "/game/state").await;
    assert_eq!(state["active_effect"]["scene"], "goodnight");
    assert!(state["active_effect"]["id"].as_u64().unwrap() > goodnight_id);
}

#[tokio::test]
async fn the_state_says_when_and_how_players_died() {
    let app = test_app();
    let town = [
        ("Alice", "Imp"),
        ("Bob", "Chef"),
        ("Cho", "Empath"),
        ("Dee", "Slayer"),
    ];
    game_with_players(&app, &town).await;
    let kill = |name: &str| json!({ "name": name, "is_alive": false });
    let death = |state: &Value, seat: usize| state["players"][seat]["death"].clone();
    let traveler = json!({ "name": "Eve", "traveler": "Beggar", "alignment": "good" });
    post_ok(&app, "/players/add_traveler", traveler).await;

    post_ok(&app, "/game/day/begin", json!({})).await;
    post_ok(&app, "/players/set_alive", kill("Bob")).await;
    let exile = json!({ "player_name": "Eve", "voters": ["Alice", "Cho", "Dee"] });
    post_ok(&app, "/game/nominations", exile).await;
    post_ok(&app, "/game/day/end?player=Cho", json!({})).await;
    post_ok(&app, "/game/night/begin", json!({})).await;
    // The night after day 1 is night 2.
    post_ok(&app, "/players/set_alive", kill("Dee")).await;
    let state = get_ok(&app, "/game/state").await;
    assert_eq!(death(&state, 0), Value::Null);
    let on = |cause: &str, number: u32| json!({ "cause": cause, "number": number });
    assert_eq!(death(&state, 1), on("day", 1));
    assert_eq!(death(&state, 2), on("executed", 1));
    assert_eq!(death(&state, 3), on("night", 2));
    assert_eq!(death(&state, 4), on("exiled", 1));

    let revive = json!({ "name": "Dee", "is_alive": true });
    post_ok(&app, "/players/set_alive", revive).await;
    let state = get_ok(&app, "/game/state").await;
    assert_eq!(death(&state, 3), Value::Null);
}

#[tokio::test]
async fn day_cycle_announces_overnight_deaths() {
    // Announcements always fire the death scene; keep the test run quiet.
    std::env::set_var("DEATHS_DOOR_MUTE", "1");

    let app = test_app();
    game_with_players(&app, &[("Alice", "Imp"), ("Bob", "Chef")]).await;

    // A night kill queues for announcement instead of being public.
    post_ok(
        &app,
        "/players/set_alive",
        json!({ "name": "Bob", "is_alive": false }),
    )
    .await;
    let state = get_ok(&app, "/game/state").await;
    assert_eq!(state["deaths_to_announce"], json!(["Bob"]));

    // Announcing is a daytime action.
    let (status, _) = post(
        &app,
        "/game/day/announce_death",
        json!({ "player_name": "Bob" }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Dawn breaks; the queue carries over. Beginning the day twice is a 400.
    let state = post_ok(&app, "/game/day/begin", json!({})).await;
    assert_eq!(state["phase"], "day");
    assert_eq!(state["day_number"], 1);
    assert_eq!(state["deaths_to_announce"], json!(["Bob"]));
    let (status, _) = post(&app, "/game/day/begin", json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Only queued players can be announced.
    for wrong in ["Ghost", "Alice"] {
        let (status, _) = post(
            &app,
            "/game/day/announce_death",
            json!({ "player_name": wrong }),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "announcing {wrong}");
    }

    // Announcing checks Bob off and fires the death scene.
    let state = post_ok(
        &app,
        "/game/day/announce_death",
        json!({ "player_name": "Bob" }),
    )
    .await;
    assert_eq!(state["deaths_to_announce"], json!([]));
    assert_eq!(state["active_effect"]["scene"], "death");
    let (status, _) = post(
        &app,
        "/game/day/announce_death",
        json!({ "player_name": "Bob" }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Night falls; a night after a day is not the first night.
    let state = post_ok(&app, "/game/night/begin", json!({})).await;
    assert_eq!(state["phase"], "night");
    assert_eq!(state["is_first_night"], false);
    let (status, _) = post(&app, "/game/night/begin", json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn nomination_votes_resolve_the_chopping_block() {
    let app = test_app();
    game_with_players(
        &app,
        &[
            ("Alice", "Imp"),
            ("Bob", "Chef"),
            ("Carol", "Empath"),
            ("Dave", "Mayor"),
            ("Erin", "Monk"),
            ("Frank", "Slayer"),
        ],
    )
    .await;

    // Nominations are a daytime action.
    let (status, _) = post(
        &app,
        "/game/nominations",
        json!({ "player_name": "Alice", "voters": ["Bob"] }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Dave dies overnight (he keeps a dead vote), then day breaks:
    // 5 living -> threshold 3.
    post_ok(
        &app,
        "/players/set_alive",
        json!({ "name": "Dave", "is_alive": false }),
    )
    .await;
    let state = post_ok(&app, "/game/day/begin", json!({})).await;
    assert_eq!(state["execution_threshold"], 3);
    assert_eq!(
        state["eligible_voters"],
        json!(["Alice", "Bob", "Carol", "Dave", "Erin", "Frank"])
    );

    // Below the threshold: nothing changes.
    let body = post_ok(
        &app,
        "/game/nominations",
        json!({ "player_name": "Alice", "voters": ["Bob", "Carol"] }),
    )
    .await;
    assert_eq!(body["outcome"], "block_unchanged");
    assert_eq!(body["chopping_block"], json!(null));

    // Meeting it takes the empty block; dead Dave's vote is spent by voting.
    let body = post_ok(
        &app,
        "/game/nominations",
        json!({ "player_name": "Bob", "voters": ["Alice", "Dave", "Erin"] }),
    )
    .await;
    assert_eq!(body["outcome"], "on_the_block");
    assert_eq!(body["chopping_block"]["player_name"], "Bob");
    assert_eq!(body["chopping_block"]["votes"], 3);
    assert_eq!(
        body["eligible_voters"],
        json!(["Alice", "Bob", "Carol", "Erin", "Frank"])
    );

    // A spent dead vote can't vote again.
    let (status, body) = post(
        &app,
        "/game/nominations",
        json!({ "player_name": "Carol", "voters": ["Dave"] }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    // Tying the block empties it: no one is executed on a tie.
    let body = post_ok(
        &app,
        "/game/nominations",
        json!({ "player_name": "Carol", "voters": ["Alice", "Erin", "Frank"] }),
    )
    .await;
    assert_eq!(body["outcome"], "tie_block_emptied");
    assert_eq!(body["chopping_block"], json!(null));

    // Beating retakes the block.
    let body = post_ok(
        &app,
        "/game/nominations",
        json!({ "player_name": "Erin", "voters": ["Alice", "Bob", "Carol", "Frank"] }),
    )
    .await;
    assert_eq!(body["outcome"], "on_the_block");
    assert_eq!(body["chopping_block"]["player_name"], "Erin");

    // Validation: repeat nominee, unknowns, duplicate voter.
    let (status, _) = post(
        &app,
        "/game/nominations",
        json!({ "player_name": "Bob", "voters": ["Alice"] }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST); // already nominated today
    let (status, _) = post(
        &app,
        "/game/nominations",
        json!({ "player_name": "Ghost", "voters": ["Alice"] }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = post(
        &app,
        "/game/nominations",
        json!({ "player_name": "Frank", "voters": ["Ghost"] }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = post(
        &app,
        "/game/nominations",
        json!({ "player_name": "Frank", "voters": ["Alice", "Alice"] }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // A vote total can outweigh the voter count (e.g. a Bureaucrat's vote).
    let body = post_ok(
        &app,
        "/game/nominations",
        json!({ "player_name": "Frank", "voters": ["Alice", "Bob"], "votes": 5 }),
    )
    .await;
    assert_eq!(body["outcome"], "on_the_block");
    assert_eq!(body["chopping_block"]["player_name"], "Frank");
    assert_eq!(body["chopping_block"]["votes"], 5);
    assert_eq!(body["nominations_today"].as_array().unwrap().len(), 5);

    // Ending the day executes whoever is on the block — publicly, so nothing
    // queues for announcement. Ending again is a safe no-op.
    let body = post_ok(&app, "/game/day/end", json!({})).await;
    assert_eq!(body["executed"], "Frank");
    assert_eq!(body["chopping_block"], json!(null));
    // Only Dave's unannounced night death is queued — the execution isn't.
    assert_eq!(body["deaths_to_announce"], json!(["Dave"]));
    let frank = find_player(&get_ok(&app, "/players/list").await, "Frank").clone();
    assert_eq!(frank["is_alive"], false);
    let body = post_ok(&app, "/game/day/end", json!({})).await;
    assert_eq!(body["executed"], json!(null));

    // Night wipes the day's nomination record.
    let state = post_ok(&app, "/game/night/begin", json!({})).await;
    assert_eq!(state["nominations_today"], json!([]));
}

#[tokio::test]
async fn a_tie_raises_the_number_to_beat() {
    let app = test_app();
    game_with_players(
        &app,
        &[
            ("Alice", "Imp"),
            ("Bob", "Chef"),
            ("Carol", "Empath"),
            ("Dave", "Mayor"),
            ("Erin", "Monk"),
            ("Frank", "Slayer"),
        ],
    )
    .await;
    let state = post_ok(&app, "/game/day/begin", json!({})).await;
    // 6 living -> threshold 3, and nothing standing yet.
    assert_eq!(state["execution_threshold"], 3);
    assert_eq!(state["votes_to_take_block"], 3);
    assert_eq!(state["tied_votes"], json!(null));

    let nominate = |nominee: &'static str, votes: u32| {
        let app = app.clone();
        async move {
            post_ok(
                &app,
                "/game/nominations",
                json!({ "player_name": nominee, "voters": [], "votes": votes }),
            )
            .await
        }
    };

    // Alice on the block with 4 -> 5 to take it.
    let body = nominate("Alice", 4).await;
    assert_eq!(body["outcome"], "on_the_block");
    assert_eq!(body["votes_to_take_block"], 5);

    // Bob ties at 4: block empties but the count stands for the day.
    let body = nominate("Bob", 4).await;
    assert_eq!(body["outcome"], "tie_block_emptied");
    assert_eq!(body["chopping_block"], json!(null));
    assert_eq!(body["tied_votes"], 4);
    assert_eq!(body["votes_to_take_block"], 5);

    // Carol's 4 merely re-ties; Dave's threshold-meeting 3 changes nothing.
    let body = nominate("Carol", 4).await;
    assert_eq!(body["outcome"], "tie_block_emptied");
    assert_eq!(body["chopping_block"], json!(null));
    let body = nominate("Dave", 3).await;
    assert_eq!(body["outcome"], "block_unchanged");
    assert_eq!(body["chopping_block"], json!(null));
    assert_eq!(body["tied_votes"], 4);

    // Erin's 5 beats the standing tie and takes the block.
    let body = nominate("Erin", 5).await;
    assert_eq!(body["outcome"], "on_the_block");
    assert_eq!(body["chopping_block"]["player_name"], "Erin");
    assert_eq!(body["tied_votes"], json!(null));
    assert_eq!(body["votes_to_take_block"], 6);

    // Manually clearing the block also forgets any standing count.
    nominate("Frank", 5).await; // re-tie at 5
    let body = post_ok(&app, "/game/chopping_block/clear", json!({})).await;
    assert_eq!(body["tied_votes"], json!(null));
    assert_eq!(body["votes_to_take_block"], 3);
}

#[tokio::test]
async fn live_vote_tally_lifecycle() {
    let app = test_app();
    game_with_players(
        &app,
        &[("Alice", "Imp"), ("Bob", "Chef"), ("Carol", "Empath")],
    )
    .await;

    // Tallies are a daytime thing, and need a session to update.
    let (status, _) = post(&app, "/game/vote/start", json!({ "player_name": "Alice" })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    post_ok(&app, "/game/day/begin", json!({})).await;
    let (status, _) = post(&app, "/game/vote/voters", json!({ "voters": ["Bob"] })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = post(&app, "/game/vote/start", json!({ "player_name": "Ghost" })).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Start a tally; it appears in the state (and thus every SSE frame).
    let state = post_ok(&app, "/game/vote/start", json!({ "player_name": "Alice" })).await;
    assert_eq!(state["vote_in_progress"]["player_name"], "Alice");
    assert_eq!(state["vote_in_progress"]["voters"], json!([]));

    // Bad voter lists are rejected and leave the tally alone.
    let (status, _) = post(
        &app,
        "/game/vote/voters",
        json!({ "voters": ["Bob", "Ghost"] }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = post(
        &app,
        "/game/vote/voters",
        json!({ "voters": ["Bob", "Bob"] }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let state = get_ok(&app, "/game/state").await;
    assert_eq!(state["vote_in_progress"]["player_name"], "Alice");

    // Each update replaces the whole selection (deselects included).
    post_ok(
        &app,
        "/game/vote/voters",
        json!({ "voters": ["Bob", "Carol"] }),
    )
    .await;
    let state = post_ok(&app, "/game/vote/voters", json!({ "voters": ["Bob"] })).await;
    assert_eq!(state["vote_in_progress"]["voters"], json!(["Bob"]));

    // Cancel abandons the tally without recording anything.
    let state = post_ok(&app, "/game/vote/cancel", json!({})).await;
    assert_eq!(state["vote_in_progress"], json!(null));
    assert_eq!(state["nominations_today"], json!([]));

    // Confirm records the nomination exactly like POST /game/nominations.
    post_ok(&app, "/game/vote/start", json!({ "player_name": "Alice" })).await;
    post_ok(
        &app,
        "/game/vote/voters",
        json!({ "voters": ["Bob", "Carol"] }),
    )
    .await;
    let body = post_ok(&app, "/game/vote/confirm", json!({})).await;
    assert_eq!(body["outcome"], "on_the_block");
    assert_eq!(body["chopping_block"]["player_name"], "Alice");
    assert_eq!(body["chopping_block"]["votes"], 2);
    assert_eq!(body["vote_in_progress"], json!(null));
    let (status, _) = post(&app, "/game/vote/confirm", json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // A confirm that fails validation keeps the tally up for fixing.
    post_ok(&app, "/game/vote/start", json!({ "player_name": "Carol" })).await;
    post_ok(&app, "/players/remove", json!({ "name": "Carol" })).await;
    let (status, _) = post(&app, "/game/vote/confirm", json!({})).await;
    assert_eq!(status, StatusCode::NOT_FOUND); // nominee left mid-tally
    let state = get_ok(&app, "/game/state").await;
    assert_eq!(state["vote_in_progress"]["player_name"], "Carol");

    // Night falling drops any open tally.
    post_ok(&app, "/game/night/begin", json!({})).await;
    let state = get_ok(&app, "/game/state").await;
    assert_eq!(state["vote_in_progress"], json!(null));
}

#[tokio::test]
async fn game_over_hint_and_recorded_winner() {
    let app = test_app();
    game_with_players(
        &app,
        &[("Alice", "Imp"), ("Bob", "Chef"), ("Carol", "Empath")],
    )
    .await;

    // Three living players and a living demon: nothing to report.
    let state = get_ok(&app, "/game/state").await;
    assert_eq!(state["game_over_hint"], json!(null));
    assert_eq!(state["winner"], json!(null));

    // The demon dying suggests good won.
    post_ok(
        &app,
        "/players/set_alive",
        json!({ "name": "Alice", "is_alive": false }),
    )
    .await;
    let state = get_ok(&app, "/game/state").await;
    let hint = state["game_over_hint"].as_str().unwrap();
    assert!(hint.contains("demon is dead"), "{hint}");

    // Two players left with the demon standing suggests evil won.
    post_ok(
        &app,
        "/players/set_alive",
        json!({ "name": "Alice", "is_alive": true }),
    )
    .await;
    post_ok(
        &app,
        "/players/set_alive",
        json!({ "name": "Bob", "is_alive": false }),
    )
    .await;
    let state = get_ok(&app, "/game/state").await;
    let hint = state["game_over_hint"].as_str().unwrap();
    assert!(hint.contains("evil may have won"), "{hint}");

    // The storyteller makes the call; unknown isn't a team.
    let (status, _) = post(&app, "/game/end", json!({ "winner": "unknown" })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let state = post_ok(&app, "/game/end", json!({ "winner": "evil" })).await;
    assert_eq!(state["winner"], "evil");
    assert_eq!(state["game_over_hint"], json!(null));
    let (status, _) = post(&app, "/game/end", json!({ "winner": "good" })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn journal_reads_like_a_story() {
    // Announcements fire the death scene; keep the test run quiet.
    std::env::set_var("DEATHS_DOOR_MUTE", "1");

    let app = test_app();
    game_with_players(&app, &[("Alice", "Imp"), ("Bob", "Chef")]).await;

    // A tiny game: Bob dies overnight, is announced at dawn, Alice gets
    // nominated and executed, evil wins.
    post_ok(
        &app,
        "/players/set_alive",
        json!({ "name": "Bob", "is_alive": false }),
    )
    .await;
    post_ok(&app, "/game/day/begin", json!({})).await;
    post_ok(
        &app,
        "/game/day/announce_death",
        json!({ "player_name": "Bob" }),
    )
    .await;
    post_ok(
        &app,
        "/game/nominations",
        json!({ "player_name": "Alice", "voters": ["Alice"] }),
    )
    .await;
    post_ok(&app, "/game/day/end", json!({})).await;
    post_ok(&app, "/game/end", json!({ "winner": "evil" })).await;

    let (status, journal) = get_text(&app, "/game/journal").await;
    assert_eq!(status, StatusCode::OK);
    for expected in [
        "# Blood on the Clocktower: Trouble Brewing",
        "## Setup & first night",
        "- Alice joined as Imp",
        "- Bob died",
        "## Day 1",
        "- Bob's death was announced",
        "- Alice was nominated: 1 vote (Alice)",
        "- Alice was executed",
        "**Evil wins!**",
    ] {
        assert!(
            journal.contains(expected),
            "journal missing {expected:?}:\n{journal}"
        );
    }
}

#[tokio::test]
async fn scene_sound_override_sets_effect_length() {
    let app = test_app();
    new_game(&app).await;

    // The Wilhelm scream (~2.6s) replaces the death sting (~1.5s), and the
    // effect length follows it. Silent so test runs stay quiet.
    let body = post_ok(
        &app,
        "/lights/scene/death?silent=true&sound=wilhelm",
        json!({}),
    )
    .await;
    assert_eq!(body["effect"]["scene"], "death");
    let duration = body["effect"]["duration_ms"].as_u64().unwrap();
    assert!(
        (2000..3500).contains(&duration),
        "expected a wilhelm-length effect, got {duration}ms"
    );

    // Unknown sound -> 404.
    let (status, _) = post(
        &app,
        "/lights/scene/death?silent=true&sound=nope",
        json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn sse_stream_emits_initial_state() {
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    let app = test_app();
    new_game(&app).await;
    add_player_with_role(&app, "Alice", "Imp").await;

    let req = Request::builder()
        .uri("/game/stream")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let content_type = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string();
    assert!(
        content_type.contains("text/event-stream"),
        "got {content_type}"
    );

    // Read frames until the first complete `data:` event (bounded by a timeout
    // so the never-ending stream can't hang the test).
    let mut body = resp.into_body();
    let mut buf = String::new();
    let read = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while let Some(Ok(frame)) = body.frame().await {
            if let Some(data) = frame.data_ref() {
                buf.push_str(&String::from_utf8_lossy(data));
                if buf.contains("data:") && buf.contains("\n\n") {
                    break;
                }
            }
        }
    })
    .await;
    assert!(read.is_ok(), "timed out waiting for an SSE frame");

    // The frame payload is the game-state JSON.
    let start = buf.find('{').expect("no JSON in SSE frame");
    let end = buf.rfind('}').expect("no JSON in SSE frame");
    let payload: serde_json::Value = serde_json::from_str(&buf[start..=end]).unwrap();
    assert_eq!(payload["script_name"], "trouble_brewing");
    assert_eq!(payload["players"][0]["character"]["name"], "Imp");
}

#[tokio::test]
async fn openapi_spec_is_served() {
    let app = test_app();
    let body = get_ok(&app, "/openapi.json").await;
    assert!(body["openapi"].as_str().unwrap().starts_with("3."));
    assert!(body["info"]["title"]
        .as_str()
        .unwrap()
        .contains("Death's Door"));

    let paths = body["paths"].as_object().unwrap();
    for path in [
        "/game/state",
        "/game/stream",
        "/players/add",
        "/characters/add/multi",
        "/lights/scene/{name}",
        "/timer/set/{seconds}",
    ] {
        assert!(paths.contains_key(path), "spec is missing {path}");
    }
}

#[tokio::test]
async fn malformed_request_bodies_use_the_error_shape() {
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    let app = test_app();
    new_game(&app).await;

    // Wrong field type -> 422 with a {"detail": ...} body.
    let (status, body) = post(&app, "/players/add", json!({ "name": 42 })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(body["detail"].is_string(), "expected detail, got {body}");

    // Invalid JSON syntax -> 400 with the same shape.
    let req = Request::builder()
        .method("POST")
        .uri("/players/add")
        .header("content-type", "application/json")
        .body(Body::from("{not json"))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(body["detail"].is_string(), "expected detail, got {body}");
}

#[tokio::test]
async fn night_step_endpoints_filter_by_phase() {
    let app = test_app();
    game_with_players(&app, &[("Pat", "Poisoner")]).await;

    // Info steps only exist on the first night; the Poisoner acts on both.
    let first = get_ok(&app, "/game/script/night/first").await;
    let first_names = names_of(&first);
    assert!(first_names.contains(&"Minion Info"));
    assert!(first_names.contains(&"Poisoner"));

    let other = get_ok(&app, "/game/script/night/other").await;
    let other_names = names_of(&other);
    assert!(!other_names.contains(&"Minion Info"));
    assert!(other_names.contains(&"Poisoner"));

    // /game/script/night/steps follows the current phase flag.
    let phase = get_ok(&app, "/game/night/phase").await;
    assert_eq!(phase["is_first_night"], true);
    let steps = get_ok(&app, "/game/script/night/steps").await;
    assert_eq!(names_of(&steps), first_names);

    post_ok(
        &app,
        "/game/night/phase/first_night",
        json!({ "is_first_night": false }),
    )
    .await;
    let steps = get_ok(&app, "/game/script/night/steps").await;
    assert_eq!(names_of(&steps), other_names);
}

#[tokio::test]
async fn script_roles_catalog_is_distinct_from_role_pool() {
    let app = test_app();
    new_game(&app).await;
    add_roles(&app, &["Imp", "Chef"]).await;

    // The catalog lists everything the script defines; the pool only what was added.
    let catalog = get_ok(&app, "/game/script/roles").await;
    assert_eq!(catalog.as_array().unwrap().len(), 22);
    let pool = get_ok(&app, "/characters/list").await;
    assert_eq!(names_of(&pool), ["Imp", "Chef"]);
}

#[tokio::test]
async fn status_effects_catalog_follows_characters_in_play() {
    let app = test_app();
    game_with_players(&app, &[("Pat", "Poisoner"), ("Mo", "Monk")]).await;

    let effects = get_ok(&app, "/game/status_effects").await;
    let pairs: Vec<(&str, &str)> = effects
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["name"].as_str().unwrap(),
                e["character_name"].as_str().unwrap(),
            )
        })
        .collect();
    // Sorted by character name: Monk before Poisoner.
    // "Is the Drunk" is always on offer: nobody holds the Drunk character.
    assert_eq!(
        pairs,
        [
            ("Is the Drunk", "Drunk"),
            ("Safe", "Monk"),
            ("Poisoned", "Poisoner")
        ]
    );
}

#[tokio::test]
async fn dead_vote_flow_updates_state() {
    let app = test_app();
    game_with_players(&app, &[("Alice", "Imp"), ("Bob", "Chef")]).await;

    let names = get_ok(&app, "/players/names").await;
    assert_eq!(names, json!(["Alice", "Bob"]));

    // A fresh death grants a dead vote...
    post_ok(
        &app,
        "/players/set_alive",
        json!({ "name": "Bob", "is_alive": false }),
    )
    .await;
    let state = get_ok(&app, "/game/state").await;
    assert_eq!(state["dead_players_with_vote"], json!(["Bob"]));

    // ...which disappears once used.
    let body = post_ok(
        &app,
        "/players/set_has_used_dead_vote",
        json!({ "name": "Bob", "has_used_dead_vote": true }),
    )
    .await;
    assert_eq!(body["has_used_dead_vote"], true);
    let state = get_ok(&app, "/game/state").await;
    assert_eq!(state["dead_players_with_vote"], json!([]));

    let (status, _) = post(
        &app,
        "/players/set_has_used_dead_vote",
        json!({ "name": "Ghost", "has_used_dead_vote": true }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn remove_status_effect_is_safe_when_absent() {
    let app = test_app();
    game_with_players(&app, &[("Alice", "Imp")]).await;

    // Removing an effect the player doesn't have succeeds without error.
    let body = post_ok(
        &app,
        "/players/remove_status_effect",
        json!({ "name": "Alice", "status_effect": "Poisoned" }),
    )
    .await;
    assert_eq!(body["status_effects"], json!([]));

    // Add-then-remove round-trips.
    post_ok(
        &app,
        "/players/add_status_effect",
        json!({ "name": "Alice", "status_effect": "Poisoned" }),
    )
    .await;
    let body = post_ok(
        &app,
        "/players/remove_status_effect",
        json!({ "name": "Alice", "status_effect": "Poisoned" }),
    )
    .await;
    assert_eq!(body["status_effects"], json!([]));

    let (status, _) = post(
        &app,
        "/players/remove_status_effect",
        json!({ "name": "Ghost", "status_effect": "Poisoned" }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn traveler_duplicate_name_and_claimed_traveler_are_rejected() {
    let app = test_app();
    new_game(&app).await;
    post_ok(
        &app,
        "/players/add_traveler",
        json!({ "name": "Wanderer", "traveler": "Beggar" }),
    )
    .await;

    // Duplicate player name -> 409, even for travelers.
    let (status, _) = post(
        &app,
        "/players/add_traveler",
        json!({ "name": "Wanderer", "traveler": "Thief" }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // A traveler already in play can't be claimed again.
    let (status, _) = post(
        &app,
        "/players/add_traveler",
        json!({ "name": "Drifter", "traveler": "Beggar" }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn load_game_switches_between_saved_games() {
    let app = test_app();
    game_with_players(&app, &[("Alice", "Imp")]).await;
    let hist = get_ok(&app, "/game/history").await;
    let first_id = hist["game_id"].as_str().unwrap().to_string();

    // A second game becomes active with its own players.
    game_with_players(&app, &[("Bob", "Chef")]).await;
    let names = get_ok(&app, "/players/names").await;
    assert_eq!(names, json!(["Bob"]));

    // Loading the first game restores its state.
    let body = post_ok(&app, "/game/load", json!({ "game_id": first_id })).await;
    assert_eq!(body["players"][0]["name"], "Alice");

    // Malformed and unknown ids -> 400.
    let (status, _) = post(&app, "/game/load", json!({ "game_id": "not-a-uuid" })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let unknown = uuid::Uuid::new_v4().to_string();
    let (status, _) = post(&app, "/game/load", json!({ "game_id": unknown })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn role_reveal_long_poll_unblocks_when_visibility_enabled() {
    let app = test_app();
    game_with_players(&app, &[("Alice", "Imp")]).await;

    // Start the long-poll before roles are revealed; it should wait.
    let poller = {
        let app = app.clone();
        tokio::spawn(async move { get(&app, "/players/name/Alice").await })
    };
    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    post_ok(
        &app,
        "/players/set_visibility",
        json!({ "should_reveal_roles": true }),
    )
    .await;

    let (status, body) = poller.await.unwrap();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["character"]["name"], "Imp");
}

#[tokio::test]
async fn phones_say_who_has_seen_their_role() {
    let app = test_app();
    game_with_players(&app, &[("Alice", "Imp"), ("Bob", "Chef")]).await;
    let alice = json!({ "name": "Alice" });

    // Nothing to see before roles are revealed, and asking isn't looking.
    let (status, body) = post(&app, "/players/saw_role", alice.clone()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "roles_not_revealed");
    let shown = json!({ "should_reveal_roles": true });
    post_ok(&app, "/players/set_visibility", shown).await;
    get_ok(&app, "/players/name/Bob").await;
    let before = get_ok(&app, "/game/state").await;
    assert_eq!(before["saw_role"], json!([]));

    post_ok(&app, "/players/saw_role", alice.clone()).await;
    post_ok(&app, "/players/saw_role", alice).await;
    let after = get_ok(&app, "/game/state").await;
    assert_eq!(after["saw_role"], json!(["Alice"]));
    // It isn't part of the game, so there is nothing to undo.
    assert_eq!(after["version"], before["version"]);
    assert!(after["revision"].as_u64() > before["revision"].as_u64());

    let renamed = json!({ "name": "Alice", "new_name": "Alicia" });
    post_ok(&app, "/players/rename", renamed).await;
    assert_eq!(
        get_ok(&app, "/game/state").await["saw_role"],
        json!(["Alicia"])
    );

    let nobody = json!({ "name": "Nobody" });
    let (status, _) = post(&app, "/players/saw_role", nobody).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    game_with_players(&app, &[("Alice", "Imp")]).await;
    assert_eq!(get_ok(&app, "/game/state").await["saw_role"], json!([]));
}

#[tokio::test]
async fn calibrate_then_spotlight_flow() {
    // Redirect calibration persistence away from the repo's assets directory.
    let file = std::env::temp_dir().join(format!("dd_api_positions_{}.json", std::process::id()));
    std::env::set_var("LIGHTING_POSITIONS_PATH", &file);

    let app = test_app();
    post_ok(
        &app,
        "/lights/calibrate/player/7/save",
        json!({ "pan": 120, "tilt": 80 }),
    )
    .await;

    let body = get_ok(&app, "/lights/calibrate/positions").await;
    assert_eq!(body["positions"]["7"]["pan"], 120);
    assert_eq!(body["positions"]["7"]["tilt"], 80);

    // With a saved position, spotlighting succeeds instead of 404ing.
    post_ok(&app, "/lights/spotlight/player/7", json!({})).await;

    std::env::remove_var("LIGHTING_POSITIONS_PATH");
    let _ = std::fs::remove_file(&file);
}

#[tokio::test]
async fn remove_role_is_case_insensitive_and_removes_one_copy() {
    let app = test_app();
    new_game(&app).await;
    post_ok(&app, "/characters/add", json!({ "name": "Imp" })).await;
    post_ok(&app, "/characters/add", json!({ "name": "Imp" })).await;

    let body = post_ok(&app, "/characters/remove", json!({ "name": "imp" })).await;
    assert_eq!(body["included_roles"], json!(["Imp"]));
    let body = post_ok(&app, "/characters/remove", json!({ "name": "IMP" })).await;
    assert_eq!(body["included_roles"], json!([]));

    let (status, _) = post(&app, "/characters/remove", json!({ "name": "Imp" })).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_execution_closes_the_day_and_dead_players_can_be_nominated() {
    let app = test_app();
    game_with_players(
        &app,
        &[("Alice", "Imp"), ("Bob", "Chef"), ("Carol", "Empath")],
    )
    .await;
    post_ok(
        &app,
        "/players/set_alive",
        json!({ "name": "Bob", "is_alive": false }),
    )
    .await;
    post_ok(&app, "/game/day/begin", json!({})).await;

    let body = post_ok(
        &app,
        "/game/nominations",
        json!({ "player_name": "Bob", "voters": ["Alice"] }),
    )
    .await;
    assert_eq!(body["outcome"], "on_the_block");
    let body = post_ok(&app, "/game/day/end", json!({})).await;
    assert_eq!(body["executed"], "Bob");
    assert_eq!(body["executed_today"], "Bob");

    // One execution per day: every way onto the block is closed.
    for (uri, req) in [
        (
            "/game/nominations",
            json!({ "player_name": "Carol", "voters": [] }),
        ),
        ("/game/vote/start", json!({ "player_name": "Carol" })),
        ("/game/chopping_block", json!({ "player_name": "Carol" })),
    ] {
        let (status, _) = post(&app, uri, req).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}");
    }

    // The next day opens them again.
    // The night still knows who was executed (the Undertaker asks).
    let state = post_ok(&app, "/game/night/begin", json!({})).await;
    assert_eq!(state["executed_today"], "Bob");
    let state = post_ok(&app, "/game/day/begin", json!({})).await;
    assert_eq!(state["executed_today"], json!(null));
    post_ok(&app, "/game/vote/start", json!({ "player_name": "Carol" })).await;
}

#[tokio::test]
async fn rename_rejects_a_name_already_in_use() {
    let app = test_app();
    game_with_players(&app, &[("Alice", "Imp"), ("Bob", "Chef")]).await;
    let (status, _) = post(
        &app,
        "/players/rename",
        json!({ "name": "Alice", "new_name": "Bob" }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    // Renaming to the same name is harmless.
    post_ok(
        &app,
        "/players/rename",
        json!({ "name": "Alice", "new_name": "Alice" }),
    )
    .await;
}

#[tokio::test]
async fn removing_a_traveler_leaves_the_pool_usable() {
    let app = test_app();
    new_game(&app).await;
    post_ok(
        &app,
        "/players/add_traveler",
        json!({ "name": "Tess", "traveler": "Thief" }),
    )
    .await;
    post_ok(&app, "/players/remove", json!({ "name": "Tess" })).await;
    let alice = add_player_with_role(&app, "Alice", "Imp").await;
    assert_eq!(alice["character"]["name"], "Imp");
}

#[tokio::test]
async fn journal_follows_the_step_bookmark_and_skips_bookkeeping() {
    let app = test_app();
    game_with_players(&app, &[("Alice", "Imp"), ("Bob", "Chef")]).await;
    for step in ["Imp", "Dawn", "Dusk", "Dawn"] {
        post_ok(&app, "/game/night/phase/step", json!({ "step": step })).await;
    }
    let (_, journal) = get_text(&app, "/game/journal").await;
    for heading in ["## Day 1", "## Night 2", "## Day 2"] {
        assert_eq!(journal.matches(heading).count(), 1, "{heading}: {journal}");
    }
    for noise in ["Night step set", "Added Imp to role pool"] {
        assert!(!journal.contains(noise), "{journal}");
    }
}

/// Start a game on any script with deterministic (player, role) pairs.
async fn script_game(app: &axum::Router, script: &str, players: &[(&str, &str)]) {
    post_ok(app, "/game/new", json!({ "script_name": script })).await;
    for (player, role) in players {
        add_player_with_role(app, player, role).await;
    }
}

async fn kill(app: &axum::Router, name: &str) {
    post_ok(
        app,
        "/players/set_alive",
        json!({ "name": name, "is_alive": false }),
    )
    .await;
}

fn step_names(state: &Value) -> Vec<&str> {
    names_of(&state["night_steps"])
}

#[tokio::test]
async fn scarlet_woman_becomes_the_imp() {
    let app = test_app();
    game_with_players(
        &app,
        &[
            ("Alice", "Imp"),
            ("Bob", "Scarlet Woman"),
            ("Carol", "Chef"),
            ("Dave", "Empath"),
        ],
    )
    .await;
    post_ok(&app, "/game/day/begin", json!({})).await;
    kill(&app, "Alice").await;

    let bob = post_ok(
        &app,
        "/players/set_character",
        json!({ "name": "Bob", "character": "imp" }),
    )
    .await;
    assert_eq!(bob["character"]["name"], "Imp");
    assert_eq!(bob["alignment"], "evil");

    let state = post_ok(&app, "/game/night/begin", json!({})).await;
    assert_eq!(state["game_over_hint"], json!(null));
    // The dead Imp stays the Imp, the new one acts, and the storyteller is
    // still prompted to show them their new character tonight.
    let alice = find_player(&state["players"], "Alice");
    assert_eq!(alice["character"]["name"], "Imp");
    assert!(step_names(&state).contains(&"Imp"));
    assert!(step_names(&state).contains(&"Scarlet Woman"));
    post_ok(&app, "/game/day/begin", json!({})).await;
    let state = post_ok(&app, "/game/night/begin", json!({})).await;
    assert!(!step_names(&state).contains(&"Scarlet Woman"));

    for (body, expected) in [
        (
            json!({ "name": "Carol", "character": "Vortox" }),
            StatusCode::NOT_FOUND,
        ),
        (
            json!({ "name": "Ghost", "character": "Imp" }),
            StatusCode::NOT_FOUND,
        ),
        (
            json!({ "name": "Carol", "character": "Drunk" }),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let (status, _) = post(&app, "/players/set_character", body).await;
        assert_eq!(status, expected);
    }
}

#[tokio::test]
async fn changing_character_keeps_alignment_and_ends_the_old_ability() {
    let app = test_app();
    game_with_players(
        &app,
        &[
            ("Pat", "Poisoner"),
            ("Cara", "Chef"),
            ("Ivy", "Imp"),
            ("Sam", "Slayer"),
        ],
    )
    .await;
    post_ok(&app, "/game/day/begin", json!({})).await;
    post_ok(
        &app,
        "/players/add_status_effect",
        json!({ "name": "Cara", "status_effect": "Poisoned" }),
    )
    .await;
    post_ok(
        &app,
        "/players/add_status_effect",
        json!({ "name": "Sam", "status_effect": "No Ability" }),
    )
    .await;

    // Mid-game the player's alignment stays unless given.
    let pat = post_ok(
        &app,
        "/players/set_character",
        json!({ "name": "Pat", "character": "Monk" }),
    )
    .await;
    assert_eq!(pat["alignment"], "evil");
    let sam = post_ok(
        &app,
        "/players/set_character",
        json!({ "name": "Sam", "character": "Imp", "alignment": "evil" }),
    )
    .await;
    assert_eq!(sam["alignment"], "evil");
    assert_eq!(sam["status_effects"], json!([]));
    let players = get_ok(&app, "/players/list").await;
    assert_eq!(find_player(&players, "Cara")["status_effects"], json!([]));
}

#[tokio::test]
async fn swapping_moves_alignment_during_setup_only() {
    let app = test_app();
    game_with_players(&app, &[("Alice", "Imp"), ("Bob", "Chef")]).await;
    let swap = json!({ "name1": "Alice", "name2": "Bob" });

    let body = post_ok(&app, "/players/swap_character", swap.clone()).await;
    assert_eq!(body["player1"]["alignment"], "good");
    assert_eq!(body["player2"]["alignment"], "evil");

    post_ok(&app, "/game/day/begin", json!({})).await;
    let body = post_ok(&app, "/players/swap_character", swap).await;
    assert_eq!(body["player1"]["character"]["name"], "Imp");
    assert_eq!(body["player1"]["alignment"], "good");

    let body = post_ok(
        &app,
        "/players/swap_character",
        json!({ "name1": "Alice", "name2": "Bob", "swap_alignments": true }),
    )
    .await;
    assert_eq!(body["player1"]["alignment"], "evil");
}

#[tokio::test]
async fn seating_order_decides_neighbors() {
    let app = test_app();
    game_with_players(
        &app,
        &[("A", "Imp"), ("B", "Chef"), ("C", "Empath"), ("D", "Monk")],
    )
    .await;
    let ids = |players: &Value| -> Vec<(String, u64)> {
        players
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                (
                    p["name"].as_str().unwrap().to_string(),
                    p["id"].as_u64().unwrap(),
                )
            })
            .collect()
    };
    let before = ids(&get_ok(&app, "/players/list").await);

    let players = post_ok(
        &app,
        "/players/reorder",
        json!({ "names": ["C", "A", "D", "B"] }),
    )
    .await;
    assert_eq!(names_of(&players), ["C", "A", "D", "B"]);
    assert_eq!(find_player(&players, "C")["seat"], 1);
    assert_eq!(
        find_player(&players, "C")["living_neighbors"],
        json!(["B", "A"])
    );
    let mut after = ids(&players);
    after.sort();
    assert_eq!(after, before, "IDs survive a reorder");

    // The dead are skipped over.
    kill(&app, "A").await;
    let players = get_ok(&app, "/players/list").await;
    assert_eq!(
        find_player(&players, "C")["living_neighbors"],
        json!(["B", "D"])
    );

    for names in [json!(["A", "B", "C"]), json!(["A", "A", "B", "C"])] {
        let (status, _) = post(&app, "/players/reorder", json!({ "names": names })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn the_drunk_and_the_lunatic_never_learn_who_they_are() {
    let app = test_app();
    new_game(&app).await;
    add_roles(&app, &["Drunk", "Empath"]).await;
    let alice = post_ok(&app, "/players/add", json!({ "name": "Alice" })).await;
    assert_eq!(alice["character"]["name"], "Empath");
    let (status, body) = post(&app, "/players/add", json!({ "name": "Bob" })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["detail"].as_str().unwrap().contains("Drunk"));

    // A Lunatic holds the Demon they think they are: they see an evil Demon,
    // while the game counts them as good and not as the Demon.
    script_game(
        &app,
        "bad_moon_rising",
        &[
            ("Lou", "Po"),
            ("Zed", "Zombuul"),
            ("Fay", "Fool"),
            ("Tia", "Tinker"),
        ],
    )
    .await;
    let lou = post_ok(
        &app,
        "/players/add_status_effect",
        json!({ "name": "Lou", "status_effect": "Is the Lunatic" }),
    )
    .await;
    assert_eq!(lou["alignment"], "good");
    post_ok(
        &app,
        "/players/set_visibility",
        json!({ "should_reveal_roles": true }),
    )
    .await;
    let seen = get_ok(&app, "/players/name/Lou").await;
    assert_eq!(seen["character"]["name"], "Po");
    assert_eq!(seen["alignment"], "evil");

    post_ok(&app, "/game/day/begin", json!({})).await;
    let state = post_ok(&app, "/game/night/begin", json!({})).await;
    assert!(step_names(&state).contains(&"Lunatic"));
    assert!(!step_names(&state).contains(&"Po"));
    kill(&app, "Zed").await;
    let hint = get_ok(&app, "/game/state").await["game_over_hint"].clone();
    assert!(hint.as_str().unwrap().contains("demon is dead"));
}

#[tokio::test]
async fn nominators_are_recorded_and_limited_to_one_a_day() {
    let app = test_app();
    game_with_players(
        &app,
        &[
            ("Alice", "Imp"),
            ("Bob", "Chef"),
            ("Carol", "Empath"),
            ("Dave", "Monk"),
        ],
    )
    .await;
    kill(&app, "Dave").await;
    let state = post_ok(&app, "/game/day/begin", json!({})).await;
    assert_eq!(
        state["eligible_nominators"],
        json!(["Alice", "Bob", "Carol"])
    );

    let body = post_ok(
        &app,
        "/game/nominations",
        json!({ "player_name": "Alice", "nominator": "Bob", "voters": ["Carol"] }),
    )
    .await;
    assert_eq!(body["nominations_today"][0]["nominator"], "Bob");
    assert_eq!(body["eligible_nominators"], json!(["Alice", "Carol"]));

    // Bob already nominated, Dave is dead, Ghost doesn't exist.
    for (nominator, expected) in [
        ("Bob", StatusCode::BAD_REQUEST),
        ("Dave", StatusCode::BAD_REQUEST),
        ("Ghost", StatusCode::NOT_FOUND),
    ] {
        let (status, _) = post(
            &app,
            "/game/vote/start",
            json!({ "player_name": "Carol", "nominator": nominator }),
        )
        .await;
        assert_eq!(status, expected, "{nominator}");
    }

    // The live tally carries it too, following a rename mid-vote.
    let state = post_ok(
        &app,
        "/game/vote/start",
        json!({ "player_name": "Carol", "nominator": "Alice" }),
    )
    .await;
    assert_eq!(state["vote_in_progress"]["nominator"], "Alice");
    post_ok(
        &app,
        "/players/rename",
        json!({ "name": "Carol", "new_name": "Caz" }),
    )
    .await;
    let body = post_ok(&app, "/game/vote/confirm", json!({})).await;
    assert_eq!(body["nominations_today"][1]["player_name"], "Caz");
    assert_eq!(body["nominations_today"][1]["nominator"], "Alice");

    // The Town Crier asks at night, so the record outlives the day.
    let state = post_ok(&app, "/game/night/begin", json!({})).await;
    assert_eq!(state["nominations_today"], json!([]));
    assert_eq!(state["last_day_nominations"].as_array().unwrap().len(), 2);
    let state = post_ok(&app, "/game/day/begin", json!({})).await;
    assert_eq!(state["last_day_nominations"], json!([]));
}

#[tokio::test]
async fn an_execution_need_not_kill() {
    let app = test_app();
    script_game(
        &app,
        "bad_moon_rising",
        &[
            ("Zed", "Zombuul"),
            ("Fay", "Fool"),
            ("Sal", "Sailor"),
            ("Tia", "Tinker"),
            ("Gus", "Goon"),
        ],
    )
    .await;

    post_ok(&app, "/game/day/begin", json!({})).await;
    post_ok(
        &app,
        "/game/chopping_block",
        json!({ "player_name": "Fay" }),
    )
    .await;
    let body = post_ok(&app, "/game/day/end?result=survived", json!({})).await;
    assert_eq!(body["executed"], "Fay");
    assert_eq!(body["execution_result"], "survived");
    assert_eq!(find_player(&body["players"], "Fay")["is_alive"], true);
    assert_eq!(body["nominations_closed"], true);

    // A Zombuul's first death fools the town but not the storyteller.
    post_ok(&app, "/game/night/begin", json!({})).await;
    post_ok(&app, "/game/day/begin", json!({})).await;
    post_ok(
        &app,
        "/game/chopping_block",
        json!({ "player_name": "Zed" }),
    )
    .await;
    let body = post_ok(&app, "/game/day/end?result=appears_dead", json!({})).await;
    let zed = find_player(&body["players"], "Zed");
    assert_eq!(zed["is_alive"], false);
    assert_eq!(zed["secretly_alive"], true);
    assert_eq!(body["living_player_count"], 4);
    assert_eq!(body["game_over_hint"], json!(null));
    let state = post_ok(&app, "/game/night/begin", json!({})).await;
    assert!(step_names(&state).contains(&"Zombuul"));

    // The second death is real.
    post_ok(&app, "/game/day/begin", json!({})).await;
    post_ok(
        &app,
        "/game/chopping_block",
        json!({ "player_name": "Zed" }),
    )
    .await;
    let body = post_ok(&app, "/game/day/end", json!({})).await;
    assert_eq!(
        find_player(&body["players"], "Zed")["secretly_alive"],
        false
    );
    assert!(body["game_over_hint"]
        .as_str()
        .unwrap()
        .contains("demon is dead"));

    let (status, _) = post(&app, "/game/day/end?result=nonsense", json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn travelers_are_exiled_not_executed() {
    let app = test_app();
    game_with_players(
        &app,
        &[
            ("Alice", "Imp"),
            ("Bob", "Chef"),
            ("Carol", "Empath"),
            ("Dave", "Monk"),
        ],
    )
    .await;
    for (name, traveler) in [("Tess", "Thief"), ("Gil", "Gunslinger")] {
        post_ok(
            &app,
            "/players/add_traveler",
            json!({ "name": name, "traveler": traveler }),
        )
        .await;
    }
    kill(&app, "Dave").await;
    post_ok(
        &app,
        "/players/set_has_used_dead_vote",
        json!({ "name": "Dave", "has_used_dead_vote": true }),
    )
    .await;
    post_ok(&app, "/game/day/begin", json!({})).await;

    // Everyone may support an exile, even with the dead vote spent. It takes
    // half of all six players, not half of the living.
    let state = post_ok(&app, "/game/vote/start", json!({ "player_name": "Tess" })).await;
    assert_eq!(state["vote_in_progress"]["is_exile"], true);
    assert_eq!(state["exile_threshold"], 3);
    assert_eq!(state["eligible_voters"].as_array().unwrap().len(), 6);
    post_ok(
        &app,
        "/game/vote/voters",
        json!({ "voters": ["Alice", "Bob", "Dave"] }),
    )
    .await;
    let body = post_ok(&app, "/game/vote/confirm", json!({})).await;
    assert_eq!(body["outcome"], "exiled");
    assert_eq!(body["chopping_block"], json!(null));
    assert_eq!(body["nominations_today"], json!([]));
    assert_eq!(body["executed_today"], json!(null));
    assert_eq!(find_player(&body["players"], "Tess")["is_alive"], false);
    assert_eq!(body["deaths_to_announce"], json!(["Dave"]));

    // Falling short changes nothing, and can't be retried today.
    let gil = json!({ "player_name": "Gil", "voters": ["Alice"] });
    let body = post_ok(&app, "/game/nominations", gil.clone()).await;
    assert_eq!(body["outcome"], "exile_failed");
    assert_eq!(find_player(&body["players"], "Gil")["is_alive"], true);
    let (status, _) = post(&app, "/game/nominations", gil).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_day_can_end_without_an_execution() {
    let app = test_app();
    game_with_players(
        &app,
        &[("Alice", "Imp"), ("Bob", "Mayor"), ("Carol", "Empath")],
    )
    .await;
    post_ok(&app, "/game/day/begin", json!({})).await;
    let body = post_ok(&app, "/game/day/end", json!({})).await;
    assert_eq!(body["executed"], json!(null));
    assert_eq!(body["nominations_closed"], true);
    assert!(body["game_over_hint"].as_str().unwrap().contains("Mayor"));
    let (status, _) = post(&app, "/game/vote/start", json!({ "player_name": "Alice" })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Ending it again records nothing more.
    let version = get_ok(&app, "/game/history").await["version"].clone();
    post_ok(&app, "/game/day/end", json!({})).await;
    assert_eq!(get_ok(&app, "/game/history").await["version"], version);

    script_game(
        &app,
        "sects_and_violets",
        &[
            ("Vic", "Vortox"),
            ("Oz", "Oracle"),
            ("Sid", "Sage"),
            ("Kim", "Klutz"),
        ],
    )
    .await;
    post_ok(&app, "/game/day/begin", json!({})).await;
    let body = post_ok(&app, "/game/day/end", json!({})).await;
    assert!(body["game_over_hint"].as_str().unwrap().contains("Vortox"));
}

#[tokio::test]
async fn a_butcher_may_nominate_after_the_execution() {
    let app = test_app();
    script_game(
        &app,
        "sects_and_violets",
        &[
            ("Vic", "Vortox"),
            ("Oz", "Oracle"),
            ("Sid", "Sage"),
            ("Kim", "Klutz"),
        ],
    )
    .await;
    post_ok(
        &app,
        "/players/add_traveler",
        json!({ "name": "Bram", "traveler": "Butcher" }),
    )
    .await;
    post_ok(&app, "/game/day/begin", json!({})).await;
    post_ok(&app, "/game/chopping_block", json!({ "player_name": "Oz" })).await;
    let body = post_ok(&app, "/game/day/end", json!({})).await;
    assert_eq!(body["nominations_closed"], false);
    assert_eq!(body["eligible_nominators"], json!(["Bram"]));
    post_ok(
        &app,
        "/game/nominations",
        json!({ "player_name": "Sid", "nominator": "Bram", "voters": ["Bram", "Kim"] }),
    )
    .await;
    let body = post_ok(&app, "/game/day/end", json!({})).await;
    assert_eq!(body["executed"], "Sid");
    assert_eq!(body["nominations_closed"], true);
}

#[tokio::test]
async fn reminders_know_their_source_and_run_out() {
    let app = test_app();
    game_with_players(
        &app,
        &[
            ("Pat", "Poisoner"),
            ("Moe", "Monk"),
            ("Cara", "Chef"),
            ("Ivy", "Imp"),
        ],
    )
    .await;
    let add = |name: &str, effect: &str| json!({ "name": name, "status_effect": effect });
    let cara = post_ok(&app, "/players/add_status_effect", add("Cara", "Poisoned")).await;
    assert_eq!(
        cara["reminders"],
        json!([{ "name": "Poisoned", "source": "Pat", "expires": "dusk" }])
    );
    post_ok(&app, "/players/add_status_effect", add("Cara", "Safe")).await;
    post_ok(
        &app,
        "/players/add_status_effect",
        add("Cara", "Is the Drunk"),
    )
    .await;

    let effects = |state: &Value| find_player(&state["players"], "Cara")["status_effects"].clone();
    let state = post_ok(&app, "/game/day/begin", json!({})).await;
    assert_eq!(effects(&state), json!(["Poisoned", "Is the Drunk"]));
    let state = post_ok(&app, "/game/night/begin", json!({})).await;
    assert_eq!(effects(&state), json!(["Is the Drunk"]));

    // The removal is part of the nightfall event, so undoing it is one step.
    let history = get_ok(&app, "/game/history").await;
    let last = history["events"].as_array().unwrap().last().unwrap();
    assert_eq!(
        last["description"],
        "Night fell (cleared: Poisoned from Cara)"
    );
    let to_version = history["version"].as_i64().unwrap() - 1;
    let state = post_ok(&app, "/game/rewind", json!({ "to_version": to_version })).await;
    assert_eq!(effects(&state), json!(["Poisoned", "Is the Drunk"]));
}

#[tokio::test]
async fn a_reminder_ends_when_every_possible_source_says_so() {
    let app = test_app();
    post(
        &app,
        "/game/new",
        json!({ "script_name": "bad_moon_rising" }),
    )
    .await;
    add_player_with_role(&app, "Sal", "Sailor").await;
    add_player_with_role(&app, "Ina", "Innkeeper").await;
    let drunk = json!({ "name": "Sal", "status_effect": "Drunk" });
    let (_, sal) = post(&app, "/players/add_status_effect", drunk).await;
    let reminder = json!({ "name": "Drunk", "source": null, "expires": "dusk" });
    assert_eq!(sal["reminders"], json!([reminder]));
}

#[tokio::test]
async fn the_same_reminder_from_two_sources_stays_separate() {
    let app = test_app();
    script_game(
        &app,
        "bad_moon_rising",
        &[
            ("Sal", "Sailor"),
            ("Ina", "Innkeeper"),
            ("Fay", "Fool"),
            ("Zed", "Zombuul"),
        ],
    )
    .await;
    for source in ["Sal", "Ina"] {
        post_ok(
            &app,
            "/players/add_status_effect",
            json!({ "name": "Fay", "status_effect": "Drunk", "source": source }),
        )
        .await;
    }
    kill(&app, "Sal").await;
    let players = get_ok(&app, "/players/list").await;
    let fay = find_player(&players, "Fay");
    assert_eq!(fay["status_effects"], json!(["Drunk"]));
    assert_eq!(fay["reminders"].as_array().unwrap().len(), 1);
    assert_eq!(fay["reminders"][0]["source"], "Ina");

    // Overrides win, and removal without a source clears the lot.
    let fay = post_ok(
        &app,
        "/players/add_status_effect",
        json!({ "name": "Fay", "status_effect": "Drunk", "source": "Zed", "expires": "never" }),
    )
    .await;
    assert_eq!(fay["reminders"][1]["expires"], json!(null));
    let fay = post_ok(
        &app,
        "/players/remove_status_effect",
        json!({ "name": "Fay", "status_effect": "Drunk" }),
    )
    .await;
    assert_eq!(fay["reminders"], json!([]));
}

/// A double-tap must not record the same nomination twice.
#[tokio::test(flavor = "multi_thread")]
async fn simultaneous_nominations_record_once() {
    let app = test_app();
    game_with_players(&app, &[("Alice", "Imp"), ("Bob", "Chef")]).await;
    post_ok(&app, "/game/day/begin", json!({})).await;
    let tasks: Vec<_> = (0..16)
        .map(|_| {
            let app = app.clone();
            tokio::spawn(async move {
                let body = json!({ "player_name": "Alice", "voters": ["Bob"] });
                post(&app, "/game/nominations", body).await.0
            })
        })
        .collect();
    let mut accepted = 0;
    for task in tasks {
        accepted += (task.await.unwrap() == StatusCode::OK) as u32;
    }
    assert_eq!(accepted, 1);
}

/// Bad Moon Rising with one traveler, on day 1.
async fn traveler_game(app: &axum::Router, traveler: &str) {
    script_game(
        app,
        "bad_moon_rising",
        &[
            ("Zed", "Zombuul"),
            ("Fay", "Fool"),
            ("Sal", "Sailor"),
            ("Tia", "Tinker"),
            ("Cy", "Courtier"),
        ],
    )
    .await;
    post_ok(
        app,
        "/players/add_traveler",
        json!({ "name": "Trev", "traveler": traveler }),
    )
    .await;
}

#[tokio::test]
async fn a_voudon_hands_the_vote_to_the_dead() {
    let app = test_app();
    traveler_game(&app, "Voudon").await;
    kill(&app, "Tia").await;
    post_ok(
        &app,
        "/players/set_has_used_dead_vote",
        json!({ "name": "Tia", "has_used_dead_vote": true }),
    )
    .await;
    kill(&app, "Sal").await;
    let state = post_ok(&app, "/game/day/begin", json!({})).await;
    assert_eq!(state["eligible_voters"], json!(["Sal", "Tia", "Trev"]));
    assert_eq!(state["execution_threshold"], 1);
    assert_eq!(state["majority_required"], false);

    let (status, _) = post(
        &app,
        "/game/nominations",
        json!({ "player_name": "Zed", "voters": ["Fay"] }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let body = post_ok(
        &app,
        "/game/nominations",
        json!({ "player_name": "Zed", "voters": ["Sal"] }),
    )
    .await;
    assert_eq!(body["outcome"], "on_the_block");
    assert_eq!(
        find_player(&body["players"], "Sal")["has_used_dead_vote"],
        false
    );

    // Taking the ability away brings the usual rules back.
    let poison = json!({ "name": "Trev", "status_effect": "Poisoned" });
    post_ok(&app, "/players/add_status_effect", poison).await;
    let state = get_ok(&app, "/game/state").await;
    assert_eq!(state["execution_threshold"], 2);
    assert_eq!(state["majority_required"], true);
    assert_eq!(
        state["eligible_voters"],
        json!(["Zed", "Fay", "Sal", "Cy", "Trev"])
    );
    let sober = json!({ "name": "Trev", "status_effect": "Sober & Healthy" });
    post_ok(&app, "/players/add_status_effect", sober).await;
    let state = get_ok(&app, "/game/state").await;
    assert_eq!(state["execution_threshold"], 1);
}

#[tokio::test]
async fn a_bishop_leaves_nominating_to_the_storyteller() {
    let app = test_app();
    traveler_game(&app, "Bishop").await;
    post_ok(
        &app,
        "/players/set_alignment",
        json!({ "name": "Trev", "alignment": "good" }),
    )
    .await;
    let state = post_ok(&app, "/game/day/begin", json!({})).await;
    assert_eq!(state["eligible_nominators"], json!([]));
    assert!(state["storyteller_note"].as_str().unwrap().contains("evil"));

    let (status, _) = post(
        &app,
        "/game/nominations",
        json!({ "player_name": "Fay", "nominator": "Sal", "voters": [] }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // A good nominee doesn't meet the requirement; an evil one does.
    for (nominee, still_needed) in [("Fay", true), ("Zed", false)] {
        let body = post_ok(
            &app,
            "/game/nominations",
            json!({ "player_name": nominee, "voters": [] }),
        )
        .await;
        assert_eq!(body["storyteller_note"].is_string(), still_needed);
    }
    // Anyone may still call for the Bishop's own exile.
    post_ok(
        &app,
        "/game/vote/start",
        json!({ "player_name": "Trev", "nominator": "Sal" }),
    )
    .await;
}

#[tokio::test]
async fn a_judge_can_force_a_result_once() {
    let app = test_app();
    traveler_game(&app, "Judge").await;
    let state = post_ok(&app, "/game/day/begin", json!({})).await;
    assert_eq!(state["judge_available"], true);

    let own = json!({ "player_name": "Fay", "nominator": "Trev", "voters": [], "judge": "pass" });
    let (status, _) = post(&app, "/game/nominations", own).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Too few votes, but the Judge pushes it through via the live tally.
    post_ok(
        &app,
        "/game/vote/start",
        json!({ "player_name": "Fay", "nominator": "Sal" }),
    )
    .await;
    let version = get_ok(&app, "/game/history").await["version"].clone();
    let body = post_ok(&app, "/game/vote/confirm", json!({ "judge": "pass" })).await;
    assert_eq!(body["outcome"], "on_the_block");
    assert_eq!(body["judge_available"], false);
    assert_eq!(body["nominations_closed"], true);
    let next = json!({ "player_name": "Sal", "voters": ["Fay", "Tia", "Cy", "Zed"] });
    let (status, detail) = post(&app, "/game/nominations", next.clone()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(detail["detail"].as_str().unwrap().contains("Judge"));
    // The storyteller can still overrule it by hand.
    let by_hand = json!({ "player_name": "Tia", "votes": 3 });
    let state = post_ok(&app, "/game/chopping_block", by_hand).await;
    assert_eq!(state["nominations_closed"], false);
    let by_hand = json!({ "player_name": "Fay", "votes": 0 });
    post_ok(&app, "/game/chopping_block", by_hand).await;
    let body = post_ok(&app, "/game/day/end", json!({})).await;
    assert_eq!(body["executed"], "Fay");

    // Take it back: forcing a fail instead leaves the day open.
    post_ok(&app, "/game/rewind", json!({ "to_version": version })).await;
    let body = post_ok(
        &app,
        "/game/nominations",
        json!({ "player_name": "Fay", "voters": ["Sal", "Tia", "Cy"], "judge": "fail" }),
    )
    .await;
    assert_eq!(body["outcome"], "block_unchanged");
    assert_eq!(body["chopping_block"], json!(null));
    let body = post_ok(&app, "/game/nominations", next).await;
    assert_eq!(body["outcome"], "on_the_block");
    let (status, _) = post(
        &app,
        "/game/nominations",
        json!({ "player_name": "Tia", "voters": [], "judge": "fail" }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "the ability is spent");
}

#[tokio::test]
async fn reminders_can_last_several_days() {
    let app = test_app();
    traveler_game(&app, "Matron").await;
    post_ok(&app, "/characters/add", json!({ "name": "Minstrel" })).await;
    post_ok(&app, "/players/add", json!({ "name": "Min" })).await;
    // The Courtier picks on the first night; the Minstrel triggers on day 1.
    let drunk = json!({ "name": "Fay", "status_effect": "Drunk 1" });
    post_ok(&app, "/players/add_status_effect", drunk).await;
    post_ok(&app, "/game/day/begin", json!({})).await;
    let everyone = json!({ "name": "Min", "status_effect": "Everyone Is Drunk" });
    post_ok(&app, "/players/add_status_effect", everyone).await;

    for (fay, min) in [
        (json!(["Drunk 2"]), json!(["Everyone Is Drunk Until Dusk"])),
        (json!(["Drunk 3"]), json!([])),
        (json!([]), json!([])),
    ] {
        let state = post_ok(&app, "/game/night/begin", json!({})).await;
        assert_eq!(find_player(&state["players"], "Fay")["status_effects"], fay);
        assert_eq!(find_player(&state["players"], "Min")["status_effects"], min);
        post_ok(&app, "/game/day/begin", json!({})).await;
    }
    // An expiry chosen by hand ends the reminder instead of moving it on.
    post_ok(&app, "/game/night/begin", json!({})).await;
    let short = json!({ "name": "Fay", "status_effect": "Drunk 1", "expires": "dawn" });
    post_ok(&app, "/players/add_status_effect", short).await;
    let state = post_ok(&app, "/game/day/begin", json!({})).await;
    assert_eq!(
        find_player(&state["players"], "Fay")["status_effects"],
        json!([])
    );

    let (_, journal) = get_text(&app, "/game/journal").await;
    assert!(
        journal.contains("- Fay: Drunk 1 became Drunk 2"),
        "{journal}"
    );
    assert!(journal.contains("- Fay lost Drunk 3"), "{journal}");
}

// --- For running a game from one screen ---

const DEAL: [&str; 5] = ["Alice", "Bob", "Carol", "Dan", "Erin"];

#[tokio::test]
async fn a_whole_table_is_dealt_at_once() {
    let app = test_app();
    let request = json!({
        "script_name": "trouble_brewing",
        "players": DEAL,
        "characters": ["Imp", "Baron", "Drunk", "Empath", "Monk"],
        "believes": { "Drunk": "Chef" },
        "bluffs": ["Soldier", "Mayor", "Slayer"],
    });
    let state = post_ok(&app, "/game/deal", request.clone()).await;
    let players = state["players"].as_array().unwrap();
    let names: Vec<_> = players.iter().map(|p| p["name"].clone()).collect();
    assert_eq!(names, DEAL);
    let mut held: Vec<_> = players
        .iter()
        .map(|p| p["character"]["name"].as_str().unwrap())
        .collect();
    held.sort();
    assert_eq!(held, ["Baron", "Chef", "Empath", "Imp", "Monk"]);
    let drunk = players.iter().find(|p| p["true_character"] == "Drunk");
    let drunk = drunk.expect("one is the Drunk");
    assert_eq!(drunk["character"]["name"], "Chef");
    assert_eq!(drunk["character"]["alignment"], "good");
    assert_eq!(state["included_roles"], json!([]));
    assert_eq!(state["demon_bluffs"].as_array().unwrap().len(), 3);

    // Nothing starts unless all of it is right.
    let game = state["game_id"].clone();
    for (key, wrong, status) in [
        ("believes", json!({}), StatusCode::BAD_REQUEST),
        (
            "believes",
            json!({ "Drunk": "Drunk" }),
            StatusCode::BAD_REQUEST,
        ),
        ("characters", json!(["Imp"]), StatusCode::BAD_REQUEST),
        (
            "characters",
            json!(["Imp", "Baron", "Drunk", "Empath", "Clown"]),
            StatusCode::NOT_FOUND,
        ),
        (
            "players",
            json!(["Alice", "Alice", "Carol", "Dan", "Erin"]),
            StatusCode::CONFLICT,
        ),
        ("bluffs", json!(["Nobody"]), StatusCode::NOT_FOUND),
        ("script_name", json!("nonsense"), StatusCode::NOT_FOUND),
    ] {
        let mut request = request.clone();
        request[key] = wrong;
        let (got, body) = post(&app, "/game/deal", request).await;
        assert_eq!(got, status, "{key}: {body}");
    }
    assert_eq!(get_ok(&app, "/game/state").await["game_id"], game);
}

/// Seven players on day 1, where four votes are needed.
async fn a_day_of_seven(app: &Router) {
    let players = [
        ("Alice", "Imp"),
        ("Bob", "Poisoner"),
        ("Carol", "Saint"),
        ("Dan", "Chef"),
        ("Erin", "Empath"),
        ("Finn", "Monk"),
        ("Gus", "Soldier"),
        ("Hal", "Virgin"),
    ];
    game_with_players(app, &players).await;
    post_ok(
        app,
        "/players/set_alive",
        json!({ "name": "Hal", "is_alive": false }),
    )
    .await;
    post_ok(app, "/game/day/begin", json!({})).await;
}

#[tokio::test]
async fn a_miscounted_vote_can_be_corrected() {
    let app = test_app();
    a_day_of_seven(&app).await;
    let nominate = |name: &str, voters: Value| json!({ "player_name": name, "voters": voters });
    let four = json!(["Alice", "Bob", "Carol", "Hal"]);
    post_ok(&app, "/game/nominations", nominate("Dan", four.clone())).await;
    let five = json!(["Alice", "Bob", "Carol", "Erin", "Finn"]);
    let state = post_ok(&app, "/game/nominations", nominate("Erin", five)).await;
    assert_eq!(state["chopping_block"]["player_name"], "Erin");
    assert_eq!(state["nominations_today"][0]["threshold"], 4);
    assert_eq!(
        find_player(&state["players"], "Hal")["has_used_dead_vote"],
        true
    );

    // Finn's hand was never up, which leaves a tie.
    let correct = "/game/nominations/correct";
    let tied = json!(["Alice", "Bob", "Carol", "Erin"]);
    let state = post_ok(&app, correct, nominate("Erin", tied)).await;
    assert_eq!(state["outcome"], "tie_block_emptied");
    assert_eq!(state["chopping_block"], json!(null));
    assert_eq!(state["tied_votes"], 4);

    // Neither was Hal's, who gets the dead vote back. Erin now stands alone.
    let three = json!(["Alice", "Bob", "Carol"]);
    let state = post_ok(&app, correct, nominate("Dan", three)).await;
    assert_eq!(state["outcome"], "block_unchanged");
    assert_eq!(state["chopping_block"]["player_name"], "Erin");
    assert_eq!(state["chopping_block"]["votes"], 4);
    assert_eq!(state["tied_votes"], json!(null));
    assert_eq!(
        find_player(&state["players"], "Hal")["has_used_dead_vote"],
        false
    );

    let (status, _) = post(&app, correct, nominate("Gus", json!([]))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // It is one event, so one undo.
    let state = post_ok(&app, "/game/undo", json!({})).await;
    assert_eq!(state["tied_votes"], 4);

    post_ok(&app, "/game/day/end", json!({})).await;
    let (status, body) = post(&app, correct, nominate("Dan", four)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "nominations_closed");
}

#[tokio::test]
async fn a_correction_counts_who_was_alive_then() {
    let app = test_app();
    a_day_of_seven(&app).await;
    let nomination = json!({ "player_name": "Dan", "voters": ["Alice", "Bob", "Carol", "Erin"] });
    post_ok(&app, "/game/nominations", nomination).await;
    // The threshold falls with this death, and Finn could still vote before.
    let died = json!({ "name": "Finn", "is_alive": false });
    post_ok(&app, "/players/set_alive", died).await;
    let correction = json!({ "player_name": "Dan", "voters": ["Alice", "Bob", "Finn"] });
    let state = post_ok(&app, "/game/nominations/correct", correction).await;
    assert_eq!(state["chopping_block"], json!(null));
    assert_eq!(
        find_player(&state["players"], "Finn")["has_used_dead_vote"],
        false
    );
}

#[tokio::test]
async fn the_storyteller_can_overrule_the_block() {
    let app = test_app();
    a_day_of_seven(&app).await;
    let votes = json!({ "player_name": "Dan", "voters": ["Alice", "Bob", "Carol", "Erin"] });
    post_ok(&app, "/game/nominations", votes).await;
    let state = post_ok(&app, "/game/day/end?nobody=true", json!({})).await;
    assert_eq!(state["executed"], json!(null));
    assert_eq!(state["nominations_closed"], true);
    assert_eq!(find_player(&state["players"], "Dan")["is_alive"], true);

    post_ok(&app, "/game/undo", json!({})).await;
    let (status, _) = post(&app, "/game/day/end?nobody=true&player=Dan", json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = post(&app, "/game/day/end?player=Zed", json!({})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let state = post_ok(&app, "/game/day/end?player=Carol", json!({})).await;
    assert_eq!(state["executed"], "Carol");
    // Asking again is safe, but the day only ends once.
    let again = post_ok(&app, "/game/day/end?player=Carol", json!({})).await;
    assert_eq!(again["version"], state["version"]);
    let (status, _) = post(&app, "/game/day/end?player=Dan", json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Carol is the Saint.
    assert_eq!(state["game_over"]["winner"], "evil");
    assert_eq!(state["game_over"]["why"], "The Saint was executed.");
    assert!(state["game_over_hint"].as_str().unwrap().contains("Saint"));
}

#[tokio::test]
async fn a_poisoned_saint_can_be_executed() {
    let app = test_app();
    a_day_of_seven(&app).await;
    let poisoned = json!({ "name": "Carol", "status_effect": "Poisoned" });
    post_ok(&app, "/players/add_status_effect", poisoned).await;
    let state = post_ok(&app, "/game/day/end?player=Carol", json!({})).await;
    assert_eq!(state["game_over"], json!(null));
}

#[tokio::test]
async fn characters_are_shown_one_by_one_after_the_game() {
    let app = test_app();
    a_day_of_seven(&app).await;
    let (status, _) = post(&app, "/game/reveal", json!({ "players": ["Alice"] })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    post_ok(&app, "/game/end", json!({ "winner": "good" })).await;
    let state = post_ok(&app, "/game/reveal", json!({ "players": ["Alice"] })).await;
    assert_eq!(state["revealed_players"], json!(["Alice"]));
    let (status, _) = post(&app, "/game/reveal", json!({ "players": ["Zed"] })).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // The wrong team was announced.
    let state = post_ok(
        &app,
        "/game/end",
        json!({ "winner": "evil", "change": true }),
    )
    .await;
    assert_eq!(state["winner"], "evil");
    assert_eq!(state["revealed_players"], json!(["Alice"]));
    let (_, journal) = get_text(&app, "/game/journal").await;
    assert!(journal.ends_with("**Evil wins!**\n"), "{journal}");
    assert!(!journal.contains("Good wins"), "{journal}");
}

#[tokio::test]
async fn history_says_which_day_or_night() {
    let app = test_app();
    a_day_of_seven(&app).await;
    post_ok(&app, "/game/night/begin", json!({})).await;
    let history = get_ok(&app, "/game/history").await;
    let when: Vec<_> = history["events"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .take(3)
        .map(|e| (e["phase"].clone(), e["number"].clone()))
        .collect();
    assert_eq!(
        when,
        [
            (json!("night"), json!(2)),
            (json!("day"), json!(1)),
            (json!("night"), json!(1)),
        ]
    );
}

/// Who the server says has won, and why.
async fn why(app: &Router) -> (Value, Value) {
    let over = get_ok(app, "/game/state").await["game_over"].clone();
    (over["winner"].clone(), over["why"].clone())
}

#[tokio::test]
async fn a_nominator_may_die_while_hands_are_counted() {
    let app = test_app();
    a_day_of_seven(&app).await;
    let start = json!({ "player_name": "Dan", "nominator": "Erin" });
    post_ok(&app, "/game/vote/start", start).await;
    let cursed = json!({ "name": "Erin", "is_alive": false });
    post_ok(&app, "/players/set_alive", cursed).await;
    let voters = json!({ "voters": ["Alice", "Bob", "Carol"] });
    post_ok(&app, "/game/vote/confirm", voters).await;
    let state = get_ok(&app, "/game/state").await;
    assert_eq!(state["nominations_today"][0]["nominator"], "Erin");

    // Once each, even so, and the dead can't start one.
    let again = json!({ "player_name": "Finn", "nominator": "Erin" });
    let (status, _) = post(&app, "/game/vote/start", again).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_dead_saint_and_a_poisoned_vortox_lose_nothing() {
    let app = test_app();
    a_day_of_seven(&app).await;
    let dead = json!({ "name": "Carol", "is_alive": false });
    post_ok(&app, "/players/set_alive", dead).await;
    post_ok(&app, "/game/day/end?player=Carol", json!({})).await;
    assert_eq!(why(&app).await.0, json!(null));

    let app = test_app();
    let town = [
        ("Vic", "Vortox"),
        ("Oz", "Oracle"),
        ("Sid", "Sage"),
        ("Kim", "Klutz"),
    ];
    script_game(&app, "sects_and_violets", &town).await;
    let poisoned = json!({ "name": "Vic", "status_effect": "Poisoned" });
    post_ok(&app, "/players/add_status_effect", poisoned).await;
    post_ok(&app, "/game/day/begin", json!({})).await;
    post_ok(&app, "/game/day/end?nobody=true", json!({})).await;
    assert_eq!(why(&app).await.0, json!(null));
}

#[tokio::test]
async fn an_evil_twin_keeps_good_from_winning() {
    let town = [
        ("Vic", "Vortox"),
        ("Eve", "Evil Twin"),
        ("Oz", "Oracle"),
        ("Sid", "Sage"),
        ("Kim", "Klutz"),
    ];
    let twin = json!({ "name": "Oz", "status_effect": "Twin", "source": "Eve" });
    let app = test_app();
    script_game(&app, "sects_and_violets", &town).await;
    post_ok(&app, "/players/add_status_effect", twin.clone()).await;
    post_ok(&app, "/game/day/begin", json!({})).await;
    post_ok(&app, "/game/day/end?player=Vic", json!({})).await;
    assert_eq!(why(&app).await.0, json!(null), "both twins live");
    post_ok(&app, "/game/night/begin", json!({})).await;
    post_ok(&app, "/game/day/begin", json!({})).await;
    post_ok(&app, "/game/day/end?player=Eve", json!({})).await;
    assert_eq!(why(&app).await.0, "good");

    let app = test_app();
    script_game(&app, "sects_and_violets", &town).await;
    post_ok(&app, "/players/add_status_effect", twin).await;
    post_ok(&app, "/game/day/begin", json!({})).await;
    post_ok(&app, "/game/day/end?player=Oz", json!({})).await;
    let twin = json!("The good twin was executed.");
    assert_eq!(why(&app).await, (json!("evil"), twin));
}

#[tokio::test]
async fn a_mastermind_adds_a_day() {
    let town = [
        ("Zoe", "Pukka"),
        ("Max", "Mastermind"),
        ("Gil", "Gambler"),
        ("Fay", "Fool"),
        ("Ida", "Innkeeper"),
    ];
    for (last, winner) in [
        ("player=Gil", "evil"),
        ("player=Max", "good"),
        ("nobody=true", "good"),
    ] {
        let app = test_app();
        script_game(&app, "bad_moon_rising", &town).await;
        post_ok(&app, "/game/day/begin", json!({})).await;
        post_ok(&app, "/game/day/end?player=Zoe", json!({})).await;
        assert_eq!(why(&app).await.0, json!(null), "one more day");
        post_ok(&app, "/game/night/begin", json!({})).await;
        post_ok(&app, "/game/day/begin", json!({})).await;
        assert_eq!(why(&app).await.0, json!(null));
        post_ok(&app, &format!("/game/day/end?{last}"), json!({})).await;
        assert_eq!(why(&app).await.0, winner, "{last}");
    }
}
