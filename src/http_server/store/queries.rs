use super::PET_COLUMNS;
use crate::http_server::models::{
    Battle, BattleRuntimeState, GachaError, Pet, PetActionError, PetSkillDetail, Rarity, Skill,
    SpeciesTemplate, UserResource,
};
use rand::Rng;
use rusqlite::{Connection, OptionalExtension, Row, params};

pub(super) fn select_template_for_rarity_locked(
    conn: &Connection,
    rarity: Rarity,
    rng: &mut impl Rng,
) -> Result<Option<SpeciesTemplate>, GachaError> {
    let mut stmt = conn
        .prepare(
            "
            SELECT
                id, name, element, rarity, base_hp, base_attack,
                base_defense, base_spatk, base_spdef, base_speed,
                skill_pool, description
            FROM species_templates
            WHERE rarity = ?1
            ORDER BY id
            ",
        )
        .map_err(|_| GachaError::NoTemplatesForRarity(rarity))?;

    let templates = stmt
        .query_map([rarity.as_str()], species_template_from_row)
        .map_err(|_| GachaError::NoTemplatesForRarity(rarity))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| GachaError::NoTemplatesForRarity(rarity))?;

    if templates.is_empty() {
        return Ok(None);
    }

    let index = rng.random_range(0..templates.len());
    Ok(Some(templates[index].clone()))
}

pub(super) fn user_exists_locked(conn: &Connection, user_id: &str) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT 1 FROM users WHERE id = ?1 LIMIT 1",
        [user_id],
        |_| Ok(()),
    )
    .optional()
    .map(|result| result.is_some())
}

pub(super) fn get_user_resource_locked(
    conn: &Connection,
    user_id: &str,
) -> rusqlite::Result<Option<UserResource>> {
    conn.query_row(
        "
        SELECT
            user_id, pet_coins, gacha_pity_counter, last_daily_bonus,
            starter_gacha_claimed, last_gacha_at
        FROM user_resources
        WHERE user_id = ?1
        ",
        [user_id],
        user_resource_from_row,
    )
    .optional()
}

pub(super) fn upsert_user_resource_locked(
    conn: &Connection,
    resource: &UserResource,
) -> rusqlite::Result<()> {
    conn.execute(
        "
        INSERT INTO user_resources (
            user_id, pet_coins, gacha_pity_counter, last_daily_bonus,
            starter_gacha_claimed, last_gacha_at
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6)
        ON CONFLICT(user_id) DO UPDATE SET
            pet_coins = excluded.pet_coins,
            gacha_pity_counter = excluded.gacha_pity_counter,
            last_daily_bonus = excluded.last_daily_bonus,
            starter_gacha_claimed = excluded.starter_gacha_claimed,
            last_gacha_at = excluded.last_gacha_at
        ",
        params![
            &resource.user_id,
            resource.pet_coins,
            resource.gacha_pity_counter,
            &resource.last_daily_bonus,
            if resource.starter_gacha_claimed { 1 } else { 0 },
            &resource.last_gacha_at,
        ],
    )?;
    Ok(())
}

fn get_skill_locked(conn: &Connection, skill_id: &str) -> rusqlite::Result<Option<Skill>> {
    conn.query_row(
        "
        SELECT id, name, category, element, power, accuracy, effect, description
        FROM skills
        WHERE id = ?1
        ",
        [skill_id],
        skill_from_row,
    )
    .optional()
}

