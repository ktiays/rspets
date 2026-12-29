use super::DbStore;
use crate::http_server::{AutoBattleStopReason, BattleError, GachaError, PetActionError};
use chrono::{Duration, Utc};
use rusqlite::params;
use serde_json::json;
use tempfile::TempDir;

fn test_store() -> (TempDir, DbStore) {
    let dir = tempfile::tempdir().expect("failed to create tempdir");
    let store = DbStore::new_in_dir(dir.path().to_path_buf());
    (dir, store)
}

#[test]
fn legacy_species_mapping_covers_historical_catalog() {
    for (species, expected_template_id) in [
        ("bat", "flying_001"),
        ("bear", "ground_002"),
        ("butterfly", "flying_001"),
        ("cat", "fire_001"),
        ("deer", "grass_001"),
        ("dolphin", "water_001"),
        ("dragon", "flying_002"),
        ("eagle", "electric_005"),
        ("fish", "water_001"),
        ("fox", "electric_002"),
        ("hamster", "electric_001"),
        ("hawk", "electric_005"),
        ("hummingbird", "flying_001"),
        ("lion", "fire_005"),
        ("magpie", "flying_001"),
        ("owl", "flying_001"),
        ("panda", "ground_002"),
        ("parrot", "flying_001"),
        ("phoenix", "fire_007"),
        ("rabbit", "grass_001"),
        ("raven", "flying_001"),
        ("squirrel", "electric_001"),
        ("swan", "flying_001"),
        ("tiger", "fire_005"),
        ("turtle", "water_003"),
        ("unicorn", "flying_002"),
        ("wolf", "ice_002"),
    ] {
        assert_eq!(
            super::data::legacy_species_to_template_id(species),
            expected_template_id,
            "unexpected template for legacy species {species}"
        );
    }
}

#[tokio::test]
async fn init_migrates_historical_species_from_json_to_templates() {
    let (dir, store) = test_store();
    std::fs::write(
        dir.path().join("pets.json"),
        serde_json::to_vec(&json!([
            legacy_pet_json("legacy-dragon", "Drake", "dragon"),
            legacy_pet_json("legacy-fox", "Volt", "fox"),
            legacy_pet_json("legacy-turtle", "Shell", "turtle")
        ]))
        .expect("legacy fixture should serialize"),
    )
    .expect("legacy pets.json fixture should be writable");

    store
        .init()
        .await
        .expect("database initialization should migrate legacy JSON");

    let conn = store.conn.lock().await;
    for (pet_id, expected_template_id) in [
        ("legacy-dragon", "flying_002"),
        ("legacy-fox", "electric_002"),
        ("legacy-turtle", "water_003"),
    ] {
        let actual_template_id: String = conn
            .query_row(
                "SELECT species_template_id FROM pets WHERE id = ?1",
                [pet_id],
                |row| row.get(0),
            )
            .expect("migrated pet should exist");
        assert_eq!(actual_template_id, expected_template_id);
    }
    drop(conn);

    let listed_pets = store.list_pets(true).await;
    assert_eq!(
        listed_pets.len(),
        3,
        "migrated legacy pets should be available through the full pet list"
    );

    assert!(
        !dir.path().join("pets.json").exists(),
        "legacy JSON should be renamed after migration"
    );
    assert!(
        dir.path().join("pets.json.migrated").exists(),
        "renamed legacy JSON should be kept as migration backup"
    );
}

#[tokio::test]
async fn init_rebuilds_empty_database_from_migrated_json_backup() {
    let (dir, store) = test_store();
    std::fs::write(
        dir.path().join("pets.json.migrated"),
        serde_json::to_vec(&json!([
            legacy_pet_json("legacy-phoenix", "Flare", "phoenix"),
            legacy_pet_json("legacy-wolf", "Frost", "wolf")
        ]))
        .expect("legacy backup fixture should serialize"),
    )
    .expect("legacy backup fixture should be writable");

    store
        .init()
        .await
        .expect("database initialization should rebuild from migrated JSON backup");

    let listed_pets = store.list_pets(true).await;
    assert_eq!(
        listed_pets.len(),
        2,
        "empty database should be rebuildable from pets.json.migrated"
    );

    let conn = store.conn.lock().await;
    for (pet_id, expected_template_id) in
        [("legacy-phoenix", "fire_007"), ("legacy-wolf", "ice_002")]
    {
        let actual_template_id: String = conn
            .query_row(
                "SELECT species_template_id FROM pets WHERE id = ?1",
                [pet_id],
                |row| row.get(0),
            )
            .expect("rebuilt pet should exist");
        assert_eq!(actual_template_id, expected_template_id);
    }
}

