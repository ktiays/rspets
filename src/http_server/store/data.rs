use crate::http_server::models::{
    BattleStat, EffectTarget, Rarity, Skill, SkillCategory, SkillEffect, SkillLearnEntry,
    SpeciesTemplate, StatusCondition,
};
use rand::Rng;
use rusqlite::{Connection, params};

pub(super) fn ensure_pet_columns(conn: &Connection) -> rusqlite::Result<()> {
    for (column, definition) in [
        ("species_template_id", "TEXT"),
        ("element", "TEXT"),
        ("rarity", "TEXT"),
        ("iv_hp", "INTEGER NOT NULL DEFAULT 0"),
        ("iv_attack", "INTEGER NOT NULL DEFAULT 0"),
        ("iv_defense", "INTEGER NOT NULL DEFAULT 0"),
        ("iv_spatk", "INTEGER NOT NULL DEFAULT 0"),
        ("iv_spdef", "INTEGER NOT NULL DEFAULT 0"),
        ("iv_speed", "INTEGER NOT NULL DEFAULT 0"),
        ("ev_hp", "INTEGER NOT NULL DEFAULT 0"),
        ("ev_attack", "INTEGER NOT NULL DEFAULT 0"),
        ("ev_defense", "INTEGER NOT NULL DEFAULT 0"),
        ("ev_spatk", "INTEGER NOT NULL DEFAULT 0"),
        ("ev_spdef", "INTEGER NOT NULL DEFAULT 0"),
        ("ev_speed", "INTEGER NOT NULL DEFAULT 0"),
        ("daily_exp_gained", "INTEGER NOT NULL DEFAULT 0"),
        ("last_daily_reset", "TEXT"),
        ("last_train_at", "TEXT"),
        ("last_explore_at", "TEXT"),
        ("last_play_at", "TEXT"),
        ("last_groom_at", "TEXT"),
        ("last_battle_at", "TEXT"),
        ("last_gacha_at", "TEXT"),
    ] {
        ensure_column(conn, "pets", column, definition)?;
    }

    Ok(())
}

pub(super) fn ensure_user_resource_columns(conn: &Connection) -> rusqlite::Result<()> {
    for (column, definition) in [
        ("starter_gacha_claimed", "INTEGER NOT NULL DEFAULT 0"),
        ("last_gacha_at", "TEXT"),
    ] {
        ensure_column(conn, "user_resources", column, definition)?;
    }
    Ok(())
}

fn ensure_column(
    conn: &Connection,
    table: &str,
    column: &str,
    definition: &str,
) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let column_names = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);

    if !column_names.iter().any(|existing| existing == column) {
        conn.execute(
            &format!("ALTER TABLE {table} ADD COLUMN {column} {definition}"),
            [],
        )?;
    }
    Ok(())
}