pub(super) fn list_pet_skills_locked(
    conn: &Connection,
    pet_id: &str,
) -> rusqlite::Result<Vec<PetSkillDetail>> {
    let mut stmt = conn.prepare(
        "
        SELECT
            ps.pet_id, ps.skill_id, ps.learned_at_level, ps.is_equipped,
            s.id, s.name, s.category, s.element, s.power, s.accuracy, s.effect, s.description
        FROM pet_skills ps
        INNER JOIN skills s ON s.id = ps.skill_id
        WHERE ps.pet_id = ?1
        ORDER BY ps.learned_at_level, ps.skill_id
        ",
    )?;

    let rows = stmt.query_map([pet_id], |row| {
        Ok(PetSkillDetail {
            pet_id: row.get(0)?,
            skill_id: row.get(1)?,
            learned_at_level: row.get(2)?,
            is_equipped: row.get::<_, i32>(3)? != 0,
            skill: Skill {
                id: row.get(4)?,
                name: row.get(5)?,
                category: row.get(6)?,
                element: row.get(7)?,
                power: row.get(8)?,
                accuracy: row.get(9)?,
                effect: row.get(10)?,
                description: row.get(11)?,
            },
        })
    })?;

    rows.collect()
}

pub(super) fn sync_pet_skills_locked(
    conn: &Connection,
    pet: &Pet,
) -> rusqlite::Result<Vec<PetSkillDetail>> {
    let Some(template_id) = pet.species_template_id.as_deref() else {
        return Ok(Vec::new());
    };
    let Some(template) = get_species_template_locked(conn, template_id)? else {
        return Ok(Vec::new());
    };

    for entry in template
        .skill_learn_entries()
        .into_iter()
        .filter(|entry| entry.learn_level <= pet.level)
    {
        if get_skill_locked(conn, &entry.skill_id)?.is_none() {
            continue;
        }

        conn.execute(
            "
            INSERT OR IGNORE INTO pet_skills (pet_id, skill_id, learned_at_level, is_equipped)
            VALUES (?1, ?2, ?3, 0)
            ",
            params![&pet.id, entry.skill_id, entry.learn_level],
        )?;
    }

    let current_skills = list_pet_skills_locked(conn, &pet.id)?;
    if current_skills.is_empty() {
        return Ok(current_skills);
    }

    let mut desired_equipped = current_skills
        .iter()
        .filter(|skill| skill.is_equipped)
        .map(|skill| skill.skill_id.clone())
        .collect::<Vec<_>>();

    desired_equipped.sort();
    desired_equipped.dedup();

    if desired_equipped.len() > 4 {
        desired_equipped.truncate(4);
    }

    if desired_equipped.is_empty() || desired_equipped.len() < 4 {
        for skill in &current_skills {
            if desired_equipped
                .iter()
                .any(|skill_id| skill_id == &skill.skill_id)
            {
                continue;
            }
            desired_equipped.push(skill.skill_id.clone());
            if desired_equipped.len() == 4 {
                break;
            }
        }
    }

    conn.execute(
        "UPDATE pet_skills SET is_equipped = 0 WHERE pet_id = ?1",
        [&pet.id],
    )?;
    for skill_id in &desired_equipped {
        conn.execute(
            "UPDATE pet_skills SET is_equipped = 1 WHERE pet_id = ?1 AND skill_id = ?2",
            params![&pet.id, skill_id],
        )?;
    }

    list_pet_skills_locked(conn, &pet.id)
}

pub(super) fn next_generated_pet_name_locked(
    conn: &Connection,
    owner_id: &str,
    template: &SpeciesTemplate,
) -> rusqlite::Result<String> {
    let existing_count: i64 = conn.query_row(
        "
        SELECT COUNT(*)
        FROM pets
        WHERE owner_id = ?1 AND species_template_id = ?2
        ",
        params![owner_id, &template.id],
        |row| row.get(0),
    )?;

    Ok(format!("{} {}", template.name, existing_count + 1))
}