fn legacy_pet_json(id: &str, name: &str, species: &str) -> serde_json::Value {
    json!({
        "id": id,
        "name": name,
        "species": species,
        "adopted_at": "2026-04-24T00:00:00Z",
        "hunger": 80,
        "happiness": 80,
        "energy": 80,
        "health": 100,
        "cleanliness": 100,
        "level": 1,
        "experience": 0,
        "last_interacted_at": null
    })
}

#[tokio::test]
async fn init_creates_combat_schema_and_seeds_species_templates() {
    let (_dir, store) = test_store();
    store
        .init()
        .await
        .expect("database initialization should succeed");

    let conn = store.conn.lock().await;
    let template_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM species_templates", [], |row| {
            row.get(0)
        })
        .expect("species_templates table should exist");
    assert!(template_count >= 8, "expected starter template seed data");

    let ember_cat_name: String = conn
        .query_row(
            "SELECT name FROM species_templates WHERE id = 'fire_001'",
            [],
            |row| row.get(0),
        )
        .expect("starter fire template should be seeded");
    assert_eq!(ember_cat_name, "Ember Cat");

    let mut stmt = conn
        .prepare("PRAGMA table_info(pets)")
        .expect("PRAGMA table_info should be readable");
    let columns = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .expect("table info query should succeed")
        .collect::<Result<Vec<_>, _>>()
        .expect("column names should decode");

    for column in [
        "species_template_id",
        "element",
        "rarity",
        "iv_hp",
        "ev_speed",
        "daily_exp_gained",
        "last_train_at",
        "last_gacha_at",
    ] {
        assert!(
            columns.iter().any(|existing| existing == column),
            "missing migrated column {column}"
        );
    }

    let skill_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM skills", [], |row| row.get(0))
        .expect("skills table should be seeded");
    assert!(skill_count >= 8, "expected seeded starter skills");

    let fire_skill_pool: String = conn
        .query_row(
            "SELECT skill_pool FROM species_templates WHERE id = 'fire_001'",
            [],
            |row| row.get(0),
        )
        .expect("fire_001 should have a serialized skill pool");
    assert_ne!(fire_skill_pool, "[]");
}

#[tokio::test]
async fn create_pet_from_template_auto_learns_and_equips_initial_skills() {
    let (_dir, store) = test_store();
    store
        .init()
        .await
        .expect("database initialization should succeed");
    let user = store.create_user("Alice".to_string()).await;
    let pet = store
        .create_pet_from_template("Blaze".to_string(), "fire_001", &user.id)
        .await
        .expect("template-backed pet should be created");

    let conn = store.conn.lock().await;
    let learned_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM pet_skills WHERE pet_id = ?1",
            [&pet.id],
            |row| row.get(0),
        )
        .expect("pet_skills rows should be created for new pets");
    assert!(
        learned_count >= 1,
        "new pets should automatically learn level-appropriate starter skills"
    );

    let equipped_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM pet_skills WHERE pet_id = ?1 AND is_equipped = 1",
            [&pet.id],
            |row| row.get(0),
        )
        .expect("new pets should have starter equipment");
    assert!(
        (1..=4).contains(&equipped_count),
        "equipped skills must stay within the four-slot battle limit"
    );
}

#[tokio::test]
async fn first_gacha_is_free_and_follow_up_roll_hits_cooldown() {
    let (_dir, store) = test_store();
    store
        .init()
        .await
        .expect("database initialization should succeed");
    let user = store.create_user("Alice".to_string()).await;

    let first = store
        .gacha_pet(&user.id)
        .await
        .expect("first roll should use the starter draw");

    assert!(first.pet.is_some(), "first roll should grant a pet");
    assert_eq!(first.remaining_coins, 0);

    let resources = store
        .get_user_resource(&user.id)
        .await
        .expect("starter roll should create resource state");
    assert!(resources.starter_gacha_claimed);

    let second = store.gacha_pet(&user.id).await.expect_err(
        "a second immediate roll should fail because cooldown is enforced at user level",
    );
    assert!(matches!(second, GachaError::CooldownActive { .. }));
}

