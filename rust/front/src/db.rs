use rusqlite::{params, Connection};

pub struct KeyRow {
    pub id: i64,
    pub name: String,
    pub prefix: String,
    pub created_at: f64,
    pub last_used: Option<f64>,
    pub disabled: bool,
    pub requests_24h: i64,
    pub tokens_24h: i64,
    pub tokens_7d: i64,
    pub requests_total: i64,
    pub tokens_total: i64,
}

pub struct RecentRow {
    pub ts: f64,
    pub name: String,
    pub gateway: String,
    pub model: String,
    pub status: Option<i64>,
    pub streamed: bool,
    pub prompt: Option<i64>,
    pub completion: Option<i64>,
    pub latency_ms: Option<i64>,
}

pub fn init(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA busy_timeout=5000;
         CREATE TABLE IF NOT EXISTS keys (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             name TEXT NOT NULL,
             token_sha TEXT NOT NULL UNIQUE,
             prefix TEXT NOT NULL,
             created_at REAL NOT NULL,
             last_used REAL,
             disabled INTEGER NOT NULL DEFAULT 0
         );
         CREATE TABLE IF NOT EXISTS requests (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             key_id INTEGER NOT NULL,
             ts REAL NOT NULL,
             gateway TEXT NOT NULL,
             model TEXT,
             path TEXT NOT NULL,
             status INTEGER,
             streamed INTEGER NOT NULL DEFAULT 0,
             prompt_tokens INTEGER,
             completion_tokens INTEGER,
             latency_ms INTEGER,
             client_ip TEXT
         );
         CREATE INDEX IF NOT EXISTS idx_req_key_ts ON requests(key_id, ts);
         CREATE INDEX IF NOT EXISTS idx_req_ts ON requests(ts);",
    )
}

pub fn sha_hex(token: &str) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(token.as_bytes()))
}

pub fn lookup_key(conn: &Connection, token: &str) -> Option<(i64, String)> {
    let sha = sha_hex(token);
    conn.query_row(
        "SELECT id, name FROM keys WHERE token_sha=?1 AND disabled=0",
        params![sha],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .ok()
}

pub fn create_key(conn: &Connection, name: &str, token: &str, now: f64) -> rusqlite::Result<i64> {
    conn.execute(
        "INSERT INTO keys(name, token_sha, prefix, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![name, sha_hex(token), &token[..token.len().min(13)], now],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn record(
    conn: &Connection,
    key_id: i64,
    ts: f64,
    gateway: &str,
    model: Option<&str>,
    path: &str,
    status: Option<u16>,
    streamed: bool,
    prompt: Option<i64>,
    completion: Option<i64>,
    latency_ms: i64,
    ip: &str,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO requests(key_id, ts, gateway, model, path, status, streamed, prompt_tokens, completion_tokens, latency_ms, client_ip)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
        params![key_id, ts, gateway, model, path, status, streamed as i64, prompt, completion, latency_ms, ip],
    )?;
    conn.execute("UPDATE keys SET last_used=?1 WHERE id=?2", params![ts, key_id])?;
    Ok(())
}

pub fn keys_with_stats(conn: &Connection, now: f64) -> rusqlite::Result<Vec<KeyRow>> {
    let day = now - 86_400.0;
    let week = now - 7.0 * 86_400.0;
    let mut out = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT id, name, prefix, created_at, last_used, disabled FROM keys ORDER BY id DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, f64>(3)?,
            r.get::<_, Option<f64>>(4)?,
            r.get::<_, i64>(5)?,
        ))
    })?;
    for row in rows {
        let (id, name, prefix, created_at, last_used, disabled) = row?;
        let (r24, t24): (i64, Option<i64>) = conn.query_row(
            "SELECT count(*), coalesce(sum(prompt_tokens)+sum(completion_tokens),0)
             FROM requests WHERE key_id=?1 AND ts>=?2",
            params![id, day],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let t7: Option<i64> = conn.query_row(
            "SELECT coalesce(sum(prompt_tokens)+sum(completion_tokens),0) FROM requests WHERE key_id=?1 AND ts>=?2",
            params![id, week],
            |r| Ok(r.get(0)?),
        )?;
        let (rt, tt): (i64, Option<i64>) = conn.query_row(
            "SELECT count(*), coalesce(sum(prompt_tokens)+sum(completion_tokens),0) FROM requests WHERE key_id=?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        out.push(KeyRow {
            id,
            name,
            prefix,
            created_at,
            last_used,
            disabled: disabled != 0,
            requests_24h: r24,
            tokens_24h: t24.unwrap_or(0),
            tokens_7d: t7.unwrap_or(0),
            requests_total: rt,
            tokens_total: tt.unwrap_or(0),
        });
    }
    Ok(out)
}

pub fn recent(conn: &Connection, limit: i64) -> rusqlite::Result<Vec<RecentRow>> {
    let mut stmt = conn.prepare(
        "SELECT r.ts, k.name, r.gateway, coalesce(r.model,'-'), r.status, r.streamed,
                r.prompt_tokens, r.completion_tokens, r.latency_ms
         FROM requests r JOIN keys k ON k.id=r.key_id ORDER BY r.id DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map(params![limit], |r| {
        Ok(RecentRow {
            ts: r.get(0)?,
            name: r.get(1)?,
            gateway: r.get(2)?,
            model: r.get(3)?,
            status: r.get(4)?,
            streamed: r.get::<_, i64>(5)? != 0,
            prompt: r.get(6)?,
            completion: r.get(7)?,
            latency_ms: r.get(8)?,
        })
    })?;
    rows.collect()
}

pub fn count(conn: &Connection, table: &str) -> i64 {
    conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
        .unwrap_or(0)
}

pub fn toggle(conn: &Connection, id: i64) -> rusqlite::Result<bool> {
    conn.execute("UPDATE keys SET disabled = 1 - disabled WHERE id=?1", params![id])?;
    let d: i64 = conn.query_row("SELECT disabled FROM keys WHERE id=?1", params![id], |r| r.get(0))?;
    Ok(d != 0)
}

pub fn delete(conn: &Connection, id: i64) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM requests WHERE key_id=?1", params![id])?;
    conn.execute("DELETE FROM keys WHERE id=?1", params![id])?;
    Ok(())
}
