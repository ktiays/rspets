use super::DbStore;
#[cfg(test)]
use super::queries::get_user_resource_locked;
use crate::http_server::models::User;
#[cfg(test)]
use crate::http_server::models::UserResource;
use rusqlite::{OptionalExtension, params};

impl DbStore {
    pub async fn create_user(&self, name: String) -> User {
        let user = User {
            id: uuid::Uuid::new_v4().to_string(),
            name,
            created_at: chrono::Utc::now().to_rfc3339(),
        };

        let conn = self.conn.lock().await;
        let _ = conn.execute(
            "INSERT INTO users (id, name, created_at) VALUES (?1, ?2, ?3)",
            params![&user.id, &user.name, &user.created_at],
        );

        user
    }

    pub async fn list_users(&self) -> Vec<User> {
        let conn = self.conn.lock().await;
        let mut stmt = conn
            .prepare("SELECT id, name, created_at FROM users ORDER BY created_at")
            .expect("failed to prepare user query");

        let rows = stmt
            .query_map([], |row| {
                Ok(User {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    created_at: row.get(2)?,
                })
            })
            .expect("failed to list users");

        rows.filter_map(|row| row.ok()).collect()
    }

    pub async fn get_user(&self, id: &str) -> Option<User> {
        let conn = self.conn.lock().await;
        conn.query_row(
            "SELECT id, name, created_at FROM users WHERE id = ?1",
            [id],
            |row| {
                Ok(User {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    created_at: row.get(2)?,
                })
            },
        )
        .optional()
        .unwrap_or_default()
    }

    pub async fn update_user(&self, id: &str, name: String) -> Option<User> {
        let conn = self.conn.lock().await;
        let updated = conn
            .execute(
                "UPDATE users SET name = ?1 WHERE id = ?2",
                params![name, id],
            )
            .unwrap_or_default();

        if updated == 0 {
            return None;
        }

        drop(conn);
        self.get_user(id).await
    }

    pub async fn delete_user(&self, id: &str) -> bool {
        let conn = self.conn.lock().await;
        let _ = conn.execute(
            "UPDATE pets SET owner_id = NULL, is_stray = 1 WHERE owner_id = ?1",
            [id],
        );

        conn.execute("DELETE FROM users WHERE id = ?1", [id])
            .unwrap_or_default()
            > 0
    }

    #[cfg(test)]
    pub async fn get_user_resource(&self, user_id: &str) -> Option<UserResource> {
        let conn = self.conn.lock().await;
        get_user_resource_locked(&conn, user_id).unwrap_or_default()
    }
}