pub(super) fn build_pet_from_template(
    name: String,
    template: &SpeciesTemplate,
    owner_id: Option<String>,
    is_stray: bool,
    last_gacha_at: Option<String>,
    rng: &mut impl Rng,
) -> Pet {
    let now = chrono::Utc::now().to_rfc3339();
    let level = 1;
    let max_energy = 100 + level * 2;

    Pet {
        id: uuid::Uuid::new_v4().to_string(),
        name,
        species: template.name.clone(),
        owner_id,
        adopted_at: now,
        hunger: 80,
        happiness: 80,
        energy: max_energy,
        health: 100,
        cleanliness: 100,
        level,
        experience: 0,
        last_interacted_at: None,
        is_stray,
        species_template_id: Some(template.id.clone()),
        element: Some(template.element.clone()),
        rarity: Some(template.rarity.clone()),
        iv_hp: rng.random_range(0..=31),
        iv_attack: rng.random_range(0..=31),
        iv_defense: rng.random_range(0..=31),
        iv_spatk: rng.random_range(0..=31),
        iv_spdef: rng.random_range(0..=31),
        iv_speed: rng.random_range(0..=31),
        ev_hp: 0,
        ev_attack: 0,
        ev_defense: 0,
        ev_spatk: 0,
        ev_spdef: 0,
        ev_speed: 0,
        daily_exp_gained: 0,
        last_daily_reset: None,
        last_train_at: None,
        last_explore_at: None,
        last_play_at: None,
        last_groom_at: None,
        last_battle_at: None,
        last_gacha_at,
    }
}

pub(super) fn insert_pet_locked(conn: &Connection, pet: &Pet) -> rusqlite::Result<()> {
    conn.execute(
        "
        INSERT INTO pets (
            id, name, species, owner_id, adopted_at,
            hunger, happiness, energy, health, cleanliness,
            level, experience, last_interacted_at, is_stray,
            species_template_id, element, rarity,
            iv_hp, iv_attack, iv_defense, iv_spatk, iv_spdef, iv_speed,
            ev_hp, ev_attack, ev_defense, ev_spatk, ev_spdef, ev_speed,
            daily_exp_gained, last_daily_reset,
            last_train_at, last_explore_at, last_play_at, last_groom_at,
            last_battle_at, last_gacha_at
        )
        VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10,
            ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20,
            ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30,
            ?31, ?32, ?33, ?34, ?35, ?36, ?37
        )
        ",
        rusqlite::params_from_iter(pet_params(pet)),
    )?;
    Ok(())
}

fn pet_params(pet: &Pet) -> Vec<rusqlite::types::Value> {
    use rusqlite::types::Value;

    vec![
        Value::from(pet.id.clone()),
        Value::from(pet.name.clone()),
        Value::from(pet.species.clone()),
        pet.owner_id.clone().map(Value::from).unwrap_or(Value::Null),
        Value::from(pet.adopted_at.clone()),
        Value::from(pet.hunger),
        Value::from(pet.happiness),
        Value::from(pet.energy),
        Value::from(pet.health),
        Value::from(pet.cleanliness),
        Value::from(pet.level),
        Value::from(pet.experience),
        pet.last_interacted_at
            .clone()
            .map(Value::from)
            .unwrap_or(Value::Null),
        Value::from(if pet.is_stray { 1 } else { 0 }),
        pet.species_template_id
            .clone()
            .map(Value::from)
            .unwrap_or(Value::Null),
        pet.element.clone().map(Value::from).unwrap_or(Value::Null),
        pet.rarity.clone().map(Value::from).unwrap_or(Value::Null),
        Value::from(pet.iv_hp),
        Value::from(pet.iv_attack),
        Value::from(pet.iv_defense),
        Value::from(pet.iv_spatk),
        Value::from(pet.iv_spdef),
        Value::from(pet.iv_speed),
        Value::from(pet.ev_hp),
        Value::from(pet.ev_attack),
        Value::from(pet.ev_defense),
        Value::from(pet.ev_spatk),
        Value::from(pet.ev_spdef),
        Value::from(pet.ev_speed),
        Value::from(pet.daily_exp_gained),
        pet.last_daily_reset
            .clone()
            .map(Value::from)
            .unwrap_or(Value::Null),
        pet.last_train_at
            .clone()
            .map(Value::from)
            .unwrap_or(Value::Null),
        pet.last_explore_at
            .clone()
            .map(Value::from)
            .unwrap_or(Value::Null),
        pet.last_play_at
            .clone()
            .map(Value::from)
            .unwrap_or(Value::Null),
        pet.last_groom_at
            .clone()
            .map(Value::from)
            .unwrap_or(Value::Null),
        pet.last_battle_at
            .clone()
            .map(Value::from)
            .unwrap_or(Value::Null),
        pet.last_gacha_at
            .clone()
            .map(Value::from)
            .unwrap_or(Value::Null),
    ]
}