#[tokio::test]
async fn train_pet_enforces_cooldown_and_daily_experience_cap() {
    let (_dir, store) = test_store();
    store
        .init()
        .await
        .expect("database initialization should succeed");
    let user = store.create_user("Alice".to_string()).await;
    let pet = store
        .create_pet_from_template("Quarry".to_string(), "ground_002", &user.id)
        .await
        .expect("test fixture pet should be created");

    let first = store
        .train_pet(&pet.id)
        .await
        .expect("the initial training action should succeed");
    assert_eq!(first.pet.daily_exp_gained, 20);
    assert_eq!(first.pet.experience, 20);

    let blocked = store
        .train_pet(&pet.id)
        .await
        .expect_err("a second immediate training action should hit the per-action cooldown");
    assert!(matches!(blocked, PetActionError::GlobalCooldown { .. }));

    let reset_time = (Utc::now() - Duration::minutes(11)).to_rfc3339();
    let conn = store.conn.lock().await;
    conn.execute(
        "
        UPDATE pets
        SET last_train_at = ?1,
            last_interacted_at = ?1,
            daily_exp_gained = 295
        WHERE id = ?2
        ",
        params![reset_time, pet.id],
    )
    .expect("test setup should update the pet cooldown state");
    drop(conn);

    let capped = store
        .train_pet(&pet.id)
        .await
        .expect("training after the cooldown should still succeed");
    assert_eq!(capped.pet.daily_exp_gained, 300);
    assert_eq!(capped.pet.experience, 25);
}

#[tokio::test]
async fn create_battle_initializes_state_with_equipped_skills() {
    let (_dir, store) = test_store();
    store
        .init()
        .await
        .expect("database initialization should succeed");
    let challenger_owner = store.create_user("Alice".to_string()).await;
    let defender_owner = store.create_user("Bob".to_string()).await;

    let challenger = store
        .create_pet_from_template("Quarry".to_string(), "ground_002", &challenger_owner.id)
        .await
        .expect("challenger pet should be created");
    let defender = store
        .create_pet_from_template("Spark".to_string(), "electric_001", &defender_owner.id)
        .await
        .expect("defender pet should be created");

    let battle = store
        .create_battle(&challenger.id, &defender.id)
        .await
        .expect("battle creation should succeed for valid pets");

    assert_eq!(battle.state.turn, 1);
    assert!(!battle.state.challenger.equipped_skills.is_empty());
    assert!(!battle.state.defender.equipped_skills.is_empty());
    assert_eq!(
        battle.state.challenger.current_hp, battle.state.challenger.max_hp,
        "new battles should begin at full battle HP"
    );
    assert!(!battle.state.is_finished);
    assert!(battle.battle.ended_at.is_none());
}