pub(super) fn seed_species_templates(conn: &Connection) -> rusqlite::Result<()> {
    for template in starter_species_templates() {
        conn.execute(
            "
            INSERT OR REPLACE INTO species_templates (
                id, name, element, rarity, base_hp, base_attack,
                base_defense, base_spatk, base_spdef, base_speed,
                skill_pool, description
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
            ",
            params![
                template.id,
                template.name,
                template.element,
                template.rarity,
                template.base_hp,
                template.base_attack,
                template.base_defense,
                template.base_spatk,
                template.base_spdef,
                template.base_speed,
                template.skill_pool,
                template.description,
            ],
        )?;
    }
    Ok(())
}

pub(super) fn seed_skills(conn: &Connection) -> rusqlite::Result<()> {
    for skill in starter_skills() {
        conn.execute(
            "
            INSERT OR REPLACE INTO skills (
                id, name, category, element, power, accuracy, effect, description
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
            ",
            params![
                skill.id,
                skill.name,
                skill.category,
                skill.element,
                skill.power,
                skill.accuracy,
                skill.effect,
                skill.description,
            ],
        )?;
    }
    Ok(())
}

fn starter_skills() -> Vec<Skill> {
    vec![
        skill(
            "normal_tackle",
            "Tackle",
            SkillCategory::Physical,
            "normal",
            (40, 100),
            None,
            "A direct physical strike with no secondary effect.",
        ),
        skill(
            "normal_guard",
            "Guard Stance",
            SkillCategory::Status,
            "normal",
            (0, 100),
            Some(stat_stage_effect_json(
                EffectTarget::SelfTarget,
                BattleStat::Defense,
                1,
                100,
            )),
            "Raises the user's defense by one stage.",
        ),
        skill(
            "fire_ember_claw",
            "Ember Claw",
            SkillCategory::Physical,
            "fire",
            (50, 100),
            Some(status_effect_json(
                EffectTarget::Opponent,
                StatusCondition::Burn,
                20,
            )),
            "A fiery slash that may burn the target.",
        ),
        skill(
            "fire_flame_burst",
            "Flame Burst",
            SkillCategory::Special,
            "fire",
            (65, 95),
            Some(status_effect_json(
                EffectTarget::Opponent,
                StatusCondition::Burn,
                25,
            )),
            "A concentrated burst of flame with elevated burn pressure.",
        ),
        skill(
            "fire_heat_up",
            "Heat Up",
            SkillCategory::Status,
            "fire",
            (0, 100),
            Some(stat_stage_effect_json(
                EffectTarget::SelfTarget,
                BattleStat::SpecialAttack,
                1,
                100,
            )),
            "Raises the user's special attack by one stage.",
        ),
        skill(
            "water_splash_strike",
            "Splash Strike",
            SkillCategory::Physical,
            "water",
            (50, 100),
            None,
            "A forceful water-laced impact.",
        ),
        skill(
            "water_tidal_pulse",
            "Tidal Pulse",
            SkillCategory::Special,
            "water",
            (65, 95),
            Some(stat_stage_effect_json(
                EffectTarget::Opponent,
                BattleStat::Speed,
                -1,
                35,
            )),
            "A wave pulse that can slow the target.",
        ),
        skill(
            "water_mist_barrier",
            "Mist Barrier",
            SkillCategory::Status,
            "water",
            (0, 100),
            Some(stat_stage_effect_json(
                EffectTarget::SelfTarget,
                BattleStat::SpecialDefense,
                1,
                100,
            )),
            "Wraps the user in mist to raise special defense.",
        ),
        skill(
            "grass_vine_whip",
            "Vine Whip",
            SkillCategory::Physical,
            "grass",
            (55, 100),
            None,
            "A quick lashing strike from sharpened vines.",
        ),
        skill(
            "grass_spore_burst",
            "Spore Burst",
            SkillCategory::Special,
            "grass",
            (60, 95),
            Some(status_effect_json(
                EffectTarget::Opponent,
                StatusCondition::Poison,
                35,
            )),
            "A toxic pollen blast that may poison the target.",
        ),
        skill(
            "grass_growth_guard",
            "Growth Guard",
            SkillCategory::Status,
            "grass",
            (0, 100),
            Some(stat_stage_effect_json(
                EffectTarget::SelfTarget,
                BattleStat::Defense,
                1,
                100,
            )),
            "Thickens protective bark and leaves to raise defense.",
        ),
        skill(
            "electric_shock_bite",
            "Shock Bite",
            SkillCategory::Physical,
            "electric",
            (55, 95),
            Some(status_effect_json(
                EffectTarget::Opponent,
                StatusCondition::Paralysis,
                25,
            )),
            "A charged bite that may paralyze the target.",
        ),
        skill(
            "electric_volt_bolt",
            "Volt Bolt",
            SkillCategory::Special,
            "electric",
            (70, 90),
            Some(status_effect_json(
                EffectTarget::Opponent,
                StatusCondition::Paralysis,
                30,
            )),
            "A heavy electrical discharge with strong paralysis odds.",
        ),
        skill(
            "electric_charge_focus",
            "Charge Focus",
            SkillCategory::Status,
            "electric",
            (0, 100),
            Some(stat_stage_effect_json(
                EffectTarget::SelfTarget,
                BattleStat::Speed,
                1,
                100,
            )),
            "Sharpens reflexes and raises speed by one stage.",
        ),
        skill(
            "ice_frost_fang",
            "Frost Fang",
            SkillCategory::Physical,
            "ice",
            (55, 100),
            Some(status_effect_json(
                EffectTarget::Opponent,
                StatusCondition::Freeze,
                10,
            )),
            "A chilled bite that can freeze the target.",
        ),
        skill(
            "ice_glacier_ray",
            "Glacier Ray",
            SkillCategory::Special,
            "ice",
            (70, 95),
            Some(status_effect_json(
                EffectTarget::Opponent,
                StatusCondition::Freeze,
                15,
            )),
            "A focused beam of cold that may freeze the target solid.",
        ),
        skill(
            "ice_cold_shroud",
            "Cold Shroud",
            SkillCategory::Status,
            "ice",
            (0, 100),
            Some(stat_stage_effect_json(
                EffectTarget::SelfTarget,
                BattleStat::SpecialDefense,
                1,
                100,
            )),
            "Surrounds the user with cold air and raises special defense.",
        ),
        skill(
            "ground_quake_claw",
            "Quake Claw",
            SkillCategory::Physical,
            "ground",
            (70, 100),
            None,
            "A heavy grounded strike that hits with high raw force.",
        ),
        skill(
            "ground_sand_spike",
            "Sand Spike",
            SkillCategory::Special,
            "ground",
            (55, 95),
            Some(stat_stage_effect_json(
                EffectTarget::Opponent,
                BattleStat::Defense,
                -1,
                35,
            )),
            "A burst of abrasive sand that can lower defense.",
        ),
        skill(
            "ground_tectonic_hide",
            "Tectonic Hide",
            SkillCategory::Status,
            "ground",
            (0, 100),
            Some(stat_stage_effect_json(
                EffectTarget::SelfTarget,
                BattleStat::Defense,
                1,
                100,
            )),
            "Hardens the user's stance with a defensive earth shell.",
        ),
        skill(
            "flying_gale_slash",
            "Gale Slash",
            SkillCategory::Physical,
            "flying",
            (60, 100),
            None,
            "A swift aerial slice designed to capitalize on speed.",
        ),
        skill(
            "flying_sky_burst",
            "Sky Burst",
            SkillCategory::Special,
            "flying",
            (65, 95),
            None,
            "A compressed burst of air from above.",
        ),
        skill(
            "flying_tailwind",
            "Tailwind Surge",
            SkillCategory::Status,
            "flying",
            (0, 100),
            Some(stat_stage_effect_json(
                EffectTarget::SelfTarget,
                BattleStat::Speed,
                1,
                100,
            )),
            "Calls a favorable wind to raise speed.",
        ),
    ]
}

fn starter_species_templates() -> Vec<SpeciesTemplate> {
    vec![
        template(
            "fire_001",
            "Ember Cat",
            "fire",
            "common",
            [50, 65, 40, 60, 45, 80],
            &[
                ("fire_ember_claw", 1),
                ("normal_tackle", 1),
                ("fire_heat_up", 8),
                ("fire_flame_burst", 12),
            ],
            "A feral cat wrapped in a restless ember tail.",
        ),
        template(
            "fire_005",
            "Lava Hound",
            "fire",
            "rare",
            [85, 70, 75, 60, 65, 45],
            &[
                ("fire_ember_claw", 1),
                ("normal_guard", 4),
                ("fire_flame_burst", 10),
                ("ground_tectonic_hide", 16),
            ],
            "A molten hound that leaves glowing tracks across the battlefield.",
        ),
        template(
            "fire_007",
            "Phoenix Chick",
            "fire",
            "legendary",
            [80, 60, 70, 130, 85, 95],
            &[
                ("fire_flame_burst", 1),
                ("fire_heat_up", 6),
                ("flying_tailwind", 12),
                ("fire_ember_claw", 18),
            ],
            "A juvenile phoenix with catastrophic special firepower.",
        ),
        template(
            "water_001",
            "Droplet Mouse",
            "water",
            "common",
            [55, 50, 55, 60, 60, 60],
            &[
                ("water_splash_strike", 1),
                ("normal_tackle", 1),
                ("water_tidal_pulse", 10),
                ("water_mist_barrier", 14),
            ],
            "A shape-shifting water mouse with balanced fundamentals.",
        ),
        template(
            "water_003",
            "Frostshell Turtle",
            "water",
            "rare",
            [80, 55, 85, 50, 80, 40],
            &[
                ("water_splash_strike", 1),
                ("water_mist_barrier", 4),
                ("ice_cold_shroud", 10),
                ("water_tidal_pulse", 14),
            ],
            "A defensive turtle shielded by ancient frozen plating.",
        ),
        template(
            "water_005",
            "Abyss Drake",
            "water",
            "epic",
            [75, 70, 60, 90, 65, 90],
            &[
                ("water_tidal_pulse", 1),
                ("flying_gale_slash", 6),
                ("water_mist_barrier", 12),
                ("water_splash_strike", 16),
            ],
            "A deep-sea drake that overwhelms targets with swirling pressure.",
        ),
        template(
            "grass_001",
            "Leafblade Hare",
            "grass",
            "common",
            [50, 70, 40, 55, 45, 90],
            &[
                ("grass_vine_whip", 1),
                ("normal_tackle", 1),
                ("flying_tailwind", 8),
                ("grass_spore_burst", 12),
            ],
            "A razor-eared hare built to strike first and keep moving.",
        ),
        template(
            "grass_004",
            "Groveback Tortoise",
            "grass",
            "rare",
            [95, 60, 90, 55, 80, 30],
            &[
                ("grass_vine_whip", 1),
                ("grass_growth_guard", 4),
                ("normal_guard", 8),
                ("grass_spore_burst", 14),
            ],
            "A walking grove that anchors the front line with extreme resilience.",
        ),
        template(
            "grass_005",
            "Thorn Blossom",
            "grass",
            "epic",
            [70, 55, 70, 100, 75, 80],
            &[
                ("grass_spore_burst", 1),
                ("grass_growth_guard", 6),
                ("grass_vine_whip", 10),
                ("normal_guard", 16),
            ],
            "A venomous bloom that excels at disruptive special pressure.",
        ),
        template(
            "electric_001",
            "Static Hamster",
            "electric",
            "common",
            [55, 45, 50, 60, 60, 70],
            &[
                ("electric_shock_bite", 1),
                ("normal_tackle", 1),
                ("electric_charge_focus", 8),
                ("electric_volt_bolt", 12),
            ],
            "A compact battery of static charge that thrives on tempo.",
        ),
        template(
            "electric_002",
            "Volt Fox",
            "electric",
            "common",
            [50, 55, 40, 70, 50, 95],
            &[
                ("electric_shock_bite", 1),
                ("electric_charge_focus", 4),
                ("flying_tailwind", 8),
                ("electric_volt_bolt", 14),
            ],
            "A swift electric fox that leaves a trail of afterimages.",
        ),
        template(
            "electric_003",
            "Magnet Golem",
            "electric",
            "rare",
            [65, 50, 90, 65, 85, 35],
            &[
                ("electric_volt_bolt", 1),
                ("normal_guard", 4),
                ("electric_charge_focus", 10),
                ("ground_tectonic_hide", 16),
            ],
            "A living cluster of magnetic ore with exceptional durability.",
        ),
        template(
            "electric_005",
            "Thunder Hawk",
            "electric",
            "epic",
            [65, 60, 55, 120, 60, 110],
            &[
                ("electric_volt_bolt", 1),
                ("flying_sky_burst", 6),
                ("electric_charge_focus", 10),
                ("flying_tailwind", 14),
            ],
            "A storm-soaring raptor that converts altitude into raw voltage.",
        ),
        template(
            "ice_002",
            "Frost Wolf",
            "ice",
            "common",
            [60, 65, 50, 55, 50, 60],
            &[
                ("ice_frost_fang", 1),
                ("normal_tackle", 1),
                ("ice_glacier_ray", 12),
                ("ice_cold_shroud", 16),
            ],
            "A disciplined predator from the polar wastes with stable all-around stats.",
        ),
        template(
            "ice_005",
            "Snow Wraith",
            "ice",
            "epic",
            [70, 50, 60, 110, 80, 80],
            &[
                ("ice_glacier_ray", 1),
                ("ice_cold_shroud", 6),
                ("grass_growth_guard", 10),
                ("ice_frost_fang", 16),
            ],
            "A glacial spirit that slows the battlefield through oppressive control.",
        ),
        template(
            "ground_002",
            "Quake Bear",
            "ground",
            "common",
            [70, 80, 60, 40, 50, 50],
            &[
                ("ground_quake_claw", 1),
                ("normal_tackle", 1),
                ("ground_tectonic_hide", 8),
                ("ground_sand_spike", 12),
            ],
            "A territorial bruiser that turns each strike into a tremor.",
        ),
        template(
            "ground_003",
            "Sandstorm Scorpion",
            "ground",
            "rare",
            [65, 70, 65, 55, 60, 75],
            &[
                ("ground_quake_claw", 1),
                ("ground_sand_spike", 6),
                ("ground_tectonic_hide", 10),
                ("electric_charge_focus", 14),
            ],
            "A disruptive desert hunter that thrives in attrition fights.",
        ),
        template(
            "flying_001",
            "Gale Bird",
            "flying",
            "common",
            [50, 60, 45, 55, 45, 95],
            &[
                ("flying_gale_slash", 1),
                ("normal_tackle", 1),
                ("flying_tailwind", 8),
                ("flying_sky_burst", 12),
            ],
            "A high-speed flier built around initiative and repositioning.",
        ),
        template(
            "flying_002",
            "Storm Wyvern",
            "flying",
            "legendary",
            [85, 95, 75, 100, 75, 90],
            &[
                ("flying_gale_slash", 1),
                ("flying_tailwind", 6),
                ("flying_sky_burst", 12),
                ("fire_heat_up", 18),
            ],
            "A legendary wyvern that snowballs once it secures momentum.",
        ),
        template(
            "normal_001",
            "Pebbleling",
            "normal",
            "common",
            [55, 45, 50, 45, 50, 45],
            &[
                ("normal_tackle", 1),
                ("normal_guard", 4),
                ("ground_tectonic_hide", 10),
            ],
            "A humble starter companion with reliable but modest growth.",
        ),
    ]
}

fn template(
    id: &str,
    name: &str,
    element: &str,
    rarity: &str,
    stats: [i32; 6],
    skill_pool_entries: &[(&str, i32)],
    description: &str,
) -> SpeciesTemplate {
    SpeciesTemplate {
        id: id.to_string(),
        name: name.to_string(),
        element: element.to_string(),
        rarity: rarity.to_string(),
        base_hp: stats[0],
        base_attack: stats[1],
        base_defense: stats[2],
        base_spatk: stats[3],
        base_spdef: stats[4],
        base_speed: stats[5],
        skill_pool: skill_pool_json(skill_pool_entries),
        description: description.to_string(),
    }
}

fn skill(
    id: &str,
    name: &str,
    category: SkillCategory,
    element: &str,
    combat: (i32, i32),
    effect: Option<String>,
    description: &str,
) -> Skill {
    Skill {
        id: id.to_string(),
        name: name.to_string(),
        category: category.as_str().to_string(),
        element: element.to_string(),
        power: combat.0,
        accuracy: combat.1,
        effect,
        description: description.to_string(),
    }
}

fn skill_pool_json(entries: &[(&str, i32)]) -> String {
    serde_json::to_string(
        &entries
            .iter()
            .map(|(skill_id, learn_level)| SkillLearnEntry {
                skill_id: (*skill_id).to_string(),
                learn_level: *learn_level,
            })
            .collect::<Vec<_>>(),
    )
    .expect("skill pool serialization should succeed")
}

fn status_effect_json(target: EffectTarget, status: StatusCondition, chance: i32) -> String {
    serde_json::to_string(&SkillEffect {
        target,
        chance,
        effect: crate::http_server::models::SkillEffectKind::InflictStatus { status },
    })
    .expect("status effect serialization should succeed")
}

fn stat_stage_effect_json(
    target: EffectTarget,
    stat: BattleStat,
    stages: i32,
    chance: i32,
) -> String {
    serde_json::to_string(&SkillEffect {
        target,
        chance,
        effect: crate::http_server::models::SkillEffectKind::ModifyStage { stat, stages },
    })
    .expect("stat stage effect serialization should succeed")
}

pub(super) fn legacy_species_to_template_id(species: &str) -> &'static str {
    legacy_species_template_id(species).unwrap_or("normal_001")
}

pub(super) fn legacy_species_template_id(species: &str) -> Option<&'static str> {
    match species.to_ascii_lowercase().as_str() {
        "cat" => Some("fire_001"),
        "dog" | "lion" | "tiger" => Some("fire_005"),
        "bird" | "owl" | "raven" | "swan" | "bat" | "butterfly" | "hummingbird" | "magpie"
        | "parrot" => Some("flying_001"),
        "dragon" | "unicorn" => Some("flying_002"),
        "fish" | "dolphin" => Some("water_001"),
        "turtle" => Some("water_003"),
        "rabbit" | "deer" => Some("grass_001"),
        "hamster" | "squirrel" => Some("electric_001"),
        "fox" => Some("electric_002"),
        "eagle" | "hawk" => Some("electric_005"),
        "wolf" => Some("ice_002"),
        "bear" | "panda" => Some("ground_002"),
        "phoenix" => Some("fire_007"),
        _ => None,
    }
}

pub(super) fn draw_gacha_rarity(pity_counter: i32, rng: &mut impl Rng) -> Rarity {
    if pity_counter >= 89 {
        if rng.random_range(0..100) < 10 {
            Rarity::Legendary
        } else {
            Rarity::Epic
        }
    } else if pity_counter >= 29 {
        if rng.random_range(0..15) < 3 {
            Rarity::Legendary
        } else {
            Rarity::Epic
        }
    } else {
        let roll = rng.random_range(0..100);
        match roll {
            0..=59 => Rarity::Common,
            60..=84 => Rarity::Rare,
            85..=96 => Rarity::Epic,
            _ => Rarity::Legendary,
        }
    }
}