pub(super) fn update_pet_locked(conn: &Connection, pet: &Pet) -> rusqlite::Result<()> {
    conn.execute(
        "
        UPDATE pets
        SET name = ?1,
            species = ?2,
            owner_id = ?3,
            adopted_at = ?4,
            hunger = ?5,
            happiness = ?6,
            energy = ?7,
            health = ?8,
            cleanliness = ?9,
            level = ?10,
            experience = ?11,
            last_interacted_at = ?12,
            is_stray = ?13,
            species_template_id = ?14,
            element = ?15,
            rarity = ?16,
            iv_hp = ?17,
            iv_attack = ?18,
            iv_defense = ?19,
            iv_spatk = ?20,
            iv_spdef = ?21,
            iv_speed = ?22,
            ev_hp = ?23,
            ev_attack = ?24,
            ev_defense = ?25,
            ev_spatk = ?26,
            ev_spdef = ?27,
            ev_speed = ?28,
            daily_exp_gained = ?29,
            last_daily_reset = ?30,
            last_train_at = ?31,
            last_explore_at = ?32,
            last_play_at = ?33,
            last_groom_at = ?34,
            last_battle_at = ?35,
            last_gacha_at = ?36
        WHERE id = ?37
        ",
        params![
            &pet.name,
            &pet.species,
            &pet.owner_id,
            &pet.adopted_at,
            pet.hunger,
            pet.happiness,
            pet.energy,
            pet.health,
            pet.cleanliness,
            pet.level,
            pet.experience,
            &pet.last_interacted_at,
            if pet.is_stray { 1 } else { 0 },
            &pet.species_template_id,
            &pet.element,
            &pet.rarity,
            pet.iv_hp,
            pet.iv_attack,
            pet.iv_defense,
            pet.iv_spatk,
            pet.iv_spdef,
            pet.iv_speed,
            pet.ev_hp,
            pet.ev_attack,
            pet.ev_defense,
            pet.ev_spatk,
            pet.ev_spdef,
            pet.ev_speed,
            pet.daily_exp_gained,
            &pet.last_daily_reset,
            &pet.last_train_at,
            &pet.last_explore_at,
            &pet.last_play_at,
            &pet.last_groom_at,
            &pet.last_battle_at,
            &pet.last_gacha_at,
            &pet.id,
        ],
    )?;
    Ok(())
}

pub(super) fn get_pet_by_id_locked(
    conn: &Connection,
    pet_id: &str,
) -> rusqlite::Result<Option<Pet>> {
    conn.query_row(
        &format!("SELECT {} FROM pets WHERE id = ?1", PET_COLUMNS),
        [pet_id],
        pet_from_row,
    )
    .optional()
}

pub(super) fn get_species_template_locked(
    conn: &Connection,
    template_id: &str,
) -> rusqlite::Result<Option<SpeciesTemplate>> {
    conn.query_row(
        "
        SELECT
            id, name, element, rarity, base_hp, base_attack,
            base_defense, base_spatk, base_spdef, base_speed,
            skill_pool, description
        FROM species_templates
        WHERE id = ?1
        ",
        [template_id],
        species_template_from_row,
    )
    .optional()
}

