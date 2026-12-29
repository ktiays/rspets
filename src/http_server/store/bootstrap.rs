use super::{
    DbStore,
    data::{
        ensure_pet_columns, ensure_user_resource_columns, legacy_species_template_id,
        legacy_species_to_template_id, seed_skills, seed_species_templates,
    },
    queries::{get_pet_by_id_locked, get_species_template_locked, sync_pet_skills_locked},
};
use rand::Rng;
use rusqlite::params;
use tracing::{error, info, warn};

impl DbStore {
    pub async fn init(&self) -> rusqlite::Result<()> {
        if !self.data_dir.exists() {
            tokio::fs::create_dir_all(&self.data_dir)
                .await
                .map_err(sql_error)?;
        }

        {
            let conn = self.conn.lock().await;
            conn.execute_batch(
                "
                CREATE TABLE IF NOT EXISTS users (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    created_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS pets (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    species TEXT NOT NULL,
                    owner_id TEXT,
                    adopted_at TEXT NOT NULL,
                    hunger INTEGER NOT NULL DEFAULT 80,
                    happiness INTEGER NOT NULL DEFAULT 80,
                    energy INTEGER NOT NULL DEFAULT 80,
                    health INTEGER NOT NULL DEFAULT 100,
                    cleanliness INTEGER NOT NULL DEFAULT 100,
                    level INTEGER NOT NULL DEFAULT 1,
                    experience INTEGER NOT NULL DEFAULT 0,
                    last_interacted_at TEXT,
                    is_stray INTEGER NOT NULL DEFAULT 0,
                    FOREIGN KEY (owner_id) REFERENCES users(id) ON DELETE SET NULL
                );

                CREATE INDEX IF NOT EXISTS idx_pets_owner ON pets(owner_id);
                CREATE INDEX IF NOT EXISTS idx_pets_stray ON pets(is_stray);

                CREATE TABLE IF NOT EXISTS species_templates (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    element TEXT NOT NULL,
                    rarity TEXT NOT NULL,
                    base_hp INTEGER NOT NULL,
                    base_attack INTEGER NOT NULL,
                    base_defense INTEGER NOT NULL,
                    base_spatk INTEGER NOT NULL,
                    base_spdef INTEGER NOT NULL,
                    base_speed INTEGER NOT NULL,
                    skill_pool TEXT NOT NULL,
                    description TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS skills (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    category TEXT NOT NULL,
                    element TEXT NOT NULL,
                    power INTEGER NOT NULL DEFAULT 0,
                    accuracy INTEGER NOT NULL DEFAULT 100,
                    effect TEXT,
                    description TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS pet_skills (
                    pet_id TEXT NOT NULL,
                    skill_id TEXT NOT NULL,
                    learned_at_level INTEGER NOT NULL,
                    is_equipped INTEGER NOT NULL DEFAULT 0,
                    PRIMARY KEY (pet_id, skill_id),
                    FOREIGN KEY (pet_id) REFERENCES pets(id) ON DELETE CASCADE
                );

                CREATE TABLE IF NOT EXISTS user_resources (
                    user_id TEXT PRIMARY KEY,
                    pet_coins INTEGER NOT NULL DEFAULT 0,
                    gacha_pity_counter INTEGER NOT NULL DEFAULT 0,
                    last_daily_bonus TEXT,
                    starter_gacha_claimed INTEGER NOT NULL DEFAULT 0,
                    last_gacha_at TEXT,
                    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
                );

                CREATE TABLE IF NOT EXISTS battles (
                    id TEXT PRIMARY KEY,
                    challenger_pet_id TEXT NOT NULL,
                    defender_pet_id TEXT NOT NULL,
                    winner_pet_id TEXT,
                    started_at TEXT NOT NULL,
                    ended_at TEXT,
                    battle_log TEXT,
                    FOREIGN KEY (challenger_pet_id) REFERENCES pets(id),
                    FOREIGN KEY (defender_pet_id) REFERENCES pets(id)
                );

                CREATE INDEX IF NOT EXISTS idx_battles_challenger ON battles(challenger_pet_id);
                CREATE INDEX IF NOT EXISTS idx_battles_defender ON battles(defender_pet_id);
                ",
            )?;

            ensure_pet_columns(&conn)?;
            ensure_user_resource_columns(&conn)?;
            seed_skills(&conn)?;
            seed_species_templates(&conn)?;
        }

        self.migrate_from_json().await;
        self.migrate_legacy_pets().await?;
        Ok(())
    }

    async fn migrate_from_json(&self) {
        let json_path = self.data_dir.join("pets.json");
        let migrated_path = self.data_dir.join("pets.json.migrated");
        let (source_path, rename_after_import) = if json_path.exists() {
            info!("[http] migrating legacy pets.json to sqlite");
            (json_path, true)
        } else if migrated_path.exists() && self.pet_count().await == 0 {
            info!("[http] rebuilding sqlite pets from pets.json.migrated");
            (migrated_path, false)
        } else {
            return;
        };

        let contents = match tokio::fs::read_to_string(&source_path).await {
            Ok(contents) => contents,
            Err(error) => {
                error!("[http] failed to read {}: {}", source_path.display(), error);
                return;
            }
        };

        let legacy_pets: Vec<LegacyPet> = match serde_json::from_str(&contents) {
            Ok(pets) => pets,
            Err(error) => {
                error!(
                    "[http] failed to parse {}: {}",
                    source_path.display(),
                    error
                );
                return;
            }
        };

        let conn = self.conn.lock().await;
        let mut inserted_count = 0;
        for legacy_pet in legacy_pets {
            match conn.execute(
                "
                INSERT OR IGNORE INTO pets (
                    id, name, species, owner_id, adopted_at,
                    hunger, happiness, energy, health, cleanliness,
                    level, experience, last_interacted_at, is_stray
                )
                VALUES (?1, ?2, ?3, NULL, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 1)
                ",
                params![
                    legacy_pet.id,
                    legacy_pet.name,
                    legacy_pet.species,
                    legacy_pet.adopted_at,
                    legacy_pet.hunger,
                    legacy_pet.happiness,
                    legacy_pet.energy,
                    legacy_pet.health,
                    legacy_pet.cleanliness,
                    legacy_pet.level,
                    legacy_pet.experience,
                    legacy_pet.last_interacted_at,
                ],
            ) {
                Ok(count) => inserted_count += count,
                Err(error) => error!("[http] failed to insert migrated pet: {}", error),
            }
        }
        drop(conn);

        if rename_after_import {
            let migrated_path = self.data_dir.join("pets.json.migrated");
            if let Err(error) = tokio::fs::rename(&source_path, &migrated_path).await {
                error!("[http] failed to rename pets.json: {}", error);
            } else {
                info!(
                    "[http] migration complete: pets.json -> pets.json.migrated ({} inserted)",
                    inserted_count
                );
            }
        } else {
            info!(
                "[http] rebuild complete from pets.json.migrated ({} inserted)",
                inserted_count
            );
        }
    }

    async fn pet_count(&self) -> i64 {
        let conn = self.conn.lock().await;
        conn.query_row("SELECT COUNT(*) FROM pets", [], |row| row.get(0))
            .unwrap_or_default()
    }

    async fn migrate_legacy_pets(&self) -> rusqlite::Result<()> {
        let conn = self.conn.lock().await;
        let mut rng = rand::rng();
        let mut stmt = conn.prepare(
            "
            SELECT
                id, species, species_template_id,
                iv_hp, iv_attack, iv_defense, iv_spatk, iv_spdef, iv_speed
            FROM pets
            ",
        )?;

        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, i32>(3)?,
                row.get::<_, i32>(4)?,
                row.get::<_, i32>(5)?,
                row.get::<_, i32>(6)?,
                row.get::<_, i32>(7)?,
                row.get::<_, i32>(8)?,
            ))
        })?;