#[tokio::test]
async fn resolve_battle_turn_finishes_super_effective_knockout_and_grants_rewards() {
    let (_dir, store) = test_store();
    store
        .init()
        .await
        .expect("database initialization should succeed");
    let challenger_owner = store.create_user("Alice".to_string()).await;
    let defender_owner = store.create_user("Bob".to_string()).await;

    let challenger = store
        .create_pet_from_template("Quarry".to_string(), "ground_002", &challenger_owner.id)
        .await
        .expect("challenger pet should be created");
    let defender = store
        .create_pet_from_template("Spark".to_string(), "electric_001", &defender_owner.id)
        .await
        .expect("defender pet should be created");

    let conn = store.conn.lock().await;
    conn.execute("UPDATE pets SET level = 16 WHERE id = ?1", [&challenger.id])
        .expect("challenger level should be adjusted for the knockout scenario");
    conn.execute("UPDATE pets SET level = 1 WHERE id = ?1", [&defender.id])
        .expect("defender level should be adjusted for the knockout scenario");
    drop(conn);

    let battle = store
        .create_battle(&challenger.id, &defender.id)
        .await
        .expect("battle creation should succeed for valid pets");

    let resolved = store
        .resolve_battle_turn(
            &battle.battle.id,
            "ground_quake_claw",
            "electric_shock_bite",
        )
        .await
        .expect("the turn should resolve successfully");

    assert!(resolved.state.is_finished);
    assert_eq!(
        resolved.state.winner_pet_id.as_deref(),
        Some(challenger.id.as_str())
    );
    assert_eq!(
        resolved.battle.winner_pet_id.as_deref(),
        Some(challenger.id.as_str())
    );
    assert!(resolved.battle.ended_at.is_some());
    assert_eq!(resolved.state.defender.current_hp, 0);

    let winner_resources = store
        .get_user_resource(&challenger_owner.id)
        .await
        .expect("winner should have a resource row");
    assert_eq!(winner_resources.pet_coins, 5);

    let loser_resources = store
        .get_user_resource(&defender_owner.id)
        .await
        .expect("loser should have a resource row");
    assert_eq!(loser_resources.pet_coins, 1);

    let winner_pet = store
        .get_pet(&challenger.id)
        .await
        .expect("winner pet should still exist");
    assert!(winner_pet.daily_exp_gained >= 1);
    assert!(winner_pet.last_battle_at.is_some());
}

/// Creates two owned level-1 pets where the ground pet reliably beats the electric pet.
async fn ground_vs_electric(store: &DbStore) -> (crate::http_server::Pet, crate::http_server::Pet) {
    let challenger_owner = store.create_user("Alice".to_string()).await;
    let defender_owner = store.create_user("Bob".to_string()).await;
    let challenger = store
        .create_pet_from_template("Quarry".to_string(), "ground_002", &challenger_owner.id)
        .await
        .expect("challenger pet should be created");
    let defender = store
        .create_pet_from_template("Spark".to_string(), "electric_001", &defender_owner.id)
        .await
        .expect("defender pet should be created");
    (challenger, defender)
}

async fn clear_battle_cooldowns(store: &DbStore) {
    let conn = store.conn.lock().await;
    conn.execute("UPDATE pets SET last_battle_at = NULL", [])
        .expect("battle cooldowns should be cleared");
}

#[tokio::test]
async fn auto_battle_plays_to_a_winner_and_grants_rewards() {
    let (_dir, store) = test_store();
    store
        .init()
        .await
        .expect("database initialization should succeed");
    let (challenger, defender) = ground_vs_electric(&store).await;
    let battle = store
        .create_battle(&challenger.id, &defender.id)
        .await
        .expect("battle creation should succeed");

    let result = store
        .auto_resolve_battle(&battle.battle.id, 200)
        .await
        .expect("auto battle should resolve");

    assert_eq!(result.stop_reason, AutoBattleStopReason::Finished);
    assert!(result.view.state.is_finished);
    assert_eq!(
        result.view.state.winner_pet_id.as_deref(),
        Some(challenger.id.as_str()),
        "ground beats electric, and electric attacks cannot hurt a ground pet"
    );
    assert_eq!(result.turns_played as usize, result.view.state.turns.len());
    assert!(result.view.battle.ended_at.is_some());

    let stored = store
        .get_battle(&battle.battle.id)
        .await
        .expect("finished battle should be persisted");
    assert!(stored.state.is_finished);
    assert_eq!(
        stored.battle.winner_pet_id,
        result.view.battle.winner_pet_id
    );

    let winner_owner = challenger.owner_id.as_deref().unwrap();
    let loser_owner = defender.owner_id.as_deref().unwrap();
    assert_eq!(
        store
            .get_user_resource(winner_owner)
            .await
            .unwrap()
            .pet_coins,
        5
    );
    assert_eq!(
        store
            .get_user_resource(loser_owner)
            .await
            .unwrap()
            .pet_coins,
        1
    );

    let again = store
        .auto_resolve_battle(&battle.battle.id, 200)
        .await
        .expect_err("a finished battle cannot be auto-played again");
    assert_eq!(again, BattleError::BattleFinished);
}

