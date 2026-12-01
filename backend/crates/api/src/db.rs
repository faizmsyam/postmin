//! SQLite pool, migrations, and the auto-provision of a personal workspace on signup.

use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Pool, Sqlite};
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

pub type Db = Pool<Sqlite>;

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub async fn connect(url: &str) -> Result<Db, sqlx::Error> {
    let opts = SqliteConnectOptions::from_str(url)?
        .create_if_missing(true)
        .foreign_keys(true)
        .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal)
        .busy_timeout(std::time::Duration::from_secs(5));
    let pool = SqlitePoolOptions::new()
        .max_connections(8)
        .connect_with(opts)
        .await?;
    sqlx::migrate!("./migrations").run(&pool).await?;
    Ok(pool)
}

/// Creates the workspace, the owner membership, and a starter environment in one tx.
/// Returns the new workspace id.
pub async fn provision_workspace(
    db: &Db,
    user_id: i64,
    name: &str,
    personal: bool,
) -> Result<i64, sqlx::Error> {
    let mut tx = db.begin().await?;
    let ws_id: i64 = sqlx::query_scalar(
        "INSERT INTO workspaces (name, personal, owner_id, created_at) VALUES (?, ?, ?, ?) \
         RETURNING id",
    )
    .bind(name)
    .bind(personal as i64)
    .bind(user_id)
    .bind(now())
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO workspace_members (workspace_id, user_id, role) VALUES (?, ?, 'owner')",
    )
    .bind(ws_id)
    .bind(user_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query("INSERT INTO environments (workspace_id, name, vars) VALUES (?, 'Local', '{}')")
        .bind(ws_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(ws_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn mem() -> Db {
        connect("sqlite::memory:").await.unwrap()
    }

    #[tokio::test]
    async fn migrations_apply_and_workspace_is_provisioned() {
        let db = mem().await;
        let uid: i64 = sqlx::query_scalar(
            "INSERT INTO users (email, password_hash, created_at) VALUES ('a@b.c', 'h', 0) RETURNING id",
        )
        .fetch_one(&db)
        .await
        .unwrap();

        let ws = provision_workspace(&db, uid, "Personal", true)
            .await
            .unwrap();
        let role: String = sqlx::query_scalar(
            "SELECT role FROM workspace_members WHERE workspace_id = ? AND user_id = ?",
        )
        .bind(ws)
        .bind(uid)
        .fetch_one(&db)
        .await
        .unwrap();
        assert_eq!(role, "owner");

        let envs: i64 =
            sqlx::query_scalar("SELECT count(*) FROM environments WHERE workspace_id = ?")
                .bind(ws)
                .fetch_one(&db)
                .await
                .unwrap();
        assert_eq!(envs, 1);
    }

    #[tokio::test]
    async fn email_is_case_insensitive_unique() {
        let db = mem().await;
        for e in ["A@B.C", "a@b.c"] {
            let r = sqlx::query(
                "INSERT INTO users (email, password_hash, created_at) VALUES (?, 'h', 0)",
            )
            .bind(e)
            .execute(&db)
            .await;
            if e == "a@b.c" {
                assert!(r.is_err(), "duplicate email must be rejected");
            } else {
                assert!(r.is_ok());
            }
        }
    }
}
