mod advice;
mod battle;
mod battle_ai;
mod bootstrap;
mod data;
mod history;
mod pets;
mod queries;
#[cfg(test)]
mod tests;
mod users;

use rusqlite::Connection;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Mutex;

pub(crate) const PET_COLUMNS: &str = "
    id, name, species, owner_id, adopted_at,
    hunger, happiness, energy, health, cleanliness,
    level, experience, last_interacted_at, is_stray,
    species_template_id, element, rarity,
    iv_hp, iv_attack, iv_defense, iv_spatk, iv_spdef, iv_speed,
    ev_hp, ev_attack, ev_defense, ev_spatk, ev_spdef, ev_speed,
    daily_exp_gained, last_daily_reset,
    last_train_at, last_explore_at, last_play_at, last_groom_at,
    last_battle_at, last_gacha_at
";

pub struct DbStore {
    data_dir: PathBuf,
    conn: Arc<Mutex<Connection>>,
}

impl DbStore {
    pub fn new() -> Self {
        let data_dir = dirs::home_dir()
            .expect("unable to determine home directory")
            .join(".rspets");
        Self::new_in_dir(data_dir)
    }

    pub fn new_in_dir(data_dir: PathBuf) -> Self {
        std::fs::create_dir_all(&data_dir).expect("failed to create data directory");
        let db_path = data_dir.join("pets.db");
        let conn = Connection::open(&db_path).expect("failed to open sqlite database");
        conn.pragma_update(None, "foreign_keys", true)
            .expect("failed to enable foreign keys");

        Self {
            data_dir,
            conn: Arc::new(Mutex::new(conn)),
        }
    }
}