#[tokio::test]
async fn auto_battle_respects_the_turn_limit_and_can_be_resumed() {
    let (_dir, store) = test_store();
    store
        .init()
        .await
        .expect("database initialization should succeed");
    // Level 1 Pebblelings have 12 HP and cannot deal more than 8 damage per hit,
    // so no battle between them can end after a single turn.
    let alice = store.create_user("Alice".to_string()).await;
    let bob = store.create_user("Bob".to_string()).await;
    let challenger = store
        .create_pet_from_template("Pebble".to_string(), "normal_001", &alice.id)
        .await
        .expect("challenger pet should be created");
    let defender = store
        .create_pet_from_template("Stone".to_string(), "normal_001", &bob.id)
        .await
        .expect("defender pet should be created");
    let battle = store
        .create_battle(&challenger.id, &defender.id)
        .await
        .expect("battle creation should succeed");

    let first = store
        .auto_resolve_battle(&battle.battle.id, 1)
        .await
        .expect("one turn should resolve");
    assert_eq!(first.turns_played, 1);
    assert_eq!(first.stop_reason, AutoBattleStopReason::TurnLimit);
    assert!(!first.view.state.is_finished);
    assert!(first.view.battle.winner_pet_id.is_none());

    let resumed = store
        .auto_resolve_battle(&battle.battle.id, 200)
        .await
        .expect("the battle should resume from the persisted state");
    assert_eq!(resumed.stop_reason, AutoBattleStopReason::Finished);
    assert_eq!(
        resumed.view.state.turns.len() as i32,
        first.turns_played + resumed.turns_played,
        "resumed play must continue the same turn log"
    );
}

#[tokio::test]
async fn auto_battle_reports_missing_battles() {
    let (_dir, store) = test_store();
    store
        .init()
        .await
        .expect("database initialization should succeed");

    let error = store
        .auto_resolve_battle("missing", 10)
        .await
        .expect_err("unknown battles should be rejected");
    assert_eq!(error, BattleError::BattleNotFound);
}

#[tokio::test]
async fn battle_history_and_leaderboard_reflect_finished_battles() {
    let (_dir, store) = test_store();
    store
        .init()
        .await
        .expect("database initialization should succeed");
    let (challenger, defender) = ground_vs_electric(&store).await;

    let empty = store
        .pet_battle_history(&challenger.id, 20, 0)
        .await
        .expect("history should exist for a known pet");
    assert_eq!(empty.record.total_battles, 0);
    assert_eq!(empty.record.win_rate, 0.0);
    assert!(empty.battles.is_empty());
    assert!(store.pet_battle_history("missing", 20, 0).await.is_none());

    let first = store
        .create_battle(&challenger.id, &defender.id)
        .await
        .expect("first battle should be created");
    store
        .auto_resolve_battle(&first.battle.id, 200)
        .await
        .expect("first battle should finish");

    clear_battle_cooldowns(&store).await;
    let second = store
        .create_battle(&challenger.id, &defender.id)
        .await
        .expect("second battle should be created");

    let winner = store
        .pet_battle_history(&challenger.id, 20, 0)
        .await
        .expect("winner history should load");
    assert_eq!(winner.record.total_battles, 2);
    assert_eq!(winner.record.finished_battles, 1);
    assert_eq!(winner.record.wins, 1);
    assert_eq!(winner.record.losses, 0);
    assert_eq!(winner.record.in_progress, 1);
    assert_eq!(winner.record.win_rate, 1.0);
    assert_eq!(winner.battles.len(), 2);
    assert_eq!(
        winner.battles[0].battle_id, second.battle.id,
        "newest first"
    );
    assert_eq!(winner.battles[0].result, "in_progress");
    assert_eq!(winner.battles[1].result, "win");
    assert_eq!(winner.battles[1].opponent_pet_id, defender.id);
    assert_eq!(winner.battles[1].opponent_name.as_deref(), Some("Spark"));
    assert!(winner.battles[1].turns >= 1);

    let loser = store
        .pet_battle_history(&defender.id, 20, 0)
        .await
        .expect("loser history should load");
    assert_eq!(loser.record.wins, 0);
    assert_eq!(loser.record.losses, 1);
    assert_eq!(loser.record.win_rate, 0.0);
    assert_eq!(loser.battles[1].result, "loss");
    assert_eq!(loser.battles[1].opponent_name.as_deref(), Some("Quarry"));

    let page = store
        .pet_battle_history(&challenger.id, 1, 1)
        .await
        .expect("paged history should load");
    assert_eq!(page.battles.len(), 1);
    assert_eq!(page.battles[0].result, "win");
    assert_eq!(page.record.total_battles, 2, "the record ignores paging");

    let ranked = store.battle_leaderboard(20, 1).await;
    assert_eq!(ranked.len(), 2);
    assert_eq!(ranked[0].rank, 1);
    assert_eq!(ranked[0].pet_id, challenger.id);
    assert_eq!((ranked[0].wins, ranked[0].losses), (1, 0));
    assert_eq!(ranked[0].win_rate, 1.0);
    assert_eq!(ranked[1].rank, 2);
    assert_eq!(ranked[1].pet_id, defender.id);
    assert_eq!((ranked[1].wins, ranked[1].losses), (0, 1));

    assert!(
        store.battle_leaderboard(20, 3).await.is_empty(),
        "pets below the minimum number of finished battles are not ranked"
    );
    assert_eq!(store.battle_leaderboard(1, 1).await.len(), 1);
}

