//! Optional local account allowance for all agent sessions. UTC start day.
//! Reserve before provider I/O. A crash conservatively retains the reservation.
use rusqlite::{Connection, TransactionBehavior, params};

use std::path::Path;

struct Limits {
    tokens: u64,

    usd_micros: Option<u64>,
}

pub(crate) struct Hold {
    db: Connection,
    id: i64,
    pub tokens: u64,
    pub cost: Option<u64>,
}

fn err(e: impl std::fmt::Display) -> String {
    format!("daily agent allowance: {e}")
}

impl Hold {
    pub fn reserve(dir: &Path, tokens: u64, cost: u64) -> Result<Option<Self>, String> {
        let bytes = match std::fs::read(dir.join("daily-budget.json")) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            other => other.map_err(err)?,
        };
        let obj: serde_json::Value = serde_json::from_slice(&bytes).map_err(err)?;
        let map = obj.as_object().ok_or_else(|| err("expected an object"))?;
        if map.keys().any(|s| !matches!(s.as_str(), "tokens" | "usd_micros")) {
            return Err(err("unknown daily budget field"));
        }
        let amount = |key: &str| {
            obj[key]
                .as_u64()
                .filter(|x| i64::try_from(*x).is_ok())
                .ok_or_else(|| err("expected a nonnegative integer limit"))
        };
        let limits = Limits {
            tokens: amount("tokens")?,
            usd_micros: map
                .contains_key("usd_micros")
                .then(|| amount("usd_micros"))
                .transpose()?,
        };
        let mut db = Connection::open(dir.join("daily-usage.sqlite3")).map_err(err)?;
        db.busy_timeout(std::time::Duration::from_secs(3)).map_err(err)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        tx.execute_batch("CREATE TABLE IF NOT EXISTS usage(id INTEGER PRIMARY KEY, day TEXT NOT NULL, tokens INTEGER NOT NULL, cost INTEGER NOT NULL, pending INTEGER NOT NULL); CREATE INDEX IF NOT EXISTS usage_day ON usage(day);").map_err(err)?;
        let (day, used, billed): (String, i64, i64) = tx
            .query_row(
                "SELECT date('now'),coalesce(sum(tokens),0),coalesce(sum(cost),0) FROM usage WHERE day=date('now')",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(err)?;
        let tokens = limits
            .tokens
            .saturating_sub(u64::try_from(used).map_err(err)?)
            .min(if tokens == 0 { u64::MAX } else { tokens });
        let billed = u64::try_from(billed).map_err(err)?;
        let cost = limits
            .usd_micros
            .map(|cap| cap.saturating_sub(billed).min(if cost == 0 { u64::MAX } else { cost }));
        if tokens == 0 || cost == Some(0) {
            return Err(err("exhausted or reserved by another session"));
        }
        tx.execute(
            "INSERT INTO usage(day,tokens,cost,pending) VALUES(?1,?2,?3,1)",
            params![
                day,
                i64::try_from(tokens).map_err(err)?,
                i64::try_from(cost.unwrap_or(0)).map_err(err)?
            ],
        )
        .map_err(err)?;
        let id = tx.last_insert_rowid();
        tx.commit().map_err(err)?;
        Ok(Some(Self { db, id, tokens, cost }))
    }
    pub fn settle(self, tokens: u64, cost: u64) -> Result<(), String> {
        let updated = self
            .db
            .execute(
                "UPDATE usage SET tokens=?1,cost=?2,pending=0 WHERE id=?3 AND pending=1",
                params![
                    i64::try_from(tokens).map_err(err)?,
                    i64::try_from(cost).map_err(err)?,
                    self.id
                ],
            )
            .map_err(err)?;
        if updated != 1 {
            return Err(err("reservation missing"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn daily_holds_survive_crashes_and_prevent_double_spend() {
        let d = std::env::temp_dir().join(format!(
            "storypnt-hold-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&d).unwrap();
        assert!(Hold::reserve(&d, 1, 1).unwrap().is_none());
        std::fs::write(d.join("daily-budget.json"), br#"{"tokens":100,"usd_micros":50}"#).unwrap();
        let a = Hold::reserve(&d, 85, 20).unwrap().unwrap();
        let b = Hold::reserve(&d, 80, 50).unwrap().unwrap();
        assert_eq!((b.tokens, b.cost), (15, Some(30)));
        drop(b);
        assert!(Hold::reserve(&d, 1, 1).is_err());
        a.settle(10, 5).unwrap();
        let c = Hold::reserve(&d, 0, 0).unwrap().unwrap();
        assert_eq!((c.tokens, c.cost), (75, Some(15)));
        drop(c);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
