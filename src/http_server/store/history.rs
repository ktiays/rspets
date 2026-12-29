//! Battle history and win/loss statistics.

use super::{DbStore, queries::get_pet_by_id_locked};
use crate::http_server::models::{
    BattleLeaderboardEntry, BattleRecord, BattleSummary, PetBattleHistoryResponse,
};
use rusqlite::params;
use serde::Deserialize;

/// Reads only the turn count from a persisted battle state.
#[derive(Deserialize)]
struct PersistedTurns {
    #[serde(default)]
    turns: Vec<serde::de::IgnoredAny>,
}

/// Rounds to four decimal places so the JSON stays readable.
fn win_rate(wins: i64, finished: i64) -> f64 {
    if finished == 0 {
        return 0.0;
    }
    (wins as f64 / finished as f64 * 10_000.0).round() / 10_000.0
}

impl DbStore {
    /// Returns `None` when the pet does not exist.
    pub async fn pet_battle_history(
        &self,
        pet_id: &str,
        limit: u32,
        offset: u32,
    ) -> Option<PetBattleHistoryResponse> {
        let conn = self.conn.lock().await;
        get_pet_by_id_locked(&conn, pet_id).ok()??;

        let (total, finished, wins): (i64, i64, i64) = conn
            .query_row(
                "
                SELECT
                    COUNT(*),
                    COALESCE(SUM(winner_pet_id IS NOT NULL), 0),
                    COALESCE(SUM(winner_pet_id = ?1), 0)
                FROM battles
                WHERE challenger_pet_id = ?1 OR defender_pet_id = ?1
                ",
                [pet_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .ok()?;

        let mut stmt = conn
            .prepare(
                "
                SELECT
                    b.id, b.challenger_pet_id, b.defender_pet_id, b.winner_pet_id,
                    b.started_at, b.ended_at, b.battle_log, opponent.name
                FROM battles b
                LEFT JOIN pets opponent ON opponent.id = CASE
                    WHEN b.challenger_pet_id = ?1 THEN b.defender_pet_id
                    ELSE b.challenger_pet_id
                END
                WHERE b.challenger_pet_id = ?1 OR b.defender_pet_id = ?1
                ORDER BY b.started_at DESC, b.id
                LIMIT ?2 OFFSET ?3
                ",
            )
            .ok()?;
        let battles = stmt
            .query_map(params![pet_id, limit, offset], |row| {
                let challenger_pet_id: String = row.get(1)?;
                let defender_pet_id: String = row.get(2)?;
                let winner_pet_id: Option<String> = row.get(3)?;
                let battle_log: Option<String> = row.get(6)?;
                let opponent_pet_id = if challenger_pet_id == pet_id {
                    defender_pet_id.clone()
                } else {
                    challenger_pet_id.clone()
                };
                let result = match winner_pet_id.as_deref() {
                    None => "in_progress",
                    Some(winner) if winner == pet_id => "win",
                    Some(_) => "loss",
                };

                Ok(BattleSummary {
                    battle_id: row.get(0)?,
                    challenger_pet_id,
                    defender_pet_id,
                    opponent_pet_id,
                    opponent_name: row.get(7)?,
                    winner_pet_id,
                    result: result.to_string(),
                    turns: battle_log
                        .and_then(|log| serde_json::from_str::<PersistedTurns>(&log).ok())
                        .map_or(0, |state| state.turns.len() as i32),
                    started_at: row.get(4)?,
                    ended_at: row.get(5)?,
                })
            })
            .ok()?
            .collect::<Result<Vec<_>, _>>()
            .ok()?;

        Some(PetBattleHistoryResponse {
            pet_id: pet_id.to_string(),
            record: BattleRecord {
                total_battles: total,
                finished_battles: finished,
                wins,
                losses: finished - wins,
                in_progress: total - finished,
                win_rate: win_rate(wins, finished),
            },
            limit,
            offset,
            battles,
        })
    }

    /// Ranks pets by win rate over finished battles. Pets with fewer than
    /// `min_battles` finished battles are left out.
    pub async fn battle_leaderboard(
        &self,
        limit: u32,
        min_battles: u32,
    ) -> Vec<BattleLeaderboardEntry> {
        let conn = self.conn.lock().await;
        let Ok(mut stmt) = conn.prepare(
            "
            WITH participants AS (
                SELECT challenger_pet_id AS pet_id, winner_pet_id
                FROM battles WHERE winner_pet_id IS NOT NULL
                UNION ALL
                SELECT defender_pet_id AS pet_id, winner_pet_id
                FROM battles WHERE winner_pet_id IS NOT NULL
            )
            SELECT
                p.id, p.name, p.owner_id, p.level,
                SUM(participants.winner_pet_id = participants.pet_id) AS wins,
                COUNT(*) AS finished
            FROM participants
            INNER JOIN pets p ON p.id = participants.pet_id
            GROUP BY p.id
            HAVING COUNT(*) >= ?1
            ORDER BY
                CAST(SUM(participants.winner_pet_id = participants.pet_id) AS REAL) / COUNT(*) DESC,
                finished DESC,
                p.level DESC,
                p.id
            LIMIT ?2
            ",
        ) else {
            return Vec::new();
        };

        let rows = stmt.query_map(params![min_battles, limit], |row| {
            let wins: i64 = row.get(4)?;
            let finished: i64 = row.get(5)?;
            Ok(BattleLeaderboardEntry {
                rank: 0,
                pet_id: row.get(0)?,
                pet_name: row.get(1)?,
                owner_id: row.get(2)?,
                level: row.get(3)?,
                wins,
                losses: finished - wins,
                finished_battles: finished,
                win_rate: win_rate(wins, finished),
            })
        });
        let Ok(rows) = rows else {
            return Vec::new();
        };

        rows.filter_map(Result::ok)
            .enumerate()
            .map(|(index, mut entry)| {
                entry.rank = index as i32 + 1;
                entry
            })
            .collect()
    }
}