async fn planner_pet(store: &DbStore) -> crate::http_server::Pet {
    let user = store.create_user("Alice".to_string()).await;
    store
        .create_pet_from_template("Blaze".to_string(), "fire_001", &user.id)
        .await
        .expect("pet should be created")
}

fn advice_for<'a>(
    plan: &'a super::advice::ActionPlan,
    action: &str,
) -> &'a crate::http_server::PetActionAdvice {
    plan.actions
        .iter()
        .find(|advice| advice.action == action)
        .expect("every interaction should be evaluated")
}

#[tokio::test]
async fn next_actions_recommend_care_before_growth() {
    let (_dir, store) = test_store();
    store
        .init()
        .await
        .expect("database initialization should succeed");
    let mut pet = planner_pet(&store).await;

    let healthy = super::advice::plan_actions(&pet);
    assert_eq!(healthy.actions.len(), 7);
    assert_eq!(healthy.actions[0].action, "train");
    assert_eq!(healthy.actions[1].action, "explore");
    assert_eq!(healthy.actions[0].priority, Some(1));
    assert!(!advice_for(&healthy, "feed").recommended);
    assert!(advice_for(&healthy, "feed").available);

    pet.hunger = 10;
    pet.health = 30;
    pet.cleanliness = 20;
    let needy = super::advice::plan_actions(&pet);
    let order = needy
        .actions
        .iter()
        .filter(|advice| advice.recommended)
        .map(|advice| advice.action.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        order,
        ["heal", "feed", "groom"],
        "care needs rank by urgency"
    );
    assert!(
        !advice_for(&needy, "train").recommended,
        "growth waits until care needs are met"
    );
    assert!(advice_for(&needy, "train").available);
    assert_eq!(
        needy
            .actions
            .iter()
            .filter_map(|a| a.priority)
            .collect::<Vec<_>>(),
        [1, 2, 3]
    );
    assert!(
        advice_for(&needy, "feed")
            .reason
            .as_deref()
            .unwrap()
            .contains("10")
    );
}

#[tokio::test]
async fn next_actions_report_the_same_blockers_as_the_action_endpoints() {
    let (_dir, store) = test_store();
    store
        .init()
        .await
        .expect("database initialization should succeed");
    let mut pet = planner_pet(&store).await;

    // Healthy pets cannot be healed.
    let plan = super::advice::plan_actions(&pet);
    let heal = advice_for(&plan, "heal");
    assert!(!heal.available);
    assert_eq!(heal.blocked_by.as_ref().unwrap().code, "already_healthy");

    // Low energy blocks training and exploring, and calls for sleep.
    pet.energy = 10;
    let plan = super::advice::plan_actions(&pet);
    assert_eq!(
        advice_for(&plan, "train").blocked_by.as_ref().unwrap().code,
        "not_enough_energy"
    );
    assert_eq!(
        advice_for(&plan, "explore")
            .blocked_by
            .as_ref()
            .unwrap()
            .code,
        "not_enough_energy"
    );
    assert!(advice_for(&plan, "sleep").recommended);

    // A stray pet cannot do anything.
    pet.is_stray = true;
    pet.owner_id = None;
    let plan = super::advice::plan_actions(&pet);
    assert!(plan.actions.iter().all(|advice| !advice.available));
    assert!(plan.actions.iter().all(|advice| !advice.recommended));
    assert!(
        plan.actions
            .iter()
            .all(|advice| advice.blocked_by.as_ref().unwrap().code == "stray_pet")
    );
}