pub(super) fn pet_from_row(row: &Row<'_>) -> rusqlite::Result<Pet> {
    Ok(Pet {
        id: row.get(0)?,
        name: row.get(1)?,
        species: row.get(2)?,
        owner_id: row.get(3)?,
        adopted_at: row.get(4)?,
        hunger: row.get(5)?,
        happiness: row.get(6)?,
        energy: row.get(7)?,
        health: row.get(8)?,
        cleanliness: row.get(9)?,
        level: row.get(10)?,
        experience: row.get(11)?,
        last_interacted_at: row.get(12)?,
        is_stray: row.get::<_, i32>(13)? != 0,
        species_template_id: row.get(14)?,
        element: row.get(15)?,
        rarity: row.get(16)?,
        iv_hp: row.get(17)?,
        iv_attack: row.get(18)?,
        iv_defense: row.get(19)?,
        iv_spatk: row.get(20)?,
        iv_spdef: row.get(21)?,
        iv_speed: row.get(22)?,
        ev_hp: row.get(23)?,
        ev_attack: row.get(24)?,
        ev_defense: row.get(25)?,
        ev_spatk: row.get(26)?,
        ev_spdef: row.get(27)?,
        ev_speed: row.get(28)?,
        daily_exp_gained: row.get(29)?,
        last_daily_reset: row.get(30)?,
        last_train_at: row.get(31)?,
        last_explore_at: row.get(32)?,
        last_play_at: row.get(33)?,
        last_groom_at: row.get(34)?,
        last_battle_at: row.get(35)?,
        last_gacha_at: row.get(36)?,
    })
}

fn species_template_from_row(row: &Row<'_>) -> rusqlite::Result<SpeciesTemplate> {
    Ok(SpeciesTemplate {
        id: row.get(0)?,
        name: row.get(1)?,
        element: row.get(2)?,
        rarity: row.get(3)?,
        base_hp: row.get(4)?,
        base_attack: row.get(5)?,
        base_defense: row.get(6)?,
        base_spatk: row.get(7)?,
        base_spdef: row.get(8)?,
        base_speed: row.get(9)?,
        skill_pool: row.get(10)?,
        description: row.get(11)?,
    })
}

fn skill_from_row(row: &Row<'_>) -> rusqlite::Result<Skill> {
    Ok(Skill {
        id: row.get(0)?,
        name: row.get(1)?,
        category: row.get(2)?,
        element: row.get(3)?,
        power: row.get(4)?,
        accuracy: row.get(5)?,
        effect: row.get(6)?,
        description: row.get(7)?,
    })
}

fn user_resource_from_row(row: &Row<'_>) -> rusqlite::Result<UserResource> {
    Ok(UserResource {
        user_id: row.get(0)?,
        pet_coins: row.get(1)?,
        gacha_pity_counter: row.get(2)?,
        last_daily_bonus: row.get(3)?,
        starter_gacha_claimed: row.get::<_, i32>(4)? != 0,
        last_gacha_at: row.get(5)?,
    })
}

fn battle_from_row(row: &Row<'_>) -> rusqlite::Result<Battle> {
    Ok(Battle {
        id: row.get(0)?,
        challenger_pet_id: row.get(1)?,
        defender_pet_id: row.get(2)?,
        winner_pet_id: row.get(3)?,
        started_at: row.get(4)?,
        ended_at: row.get(5)?,
        battle_log: row.get(6)?,
    })
}

pub(super) fn get_battle_locked(
    conn: &Connection,
    battle_id: &str,
) -> rusqlite::Result<Option<Battle>> {
    conn.query_row(
        "
        SELECT
            id, challenger_pet_id, defender_pet_id, winner_pet_id, started_at, ended_at, battle_log
        FROM battles
        WHERE id = ?1
        ",
        [battle_id],
        battle_from_row,
    )
    .optional()
}