        let mut updates = Vec::new();
        for row in rows {
            let (
                pet_id,
                legacy_species,
                existing_template_id,
                iv_hp,
                iv_attack,
                iv_defense,
                iv_spatk,
                iv_spdef,
                iv_speed,
            ) = row?;

            let template_id = existing_template_id
                .clone()
                .unwrap_or_else(|| legacy_species_to_template_id(&legacy_species).to_string());
            let template = match get_species_template_locked(&conn, &template_id)? {
                Some(template) => template,
                None => {
                    warn!(
                        "[http] missing species template {} during migration; defaulting to normal_001",
                        template_id
                    );
                    get_species_template_locked(&conn, "normal_001")?
                        .expect("normal_001 starter template should always exist")
                }
            };

            let needs_random_iv = [iv_hp, iv_attack, iv_defense, iv_spatk, iv_spdef, iv_speed]
                .iter()
                .all(|value| *value == 0);
            let ivs = if needs_random_iv {
                [
                    rng.random_range(0..=31),
                    rng.random_range(0..=31),
                    rng.random_range(0..=31),
                    rng.random_range(0..=31),
                    rng.random_range(0..=31),
                    rng.random_range(0..=31),
                ]
            } else {
                [iv_hp, iv_attack, iv_defense, iv_spatk, iv_spdef, iv_speed]
            };

            if existing_template_id.is_none()
                && legacy_species_template_id(&legacy_species).is_none()
            {
                warn!(
                    "[http] unmapped legacy species '{}' migrated to normal_001",
                    legacy_species
                );
            }

            updates.push((pet_id, template, ivs));
        }
        drop(stmt);

        for (pet_id, template, ivs) in updates {
            conn.execute(
                "
                UPDATE pets
                SET species = ?1,
                    species_template_id = ?2,
                    element = ?3,
                    rarity = ?4,
                    iv_hp = ?5,
                    iv_attack = ?6,
                    iv_defense = ?7,
                    iv_spatk = ?8,
                    iv_spdef = ?9,
                    iv_speed = ?10
                WHERE id = ?11
                ",
                params![
                    template.name,
                    template.id,
                    template.element,
                    template.rarity,
                    ivs[0],
                    ivs[1],
                    ivs[2],
                    ivs[3],
                    ivs[4],
                    ivs[5],
                    pet_id,
                ],
            )?;

            if let Some(pet) = get_pet_by_id_locked(&conn, &pet_id)? {
                sync_pet_skills_locked(&conn, &pet)?;
            }
        }

        Ok(())
    }
}

fn sql_error(error: std::io::Error) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
}

#[derive(Debug, serde::Deserialize)]
struct LegacyPet {
    id: String,
    name: String,
    species: String,
    adopted_at: String,
    hunger: i32,
    happiness: i32,
    energy: i32,
    health: i32,
    #[serde(default = "default_stat_max")]
    cleanliness: i32,
    #[serde(default = "default_level")]
    level: i32,
    #[serde(default = "default_zero")]
    experience: i32,
    #[serde(default)]
    last_interacted_at: Option<String>,
}

fn default_stat_max() -> i32 {
    100
}

fn default_level() -> i32 {
    1
}

fn default_zero() -> i32 {
    0
}