#[tokio::test]
async fn next_actions_expose_cooldowns_and_the_wait_hint() {
    let (_dir, store) = test_store();
    store
        .init()
        .await
        .expect("database initialization should succeed");
    let pet = planner_pet(&store).await;

    store
        .feed_pet(&pet.id)
        .await
        .expect("feeding should succeed");
    {
        let conn = store.conn.lock().await;
        conn.execute("UPDATE pets SET hunger = 10 WHERE id = ?1", [&pet.id])
            .expect("hunger should be lowered");
    }

    let response = store
        .next_actions(&pet.id)
        .await
        .expect("advice should exist for a known pet");
    assert!(
        response.suggested_action.is_none(),
        "the global cooldown blocks everything"
    );
    let wait = response
        .next_available_in_seconds
        .expect("a needed action is waiting on the cooldown");
    assert!(
        (1..=120).contains(&wait),
        "global cooldown is two minutes, got {wait}"
    );
    let feed = response
        .actions
        .iter()
        .find(|a| a.action == "feed")
        .unwrap();
    assert!(!feed.available);
    assert_eq!(
        feed.blocked_by.as_ref().unwrap().code,
        "global_interaction_cooldown"
    );
    assert_eq!(feed.cooldown_remaining_seconds, wait);
    assert!(feed.reason.is_some());

    // Once the cooldown lifts, the same call recommends the action instead.
    {
        let conn = store.conn.lock().await;
        let earlier = (Utc::now() - Duration::minutes(3)).to_rfc3339();
        conn.execute(
            "UPDATE pets SET last_interacted_at = ?1 WHERE id = ?2",
            params![earlier, pet.id],
        )
        .expect("interaction time should be moved back");
    }
    let response = store.next_actions(&pet.id).await.unwrap();
    assert_eq!(response.suggested_action.as_deref(), Some("feed"));
    assert!(response.next_available_in_seconds.is_none());
    assert_eq!(response.actions[0].action, "feed");
    assert_eq!(response.actions[0].priority, Some(1));

    assert!(store.next_actions("missing").await.is_none());
}

#[tokio::test]
async fn next_actions_report_battle_readiness_and_daily_experience() {
    let (_dir, store) = test_store();
    store
        .init()
        .await
        .expect("database initialization should succeed");
    let (challenger, defender) = ground_vs_electric(&store).await;

    let ready = store.next_actions(&challenger.id).await.unwrap();
    assert!(ready.battle.ready);
    assert!(ready.battle.blocked_by.is_none());
    assert_eq!(ready.daily_experience_remaining, 300);

    let battle = store
        .create_battle(&challenger.id, &defender.id)
        .await
        .unwrap();
    let cooling = store.next_actions(&challenger.id).await.unwrap();
    assert!(!cooling.battle.ready);
    assert_eq!(
        cooling.battle.blocked_by.as_ref().unwrap().code,
        "battle_cooldown"
    );
    assert!((1..=300).contains(&cooling.battle.cooldown_remaining_seconds));
    let _ = battle;

    {
        let conn = store.conn.lock().await;
        conn.execute(
            "UPDATE pets SET energy = 5, daily_exp_gained = 120, last_daily_reset = ?1 WHERE id = ?2",
            params![Utc::now().to_rfc3339(), defender.id],
        )
        .expect("defender state should be adjusted");
    }
    let tired = store.next_actions(&defender.id).await.unwrap();
    assert_eq!(
        tired.battle.blocked_by.as_ref().unwrap().code,
        "battle_not_enough_energy"
    );
    assert_eq!(tired.daily_experience_remaining, 180);
}