pub(super) fn insert_battle_locked(
    conn: &Connection,
    battle: &Battle,
    state: &BattleRuntimeState,
) -> rusqlite::Result<()> {
    conn.execute(
        "
        INSERT INTO battles (
            id, challenger_pet_id, defender_pet_id, winner_pet_id, started_at, ended_at, battle_log
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
        ",
        params![
            &battle.id,
            &battle.challenger_pet_id,
            &battle.defender_pet_id,
            &battle.winner_pet_id,
            &battle.started_at,
            &battle.ended_at,
            serialize_battle_state(state)?,
        ],
    )?;
    Ok(())
}

pub(super) fn update_battle_locked(
    conn: &Connection,
    battle: &Battle,
    state: &BattleRuntimeState,
) -> rusqlite::Result<()> {
    conn.execute(
        "
        UPDATE battles
        SET winner_pet_id = ?1,
            ended_at = ?2,
            battle_log = ?3
        WHERE id = ?4
        ",
        params![
            &battle.winner_pet_id,
            &battle.ended_at,
            serialize_battle_state(state)?,
            &battle.id,
        ],
    )?;
    Ok(())
}

pub(super) fn parse_battle_state(value: &str) -> Result<BattleRuntimeState, serde_json::Error> {
    serde_json::from_str(value)
}

fn serialize_battle_state(state: &BattleRuntimeState) -> rusqlite::Result<String> {
    serde_json::to_string(state)
        .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))
}

pub(super) fn add_pet_coins_locked(
    conn: &Connection,
    user_id: &str,
    amount: i32,
) -> rusqlite::Result<()> {
    let mut resource = get_user_resource_locked(conn, user_id)?.unwrap_or(UserResource {
        user_id: user_id.to_string(),
        pet_coins: 0,
        gacha_pity_counter: 0,
        last_daily_bonus: None,
        starter_gacha_claimed: false,
        last_gacha_at: None,
    });
    resource.pet_coins += amount;
    upsert_user_resource_locked(conn, &resource)
}

pub(super) fn load_pet_for_action(conn: &Connection, pet_id: &str) -> Result<Pet, PetActionError> {
    let pet = get_pet_by_id_locked(conn, pet_id)
        .map_err(|_| PetActionError::NotFound)?
        .ok_or(PetActionError::NotFound)?;
    Ok(pet.with_decay().with_daily_reset(chrono::Utc::now()))
}

/// The care and growth interactions whose rules are shared by the action
/// endpoints and the `next-actions` planner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PetInteraction {
    Feed,
    Play,
    Sleep,
    Groom,
    Train,
    Heal,
    Explore,
}

impl PetInteraction {
    pub(super) const ALL: [PetInteraction; 7] = [
        PetInteraction::Feed,
        PetInteraction::Play,
        PetInteraction::Sleep,
        PetInteraction::Groom,
        PetInteraction::Train,
        PetInteraction::Heal,
        PetInteraction::Explore,
    ];

    pub(super) fn name(self) -> &'static str {
        match self {
            PetInteraction::Feed => "feed",
            PetInteraction::Play => "play",
            PetInteraction::Sleep => "sleep",
            PetInteraction::Groom => "groom",
            PetInteraction::Train => "train",
            PetInteraction::Heal => "heal",
            PetInteraction::Explore => "explore",
        }
    }

    fn cooldown_minutes(self) -> Option<i64> {
        match self {
            PetInteraction::Play => Some(5),
            PetInteraction::Groom | PetInteraction::Train => Some(10),
            PetInteraction::Explore => Some(15),
            PetInteraction::Feed | PetInteraction::Sleep | PetInteraction::Heal => None,
        }
    }

    fn required_energy(self) -> i32 {
        match self {
            PetInteraction::Play => 15,
            PetInteraction::Train => 20,
            PetInteraction::Explore => 30,
            PetInteraction::Feed
            | PetInteraction::Sleep
            | PetInteraction::Groom
            | PetInteraction::Heal => 0,
        }
    }

    fn grants_experience(self) -> bool {
        matches!(
            self,
            PetInteraction::Play
                | PetInteraction::Groom
                | PetInteraction::Train
                | PetInteraction::Explore
        )
    }

    fn last_performed_at(self, pet: &Pet) -> Option<&str> {
        match self {
            PetInteraction::Play => pet.last_play_at.as_deref(),
            PetInteraction::Groom => pet.last_groom_at.as_deref(),
            PetInteraction::Train => pet.last_train_at.as_deref(),
            PetInteraction::Explore => pet.last_explore_at.as_deref(),
            PetInteraction::Feed | PetInteraction::Sleep | PetInteraction::Heal => None,
        }
    }
}

/// Checks every precondition of an interaction against the pet's current state.
pub(super) fn ensure_interaction_allowed(
    pet: &Pet,
    interaction: PetInteraction,
) -> Result<(), PetActionError> {
    let action_cooldown = interaction.cooldown_minutes().map(|minutes| {
        (
            interaction.name(),
            interaction.last_performed_at(pet),
            minutes,
        )
    });
    ensure_action_allowed(
        pet,
        action_cooldown,
        interaction.required_energy(),
        interaction.grants_experience().then_some(0),
    )?;

    if interaction == PetInteraction::Heal && pet.health >= 90 {
        return Err(PetActionError::AlreadyHealthy);
    }
    Ok(())
}

/// Seconds until time-based restrictions no longer block the interaction.
pub(super) fn interaction_cooldown_remaining(pet: &Pet, interaction: PetInteraction) -> i64 {
    let global = remaining_cooldown_seconds(pet.last_interacted_at.as_deref(), 2).unwrap_or(0);
    let action = interaction
        .cooldown_minutes()
        .and_then(|minutes| remaining_cooldown_seconds(interaction.last_performed_at(pet), minutes))
        .unwrap_or(0);
    global.max(action)
}

pub(super) fn ensure_action_allowed(
    pet: &Pet,
    action_cooldown: Option<(&'static str, Option<&str>, i64)>,
    required_energy: i32,
    experience_gain: Option<i32>,
) -> Result<(), PetActionError> {
    if pet.owner_id.is_none() || pet.is_stray {
        return Err(PetActionError::StrayPet);
    }

    if let Some(remaining_seconds) =
        remaining_cooldown_seconds(pet.last_interacted_at.as_deref(), 2)
    {
        return Err(PetActionError::GlobalCooldown { remaining_seconds });
    }

    if let Some((action, last_timestamp, cooldown_minutes)) = action_cooldown
        && let Some(remaining_seconds) =
            remaining_cooldown_seconds(last_timestamp, cooldown_minutes)
    {
        return Err(PetActionError::ActionCooldown {
            action,
            remaining_seconds,
        });
    }

    if required_energy > 0 && pet.energy < required_energy {
        return Err(PetActionError::NotEnoughEnergy {
            required: required_energy,
            current: pet.energy,
        });
    }

    if experience_gain.is_some() && pet.daily_exp_gained >= 300 {
        return Err(PetActionError::DailyExperienceLimitReached);
    }

    Ok(())
}

pub(super) fn apply_experience_gain(
    pet: &mut Pet,
    requested_xp: i32,
) -> Result<i32, PetActionError> {
    let actual_xp = apply_experience_gain_capped(pet, requested_xp);
    if actual_xp == 0 {
        return Err(PetActionError::DailyExperienceLimitReached);
    }
    Ok(actual_xp)
}

pub(super) fn apply_experience_gain_capped(pet: &mut Pet, requested_xp: i32) -> i32 {
    let remaining_xp_budget = (300 - pet.daily_exp_gained).max(0);
    if remaining_xp_budget == 0 {
        return 0;
    }

    let actual_xp = requested_xp.min(remaining_xp_budget);
    pet.add_experience(actual_xp);
    pet.daily_exp_gained += actual_xp;
    actual_xp
}

pub(super) fn remaining_cooldown_seconds(
    last_timestamp: Option<&str>,
    cooldown_minutes: i64,
) -> Option<i64> {
    let last_timestamp = last_timestamp?;
    let last = chrono::DateTime::parse_from_rfc3339(last_timestamp)
        .ok()?
        .with_timezone(&chrono::Utc);
    let elapsed_seconds = (chrono::Utc::now() - last).num_seconds();
    let cooldown_seconds = cooldown_minutes * 60;

    if elapsed_seconds >= cooldown_seconds {
        None
    } else {
        Some(cooldown_seconds - elapsed_seconds)
    }
}
