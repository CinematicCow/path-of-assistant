//! Port of backend/app/sessions.py.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, Row, Transaction, TransactionBehavior, params};
use serde::{Serialize, Serializer};
use serde_json::{Map, Value};
use uuid::Uuid;

/// Longest auto-generated session title, in characters, before the ellipsis.
pub const TITLE_MAX_CHARS: usize = 46;

const DEFAULT_TITLE: &str = "New Build Session";
const TURKISH_DEFAULT_TITLE: &str = "Yeni Build Oturumu";
const GENERAL_ENV_KEY: &str = "general";
const GENERAL_ENV_TITLE: &str = "General";
const MAX_PASSIVE_NODES: usize = 30;
const MAX_EQUIPPED_ITEMS: usize = 15;
const MAX_ITEM_MODS: usize = 8;

/// Largest session list returned, newest first.
const MAX_LISTED_SESSIONS: usize = 500;
/// Largest message list returned for one session; the newest messages are kept.
const MAX_MESSAGES_PER_SESSION: usize = 2000;
/// Wait for another writer to release the SQLite lock, in milliseconds.
const BUSY_TIMEOUT_MILLIS: u64 = 5_000;
/// Upper bound when reading a table's column list from PRAGMA table_info.
const MAX_TABLE_COLUMNS: usize = 256;
const EMPTY_JSON_ARRAY: &str = "[]";

const SCHEMA_SQL: &str = "
CREATE TABLE IF NOT EXISTS sessions (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    env_key TEXT NOT NULL DEFAULT 'general',
    env_title TEXT NOT NULL DEFAULT 'General',
    loaded_build_json TEXT NOT NULL DEFAULT '',
    character_memory TEXT NOT NULL,
    agy_conversation_id TEXT NOT NULL DEFAULT '',
    agy_context_hash TEXT NOT NULL DEFAULT '',
    created_at REAL NOT NULL,
    updated_at REAL NOT NULL
);
CREATE TABLE IF NOT EXISTS messages (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL,
    role TEXT NOT NULL,
    content TEXT NOT NULL,
    sources_json TEXT NOT NULL DEFAULT '[]',
    comparisons_json TEXT NOT NULL DEFAULT '[]',
    created_at REAL NOT NULL,
    FOREIGN KEY (session_id) REFERENCES sessions(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_messages_session ON messages(session_id, created_at);
";

/// Columns added to old `sessions.db` files. Names are constants, never user input.
const SESSION_MIGRATION_COLUMNS: [(&str, &str); 5] = [
    ("env_key", "TEXT NOT NULL DEFAULT 'general'"),
    ("env_title", "TEXT NOT NULL DEFAULT 'General'"),
    ("loaded_build_json", "TEXT NOT NULL DEFAULT ''"),
    ("agy_conversation_id", "TEXT NOT NULL DEFAULT ''"),
    ("agy_context_hash", "TEXT NOT NULL DEFAULT ''"),
];

/// Columns added to old `messages` tables. Names are constants, never user input.
const MESSAGE_MIGRATION_COLUMNS: [(&str, &str); 1] =
    [("comparisons_json", "TEXT NOT NULL DEFAULT '[]'")];

const INSERT_SESSION_SQL: &str = "
INSERT INTO sessions
  (id, title, env_key, env_title, loaded_build_json, character_memory, created_at, updated_at)
VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
";

const UPDATE_SESSION_SQL: &str = "
UPDATE sessions
SET title = ?1, env_key = ?2, env_title = ?3, loaded_build_json = ?4,
    character_memory = ?5, updated_at = ?6
WHERE id = ?7
";

const INSERT_MESSAGE_SQL: &str = "
INSERT INTO messages (id, session_id, role, content, sources_json, comparisons_json, created_at)
VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
";

const SELECT_MESSAGES_SQL: &str = "
SELECT id, role, content, sources_json, comparisons_json, created_at
FROM (
    SELECT id, role, content, sources_json, comparisons_json, created_at
    FROM messages WHERE session_id = ?1 ORDER BY created_at DESC LIMIT ?2
)
ORDER BY created_at ASC
";

const LIST_SESSIONS_SQL: &str = "
SELECT * FROM sessions ORDER BY updated_at DESC LIMIT ?1
";

const SELECT_SESSION_SQL: &str = "SELECT * FROM sessions WHERE id = ?1 LIMIT 1";

const LATEST_BUILD_SQL: &str = "
SELECT loaded_build_json FROM sessions
WHERE env_key = ?1 AND loaded_build_json != ''
ORDER BY updated_at DESC LIMIT 1
";

#[derive(Debug)]
pub enum SessionError {
    Sqlite(rusqlite::Error),
    Io(std::io::Error),
    Json(serde_json::Error),
    InvalidId,
    InvalidPath,
    Clock,
    Invariant(&'static str),
}

impl fmt::Display for SessionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sqlite(error) => write!(formatter, "sqlite error: {error}"),
            Self::Io(error) => write!(formatter, "io error: {error}"),
            Self::Json(error) => write!(formatter, "json error: {error}"),
            Self::InvalidId => formatter.write_str("session id must not be empty"),
            Self::InvalidPath => formatter.write_str("database path must not be empty"),
            Self::Clock => formatter.write_str("system clock is before the unix epoch"),
            Self::Invariant(message) => write!(formatter, "invariant violated: {message}"),
        }
    }
}

impl std::error::Error for SessionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Sqlite(error) => Some(error),
            Self::Io(error) => Some(error),
            Self::Json(error) => Some(error),
            Self::InvalidId | Self::InvalidPath | Self::Clock | Self::Invariant(_) => None,
        }
    }
}

impl From<rusqlite::Error> for SessionError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

impl From<std::io::Error> for SessionError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<serde_json::Error> for SessionError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

/// SQLite session store. One connection guarded by a mutex, so the store is
/// `Send + Sync` for shared use by the app.
pub struct SessionStore {
    connection: Mutex<Connection>,
    db_path: PathBuf,
}

impl SessionStore {
    pub fn new(db_path: &Path) -> Result<Self, SessionError> {
        if db_path.as_os_str().is_empty() {
            return Err(SessionError::InvalidPath);
        }
        if let Some(parent) = db_path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        let connection = Connection::open(db_path)?;
        // Foreign keys are per connection. The busy timeout waits for another
        // process instead of failing at once with "database is locked".
        connection.execute_batch("PRAGMA foreign_keys = ON;")?;
        connection.busy_timeout(Duration::from_millis(BUSY_TIMEOUT_MILLIS))?;
        init_schema(&connection)?;
        let store = Self {
            connection: Mutex::new(connection),
            db_path: db_path.to_path_buf(),
        };
        debug_assert_eq!(store.db_path.as_path(), db_path);
        debug_assert!(store.db_path.as_os_str().len() < 4096);
        Ok(store)
    }

    pub fn path(&self) -> &Path {
        debug_assert!(!self.db_path.as_os_str().is_empty());
        self.db_path.as_path()
    }

    fn lock_connection(&self) -> Result<MutexGuard<'_, Connection>, SessionError> {
        // A poisoned mutex means another thread panicked mid-write, so the
        // connection state is unknown.
        match self.connection.lock() {
            Ok(guard) => Ok(guard),
            Err(_) => Err(SessionError::Invariant("connection mutex poisoned")),
        }
    }

    pub fn list_sessions(&self) -> Result<Vec<Session>, SessionError> {
        let raws = {
            let connection = self.lock_connection()?;
            let mut statement = connection.prepare(LIST_SESSIONS_SQL)?;
            let mut rows = statement.query(params![MAX_LISTED_SESSIONS as i64])?;
            let mut raws = Vec::new();
            while raws.len() < MAX_LISTED_SESSIONS {
                let Some(row) = rows.next()? else {
                    break;
                };
                raws.push(SessionRow::read(row)?);
            }
            raws
        };
        debug_assert!(raws.len() <= MAX_LISTED_SESSIONS);
        let mut sessions = Vec::with_capacity(raws.len());
        for raw in raws {
            sessions.push(self.to_session(raw, SessionLoad::SUMMARY)?);
        }
        debug_assert!(sessions.iter().all(|session| session.messages.is_none()));
        debug_assert!(
            sessions
                .iter()
                .all(|session| session.loaded_build == LoadedBuild::Absent)
        );
        Ok(sessions)
    }

    pub fn get_latest_build_for_env(&self, env_key: &str) -> Result<Option<Value>, SessionError> {
        if env_key.is_empty() || env_key == GENERAL_ENV_KEY {
            return Ok(None);
        }
        let raw = {
            let connection = self.lock_connection()?;
            connection
                .query_row(LATEST_BUILD_SQL, params![env_key], |row| {
                    row.get::<_, String>(0)
                })
                .optional()?
        };
        let Some(raw) = raw else {
            return Ok(None);
        };
        if raw.is_empty() {
            return Ok(None);
        }
        match serde_json::from_str(&raw) {
            Ok(build) => Ok(Some(build)),
            // Malformed stored JSON means "no build", as in the Python store.
            Err(_) => Ok(None),
        }
    }

    pub fn create_session(&self, draft: SessionDraft) -> Result<Session, SessionError> {
        let SessionDraft {
            title,
            character_memory,
            env_key,
            env_title,
            loaded_build,
        } = draft;
        let now = now_seconds()?;
        let session_id = Uuid::new_v4().to_string();
        debug_assert!(!session_id.is_empty());

        let loaded_build = match loaded_build {
            Some(build) => Some(build),
            None if !env_key.is_empty() && env_key != GENERAL_ENV_KEY => {
                self.get_latest_build_for_env(&env_key)?
            }
            None => None,
        };
        let build_json = encode_build(loaded_build.as_ref())?;
        let memory = merge_memory(character_memory.as_ref());
        let memory_json = serde_json::to_string(&memory)?;
        let stored_title = title.trim();
        let stored_title = if stored_title.is_empty() {
            DEFAULT_TITLE.to_string()
        } else {
            stored_title.to_string()
        };
        let env_key = non_empty_or(env_key, GENERAL_ENV_KEY);
        let env_title = non_empty_or(env_title, GENERAL_ENV_TITLE);

        {
            let connection = self.lock_connection()?;
            connection.execute(
                INSERT_SESSION_SQL,
                params![
                    session_id,
                    stored_title,
                    env_key,
                    env_title,
                    build_json,
                    memory_json,
                    now,
                    now
                ],
            )?;
        }
        let created = self
            .get_session(&session_id, SessionLoad::DETAIL)?
            .ok_or(SessionError::Invariant("created session must be readable"))?;
        debug_assert_eq!(created.has_build, !build_json.is_empty());
        debug_assert!(!created.title.is_empty());
        Ok(created)
    }

    pub fn get_session(
        &self,
        session_id: &str,
        load: SessionLoad,
    ) -> Result<Option<Session>, SessionError> {
        validate_id(session_id)?;
        let raw = {
            let connection = self.lock_connection()?;
            read_session_row(&connection, session_id)?
        };
        match raw {
            Some(raw) => Ok(Some(self.to_session(raw, load)?)),
            None => Ok(None),
        }
    }

    pub fn update_session(
        &self,
        session_id: &str,
        update: SessionUpdate,
    ) -> Result<Option<Session>, SessionError> {
        validate_id(session_id)?;
        let now = now_seconds()?;
        {
            let mut connection = self.lock_connection()?;
            let transaction =
                connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let Some(existing) = read_session_row(&transaction, session_id)? else {
                return Ok(None);
            };
            let columns = session_columns(&existing, update, now)?;
            write_session_columns(&transaction, session_id, &columns)?;
            transaction.commit()?;
        }
        self.get_session(session_id, SessionLoad::DETAIL)
    }

    pub fn delete_session(&self, session_id: &str) -> Result<bool, SessionError> {
        validate_id(session_id)?;
        let mut connection = self.lock_connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        // Old messages tables can lack the foreign key cascade, so delete the
        // child rows explicitly in the same transaction.
        transaction.execute(
            "DELETE FROM messages WHERE session_id = ?1",
            params![session_id],
        )?;
        let affected =
            transaction.execute("DELETE FROM sessions WHERE id = ?1", params![session_id])?;
        debug_assert!(affected <= 1);
        if affected > 1 {
            return Err(SessionError::Invariant("session id must be unique"));
        }
        transaction.commit()?;
        Ok(affected == 1)
    }

    pub fn set_agy_state(
        &self,
        session_id: &str,
        conversation_id: &str,
        context_hash: &str,
    ) -> Result<(), SessionError> {
        validate_id(session_id)?;
        let connection = self.lock_connection()?;
        let affected = connection.execute(
            "UPDATE sessions SET agy_conversation_id = ?1, agy_context_hash = ?2 WHERE id = ?3",
            params![conversation_id, context_hash, session_id],
        )?;
        debug_assert!(affected <= 1);
        if affected != 1 {
            return Err(SessionError::Invariant("agy state session must exist"));
        }
        Ok(())
    }

    pub fn clear_agy_state(&self, session_id: &str) -> Result<(), SessionError> {
        self.set_agy_state(session_id, "", "")
    }

    pub fn get_messages(&self, session_id: &str) -> Result<Vec<Message>, SessionError> {
        validate_id(session_id)?;
        let connection = self.lock_connection()?;
        let mut statement = connection.prepare(SELECT_MESSAGES_SQL)?;
        let mut rows = statement.query(params![session_id, MAX_MESSAGES_PER_SESSION as i64])?;
        let mut messages = Vec::new();
        while messages.len() < MAX_MESSAGES_PER_SESSION {
            let Some(row) = rows.next()? else {
                break;
            };
            let sources_json = column_text_or(row, "sources_json", EMPTY_JSON_ARRAY)?;
            let comparisons_json = column_text_or(row, "comparisons_json", EMPTY_JSON_ARRAY)?;
            messages.push(Message {
                id: row.get(0)?,
                role: row.get(1)?,
                content: row.get(2)?,
                sources: parse_stored_json(&sources_json),
                comparisons: parse_stored_json(&comparisons_json),
                created_at: row.get(5)?,
            });
        }
        debug_assert!(messages.len() <= MAX_MESSAGES_PER_SESSION);
        Ok(messages)
    }

    pub fn append_message(
        &self,
        session_id: &str,
        role: &str,
        content: &str,
        sources: &[Value],
        comparisons: &[Value],
    ) -> Result<Message, SessionError> {
        validate_id(session_id)?;
        let now = now_seconds()?;
        let message_id = Uuid::new_v4().to_string();
        debug_assert!(!message_id.is_empty());
        let sources_json = serde_json::to_string(sources)?;
        let comparisons_json = serde_json::to_string(comparisons)?;
        let sources_value = Value::Array(sources.to_vec());
        let comparisons_value = Value::Array(comparisons.to_vec());

        {
            let mut connection = self.lock_connection()?;
            let transaction =
                connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
            transaction.execute(
                INSERT_MESSAGE_SQL,
                params![
                    message_id,
                    session_id,
                    role,
                    content,
                    sources_json,
                    comparisons_json,
                    now
                ],
            )?;
            let affected = transaction.execute(
                "UPDATE sessions SET updated_at = ?1 WHERE id = ?2",
                params![now, session_id],
            )?;
            // A message row for a missing session would be orphaned and invisible.
            if affected != 1 {
                return Err(SessionError::Invariant(
                    "appended message session must exist",
                ));
            }
            transaction.commit()?;
        }

        Ok(Message {
            id: message_id,
            role: role.to_string(),
            content: content.to_string(),
            sources: sources_value,
            comparisons: comparisons_value,
            created_at: now,
        })
    }

    pub fn merge_auto_memory(
        &self,
        session_id: &str,
        auto: AutoMemory,
    ) -> Result<Option<Session>, SessionError> {
        validate_id(session_id)?;
        let now = now_seconds()?;
        let changed = {
            let mut connection = self.lock_connection()?;
            let transaction =
                connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let Some(existing) = read_session_row(&transaction, session_id)? else {
                return Ok(None);
            };
            let Value::Object(mut memory) = merge_character_memory(&existing.character_memory)
            else {
                return Err(SessionError::Invariant("session memory must be an object"));
            };
            let mut changed = false;
            changed |= merge_memory_scalars(&mut memory, &auto);
            if let Some(nodes) = &auto.passive_nodes {
                changed |= merge_passive_nodes(&mut memory, nodes);
            }
            if let Some(items) = &auto.parsed_items {
                changed |= merge_equipped_items(&mut memory, items);
            }
            let new_title = auto_title(
                &existing.title,
                auto.user_text_for_title.as_deref(),
                &mut changed,
            );
            if changed {
                let update = SessionUpdate {
                    title: new_title,
                    character_memory: Some(Value::Object(memory)),
                    ..SessionUpdate::default()
                };
                let columns = session_columns(&existing, update, now)?;
                write_session_columns(&transaction, session_id, &columns)?;
            }
            transaction.commit()?;
            changed
        };
        if changed {
            self.get_session(session_id, SessionLoad::DETAIL)
        } else {
            self.get_session(session_id, SessionLoad::SUMMARY)
        }
    }

    fn to_session(&self, row: SessionRow, load: SessionLoad) -> Result<Session, SessionError> {
        let character_memory = merge_character_memory(&row.character_memory);
        let has_build = !row.loaded_build_json.is_empty();
        let loaded_build = if !load.include_build {
            LoadedBuild::Absent
        } else if row.loaded_build_json.is_empty() {
            LoadedBuild::Missing
        } else {
            match serde_json::from_str(&row.loaded_build_json) {
                Ok(build) => LoadedBuild::Present(build),
                // Malformed JSON keeps has_build true and exposes a null build.
                Err(_) => LoadedBuild::Missing,
            }
        };
        let messages = if load.include_messages {
            Some(self.get_messages(&row.id)?)
        } else {
            None
        };
        let session = Session {
            id: row.id,
            title: row.title,
            env_key: non_empty_or(row.env_key, GENERAL_ENV_KEY),
            env_title: non_empty_or(row.env_title, GENERAL_ENV_TITLE),
            has_build,
            character_memory,
            agy_conversation_id: row.agy_conversation_id,
            agy_context_hash: row.agy_context_hash,
            created_at: row.created_at,
            updated_at: row.updated_at,
            loaded_build,
            messages,
        };
        debug_assert!(!session.env_key.is_empty());
        debug_assert!(!session.env_title.is_empty());
        Ok(session)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SessionDraft {
    pub title: String,
    pub character_memory: Option<Value>,
    pub env_key: String,
    pub env_title: String,
    pub loaded_build: Option<Value>,
}

impl Default for SessionDraft {
    fn default() -> Self {
        Self {
            title: DEFAULT_TITLE.to_string(),
            character_memory: None,
            env_key: GENERAL_ENV_KEY.to_string(),
            env_title: GENERAL_ENV_TITLE.to_string(),
            loaded_build: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SessionUpdate {
    pub title: Option<String>,
    pub character_memory: Option<Value>,
    pub env_key: Option<String>,
    pub env_title: Option<String>,
    pub loaded_build: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct AutoMemory {
    pub class_name: Option<String>,
    pub ascendancy: Option<String>,
    pub passive_nodes: Option<Vec<String>>,
    pub parsed_items: Option<Vec<Value>>,
    pub user_text_for_title: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionLoad {
    pub include_messages: bool,
    pub include_build: bool,
}

impl SessionLoad {
    pub const SUMMARY: Self = Self {
        include_messages: false,
        include_build: false,
    };
    pub const BUILD: Self = Self {
        include_messages: false,
        include_build: true,
    };
    pub const MESSAGES: Self = Self {
        include_messages: true,
        include_build: false,
    };
    pub const DETAIL: Self = Self {
        include_messages: true,
        include_build: true,
    };
}

impl Default for SessionLoad {
    fn default() -> Self {
        Self::DETAIL
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Session {
    pub id: String,
    pub title: String,
    pub env_key: String,
    pub env_title: String,
    pub has_build: bool,
    pub character_memory: Value,
    pub agy_conversation_id: String,
    pub agy_context_hash: String,
    pub created_at: f64,
    pub updated_at: f64,
    #[serde(skip_serializing_if = "LoadedBuild::is_absent")]
    pub loaded_build: LoadedBuild,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub messages: Option<Vec<Message>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Message {
    pub id: String,
    pub role: String,
    pub content: String,
    pub sources: Value,
    pub comparisons: Value,
    pub created_at: f64,
}

/// `loaded_build` has three states: left out of list rows, null, or parsed JSON.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum LoadedBuild {
    #[default]
    Absent,
    Missing,
    Present(Value),
}

impl LoadedBuild {
    fn is_absent(&self) -> bool {
        matches!(self, Self::Absent)
    }
}

impl Serialize for LoadedBuild {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            Self::Absent | Self::Missing => serializer.serialize_none(),
            Self::Present(value) => value.serialize(serializer),
        }
    }
}

struct SessionRow {
    id: String,
    title: String,
    env_key: String,
    env_title: String,
    loaded_build_json: String,
    character_memory: String,
    agy_conversation_id: String,
    agy_context_hash: String,
    created_at: f64,
    updated_at: f64,
}

impl SessionRow {
    fn read(row: &Row<'_>) -> Result<Self, SessionError> {
        let session = Self {
            id: row.get("id")?,
            title: row.get("title")?,
            env_key: column_text(row, "env_key")?,
            env_title: column_text(row, "env_title")?,
            loaded_build_json: column_text(row, "loaded_build_json")?,
            character_memory: column_text(row, "character_memory")?,
            agy_conversation_id: column_text(row, "agy_conversation_id")?,
            agy_context_hash: column_text(row, "agy_context_hash")?,
            created_at: row.get("created_at")?,
            updated_at: row.get("updated_at")?,
        };
        Ok(session)
    }
}

fn read_session_row(
    connection: &Connection,
    session_id: &str,
) -> Result<Option<SessionRow>, SessionError> {
    debug_assert!(!session_id.is_empty());
    let mut statement = connection.prepare(SELECT_SESSION_SQL)?;
    let mut rows = statement.query(params![session_id])?;
    let raw = match rows.next()? {
        Some(row) => Some(SessionRow::read(row)?),
        None => None,
    };
    // The primary key allows at most one row.
    debug_assert!(rows.next()?.is_none());
    Ok(raw)
}

struct SessionColumns {
    title: String,
    env_key: String,
    env_title: String,
    loaded_build_json: String,
    character_memory: String,
    updated_at: f64,
}

fn session_columns(
    existing: &SessionRow,
    update: SessionUpdate,
    now: f64,
) -> Result<SessionColumns, SessionError> {
    debug_assert!(now >= 0.0);
    let title = match update.title {
        Some(title) if !title.trim().is_empty() => title.trim().to_string(),
        _ => existing.title.clone(),
    };
    let character_memory = match update.character_memory {
        Some(memory) => serde_json::to_string(&merge_memory(Some(&memory)))?,
        // Keep the raw text: normalizing malformed legacy JSON would destroy it.
        None => existing.character_memory.clone(),
    };
    let loaded_build_json = match update.loaded_build {
        Some(build) => encode_build(Some(&build))?,
        None => existing.loaded_build_json.clone(),
    };
    let columns = SessionColumns {
        title,
        env_key: update.env_key.unwrap_or_else(|| existing.env_key.clone()),
        env_title: update
            .env_title
            .unwrap_or_else(|| existing.env_title.clone()),
        loaded_build_json,
        character_memory,
        updated_at: now,
    };
    debug_assert!(!columns.title.is_empty());
    debug_assert!(columns.updated_at >= 0.0);
    Ok(columns)
}

fn write_session_columns(
    connection: &Connection,
    session_id: &str,
    columns: &SessionColumns,
) -> Result<(), SessionError> {
    debug_assert!(!session_id.is_empty());
    debug_assert!(!columns.title.is_empty());
    let affected = connection.execute(
        UPDATE_SESSION_SQL,
        params![
            columns.title,
            columns.env_key,
            columns.env_title,
            columns.loaded_build_json,
            columns.character_memory,
            columns.updated_at,
            session_id
        ],
    )?;
    debug_assert!(affected <= 1);
    if affected != 1 {
        return Err(SessionError::Invariant("updated session row must exist"));
    }
    Ok(())
}

fn init_schema(connection: &Connection) -> Result<(), SessionError> {
    // One immediate transaction: a crash leaves either the old schema or the
    // fully migrated one, and concurrent openers serialize instead of racing.
    let transaction = Transaction::new_unchecked(connection, TransactionBehavior::Immediate)?;
    transaction.execute_batch(SCHEMA_SQL)?;
    migrate_columns(&transaction, "sessions", &SESSION_MIGRATION_COLUMNS)?;
    migrate_columns(&transaction, "messages", &MESSAGE_MIGRATION_COLUMNS)?;
    transaction.commit()?;
    Ok(())
}

fn migrate_columns(
    connection: &Connection,
    table: &str,
    columns: &[(&str, &str)],
) -> Result<(), SessionError> {
    debug_assert!(!table.is_empty());
    debug_assert!(!columns.is_empty());
    let existing = table_columns(connection, table)?;
    for (name, definition) in columns {
        if existing.contains(*name) {
            continue;
        }
        // Table and column names are module constants, never user input.
        let statement = format!("ALTER TABLE {table} ADD COLUMN {name} {definition}");
        match connection.execute_batch(&statement) {
            Ok(()) => {}
            // A concurrent opener can add the column between the check and ALTER.
            Err(error) if is_duplicate_column(&error) => {}
            Err(error) => return Err(SessionError::Sqlite(error)),
        }
    }
    Ok(())
}

fn is_duplicate_column(error: &rusqlite::Error) -> bool {
    match error {
        rusqlite::Error::SqliteFailure(_, Some(message)) => {
            message.contains("duplicate column name")
        }
        _ => false,
    }
}

fn table_columns(connection: &Connection, table: &str) -> Result<HashSet<String>, SessionError> {
    debug_assert!(!table.is_empty());
    let pragma = format!("PRAGMA table_info({table})");
    let mut statement = connection.prepare(&pragma)?;
    let mut rows = statement.query([])?;
    let mut columns = HashSet::new();
    while columns.len() < MAX_TABLE_COLUMNS {
        let Some(row) = rows.next()? else {
            break;
        };
        columns.insert(row.get::<_, String>(1)?);
    }
    debug_assert!(columns.len() <= MAX_TABLE_COLUMNS);
    Ok(columns)
}

fn column_text(row: &Row<'_>, name: &str) -> Result<String, SessionError> {
    column_text_or(row, name, "")
}

/// Reads a text column; missing, NULL and non-text values use `fallback`.
fn column_text_or(row: &Row<'_>, name: &str, fallback: &str) -> Result<String, SessionError> {
    debug_assert!(!name.is_empty());
    match row.get::<_, Option<String>>(name) {
        Ok(Some(text)) => Ok(text),
        Ok(None) => Ok(fallback.to_string()),
        // Old rows can predate a column; the Python store treats it as the fallback.
        Err(rusqlite::Error::InvalidColumnName(_)) => Ok(fallback.to_string()),
        // A corrupted row can hold a non-text value; Python falls back too.
        Err(rusqlite::Error::InvalidColumnType(..)) => Ok(fallback.to_string()),
        Err(error) => Err(SessionError::Sqlite(error)),
    }
}

fn validate_id(session_id: &str) -> Result<(), SessionError> {
    if session_id.trim().is_empty() {
        return Err(SessionError::InvalidId);
    }
    debug_assert!(!session_id.is_empty());
    Ok(())
}

fn now_seconds() -> Result<f64, SessionError> {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| SessionError::Clock)?;
    let seconds = elapsed.as_secs_f64();
    debug_assert!(seconds.is_finite());
    debug_assert!(seconds >= 0.0);
    Ok(seconds)
}

fn non_empty_or(value: String, fallback: &str) -> String {
    debug_assert!(!fallback.is_empty());
    let result = if value.is_empty() {
        fallback.to_string()
    } else {
        value
    };
    debug_assert!(!result.is_empty());
    result
}

fn json_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64() != Some(0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

fn encode_build(build: Option<&Value>) -> Result<String, SessionError> {
    match build {
        Some(build) if json_truthy(build) => Ok(serde_json::to_string(build)?),
        _ => Ok(String::new()),
    }
}

fn parse_stored_json(stored: &str) -> Value {
    match serde_json::from_str(stored) {
        Ok(value) => value,
        // Malformed stored JSON becomes an empty list, as in Python.
        Err(_) => Value::Array(Vec::new()),
    }
}

fn default_memory_map() -> Map<String, Value> {
    let mut memory = Map::new();
    memory.insert("class_name".to_string(), Value::String(String::new()));
    memory.insert("ascendancy".to_string(), Value::String(String::new()));
    memory.insert("level_or_stage".to_string(), Value::String(String::new()));
    memory.insert("main_skills".to_string(), Value::Array(Vec::new()));
    memory.insert("equipped_items".to_string(), Value::Array(Vec::new()));
    memory.insert("passive_nodes".to_string(), Value::Array(Vec::new()));
    memory.insert("notes".to_string(), Value::String(String::new()));
    debug_assert_eq!(memory.len(), 7);
    memory
}

pub fn default_character_memory() -> Value {
    Value::Object(default_memory_map())
}

fn merge_character_memory(raw: &str) -> Value {
    let mut merged = default_memory_map();
    // Malformed or non-object JSON falls back to the defaults.
    if let Ok(Value::Object(memory)) = serde_json::from_str::<Value>(raw) {
        for (key, value) in memory {
            merged.insert(key, value);
        }
    }
    Value::Object(merged)
}

fn merge_memory(memory: Option<&Value>) -> Value {
    let mut merged = default_memory_map();
    if let Some(Value::Object(memory)) = memory {
        for (key, value) in memory {
            merged.insert(key.clone(), value.clone());
        }
    }
    Value::Object(merged)
}

fn merge_memory_scalars(memory: &mut Map<String, Value>, auto: &AutoMemory) -> bool {
    let mut changed = false;
    if let Some(class_name) = &auto.class_name {
        let empty = !memory.get("class_name").is_some_and(json_truthy);
        if !class_name.is_empty() && empty {
            memory.insert("class_name".to_string(), Value::String(class_name.clone()));
            changed = true;
        }
    }
    if let Some(ascendancy) = &auto.ascendancy {
        let empty = !memory.get("ascendancy").is_some_and(json_truthy);
        if !ascendancy.is_empty() && empty {
            memory.insert("ascendancy".to_string(), Value::String(ascendancy.clone()));
            changed = true;
        }
    }
    changed
}

fn merge_passive_nodes(memory: &mut Map<String, Value>, nodes: &[String]) -> bool {
    if nodes.is_empty() {
        return false;
    }
    let mut existing = memory
        .get("passive_nodes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut known: HashSet<String> = existing
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_lowercase)
        .collect();
    let mut changed = false;
    for node in nodes {
        let key = node.to_lowercase();
        if !known.contains(&key) {
            existing.push(Value::String(node.clone()));
            known.insert(key);
            changed = true;
        }
    }
    existing.truncate(MAX_PASSIVE_NODES);
    debug_assert!(existing.len() <= MAX_PASSIVE_NODES);
    memory.insert("passive_nodes".to_string(), Value::Array(existing));
    changed
}

fn merge_equipped_items(memory: &mut Map<String, Value>, items: &[Value]) -> bool {
    if items.is_empty() {
        return false;
    }
    let mut existing = memory
        .get("equipped_items")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut by_name: HashMap<String, usize> = HashMap::new();
    for (index, item) in existing.iter().enumerate() {
        if let Some(object) = item.as_object() {
            let name = object
                .get("name")
                .or_else(|| object.get("base_type"))
                .and_then(Value::as_str)
                .unwrap_or("");
            by_name.insert(name.to_lowercase(), index);
        }
    }
    let mut changed = false;
    for item in items {
        let Some(object) = item.as_object() else {
            continue;
        };
        let label = item_label(object);
        let compact = compact_item(&label, object);
        match by_name.get(&label.to_lowercase()) {
            Some(index) => {
                debug_assert!(*index < existing.len());
                existing[*index] = compact;
            }
            None => {
                existing.push(compact);
                by_name.insert(label.to_lowercase(), existing.len() - 1);
            }
        }
        changed = true;
    }
    existing.truncate(MAX_EQUIPPED_ITEMS);
    debug_assert!(existing.len() <= MAX_EQUIPPED_ITEMS);
    memory.insert("equipped_items".to_string(), Value::Array(existing));
    changed
}

fn item_label(object: &Map<String, Value>) -> String {
    object
        .get("name")
        .filter(|value| json_truthy(value))
        .or_else(|| object.get("base_type").filter(|value| json_truthy(value)))
        .and_then(Value::as_str)
        .unwrap_or("Item")
        .trim()
        .to_string()
}

fn compact_item(label: &str, object: &Map<String, Value>) -> Value {
    let mut compact = Map::new();
    compact.insert("name".to_string(), Value::String(label.to_string()));
    for key in [
        "item_class",
        "rarity",
        "base_type",
        "dps",
        "resistances",
        "highlights",
    ] {
        let value = object.get(key).cloned().unwrap_or(Value::Null);
        compact.insert(key.to_string(), value);
    }
    compact.insert("mods".to_string(), first_mods(object.get("mods")));
    debug_assert!(compact.contains_key("mods"));
    Value::Object(compact)
}

fn first_mods(mods: Option<&Value>) -> Value {
    match mods {
        Some(Value::Array(mods)) => {
            Value::Array(mods.iter().take(MAX_ITEM_MODS).cloned().collect())
        }
        _ => Value::Array(Vec::new()),
    }
}

fn auto_title(current: &str, user_text: Option<&str>, changed: &mut bool) -> Option<String> {
    if current != DEFAULT_TITLE && current != TURKISH_DEFAULT_TITLE {
        return None;
    }
    let text = user_text?;
    if text.is_empty() {
        return None;
    }
    let title = title_from_text(text, TITLE_MAX_CHARS);
    if title.is_empty() {
        return None;
    }
    *changed = true;
    Some(title)
}

/// Session title from the user's first message: first line, cut at a word boundary.
pub fn title_from_text(text: &str, limit: usize) -> String {
    assert!(limit > 0, "title limit must be positive");
    let before_item = text.split("Item Class:").next().unwrap_or("");
    let first_line = before_item.trim().lines().next().unwrap_or("");
    let clean = first_line.split_whitespace().collect::<Vec<_>>().join(" ");
    let characters: Vec<char> = clean.chars().collect();
    if characters.len() <= limit {
        return clean;
    }
    let mut head: Vec<char> = characters[..limit].to_vec();
    let next_is_space = characters[limit].is_whitespace();
    let tail: String = characters[limit / 2..limit].iter().collect();
    if !next_is_space
        && tail.contains(' ')
        && let Some(index) = head.iter().rposition(|character| *character == ' ')
    {
        head.truncate(index);
    }
    let head: String = head.iter().collect();
    let title = format!("{}…", head.trim_end_matches([' ', ',', ';', ':', '.', '-']));
    debug_assert!(title.chars().count() <= limit + 1);
    title
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    use serde_json::json;

    use super::*;

    static NEXT_DB: AtomicU64 = AtomicU64::new(0);

    struct TestDb {
        path: PathBuf,
    }

    impl TestDb {
        fn new(label: &str) -> Self {
            let sequence = NEXT_DB.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock after epoch")
                .as_nanos();
            let name = format!(
                "poa-t004-{label}-{}-{sequence}-{nanos}.db",
                std::process::id()
            );
            Self {
                path: std::env::temp_dir().join(name),
            }
        }
    }

    impl Drop for TestDb {
        fn drop(&mut self) {
            // Cleanup must not hide the test result; a leftover temp file is harmless.
            let _ = fs::remove_file(&self.path);
        }
    }

    fn open_store(label: &str) -> (TestDb, SessionStore) {
        let db = TestDb::new(label);
        let store = SessionStore::new(&db.path).expect("store opens");
        (db, store)
    }

    fn insert_raw_session(store: &SessionStore, id: &str, memory: &str, build: &str) {
        let connection = store.connection.lock().expect("connection lock");
        connection
            .execute(
                "INSERT INTO sessions
                   (id, title, env_key, env_title, loaded_build_json, character_memory,
                    agy_conversation_id, agy_context_hash, created_at, updated_at)
                 VALUES (?1, 'Raw', 'general', 'General', ?2, ?3, '', '', 1.0, 2.0)",
                params![id, build, memory],
            )
            .expect("insert raw session");
    }

    fn insert_raw_message(
        store: &SessionStore,
        id: &str,
        session_id: &str,
        sources: &str,
        comparisons: &str,
        created_at: f64,
    ) {
        let connection = store.connection.lock().expect("connection lock");
        connection
            .execute(
                "INSERT INTO messages
                   (id, session_id, role, content, sources_json, comparisons_json, created_at)
                 VALUES (?1, ?2, 'user', 'hello', ?3, ?4, ?5)",
                params![id, session_id, sources, comparisons, created_at],
            )
            .expect("insert raw message");
    }

    fn is_invalid_id<T>(result: Result<T, SessionError>) -> bool {
        matches!(result, Err(SessionError::InvalidId))
    }

    #[test]
    fn session_persistence_and_auto_memory() {
        let (_db, store) = open_store("port");
        let created = store
            .create_session(SessionDraft::default())
            .expect("create");
        let session_id = created.id.clone();

        let updated = store
            .merge_auto_memory(
                &session_id,
                AutoMemory {
                    class_name: Some("Ranger".to_string()),
                    ascendancy: Some("Deadeye".to_string()),
                    passive_nodes: Some(vec![
                        "Feathered Fletching".to_string(),
                        "Quick Fingers".to_string(),
                    ]),
                    parsed_items: Some(vec![json!({
                        "name": "Storm Song",
                        "base_type": "Dualstring Bow",
                        "rarity": "Rare",
                        "dps": {
                            "total_dps": 255.0,
                            "physical_dps": 180.0,
                            "elemental_dps": 75.0
                        },
                    })]),
                    user_text_for_title: Some("Ranger oynuyorum elimdeki yay bu".to_string()),
                },
            )
            .expect("merge")
            .expect("session exists");

        assert_eq!(updated.title, "Ranger oynuyorum elimdeki yay bu");
        let memory = &updated.character_memory;
        assert_eq!(memory["class_name"], json!("Ranger"));
        assert_eq!(memory["ascendancy"], json!("Deadeye"));
        assert_eq!(memory["passive_nodes"][0], json!("Feathered Fletching"));
        assert_eq!(memory["equipped_items"].as_array().map(Vec::len), Some(1));
        assert_eq!(memory["equipped_items"][0]["name"], json!("Storm Song"));

        store
            .append_message(&session_id, "user", "Hello", &[], &[])
            .expect("append");
        let sources = vec![json!({
            "title": "Wiki",
            "url": "https://poe2wiki.net",
            "domain": "poe2wiki.net",
        })];
        store
            .append_message(&session_id, "assistant", "Hi there", &sources, &[])
            .expect("append");

        let reloaded = store
            .get_session(&session_id, SessionLoad::DETAIL)
            .expect("get")
            .expect("session exists");
        let messages = reloaded.messages.expect("messages included");
        assert_eq!(messages.len(), 2);
        let assistant = messages
            .iter()
            .find(|message| message.role == "assistant")
            .expect("assistant message");
        assert_eq!(assistant.sources[0]["domain"], json!("poe2wiki.net"));
    }

    #[test]
    fn title_is_cut_at_a_word_boundary_with_an_ellipsis() {
        let short = title_from_text("Is Lightning Arrow good?", TITLE_MAX_CHARS);
        assert_eq!(short, "Is Lightning Arrow good?");
        let long =
            "How many passive points does it take to reach Eldritch Battery from the Ranger start";
        let title = title_from_text(long, TITLE_MAX_CHARS);
        assert_eq!(title, "How many passive points does it take to reach…");
        assert!(title.chars().count() <= 47);
        let unbroken = title_from_text(&"x".repeat(80), TITLE_MAX_CHARS);
        assert_eq!(unbroken, format!("{}…", "x".repeat(46)));
        let item_text = title_from_text("what is its DPS\n\nItem Class: Bows", TITLE_MAX_CHARS);
        assert_eq!(item_text, "what is its DPS");
    }

    #[test]
    fn title_cut_counts_characters_not_bytes() {
        let exact = "ğ".repeat(TITLE_MAX_CHARS);
        assert!(exact.len() > TITLE_MAX_CHARS);
        assert_eq!(title_from_text(&exact, TITLE_MAX_CHARS), exact);
        let over = "ğ".repeat(TITLE_MAX_CHARS + 1);
        let title = title_from_text(&over, TITLE_MAX_CHARS);
        assert_eq!(title.chars().count(), TITLE_MAX_CHARS + 1);
        assert!(title.ends_with('…'));
    }

    #[test]
    #[should_panic(expected = "title limit must be positive")]
    fn title_limit_must_be_positive() {
        let _ = title_from_text("anything", 0);
    }

    #[test]
    fn auto_title_uses_the_word_boundary_cut() {
        let (_db, store) = open_store("auto-title");
        let session = store
            .create_session(SessionDraft::default())
            .expect("create");
        let text = concat!(
            "How many passive points does it take to reach ",
            "Eldritch Battery from the Ranger start"
        );
        let auto = AutoMemory {
            user_text_for_title: Some(text.to_string()),
            ..AutoMemory::default()
        };
        let updated = store
            .merge_auto_memory(&session.id, auto)
            .expect("merge")
            .expect("session exists");
        assert_eq!(
            updated.title,
            "How many passive points does it take to reach…"
        );
    }

    #[test]
    fn legacy_schema_is_migrated_with_defaults() {
        let db = TestDb::new("migrate");
        {
            let connection = Connection::open(&db.path).expect("open legacy");
            connection
                .execute_batch(
                    "CREATE TABLE sessions (
                        id TEXT PRIMARY KEY,
                        title TEXT NOT NULL,
                        character_memory TEXT NOT NULL,
                        created_at REAL NOT NULL,
                        updated_at REAL NOT NULL
                    );
                    INSERT INTO sessions (id, title, character_memory, created_at, updated_at)
                    VALUES ('legacy-1', 'Old', '{\"class_name\":\"Ranger\"}', 1.0, 2.0);",
                )
                .expect("legacy schema");
        }
        let store = SessionStore::new(&db.path).expect("migrate");
        let columns = {
            let connection = store.connection.lock().expect("connection lock");
            table_columns(&connection, "sessions").expect("columns")
        };
        let added = [
            "env_key",
            "env_title",
            "loaded_build_json",
            "agy_conversation_id",
            "agy_context_hash",
        ];
        for column in added {
            assert!(columns.contains(column), "missing {column}");
        }

        let session = store
            .get_session("legacy-1", SessionLoad::DETAIL)
            .expect("get")
            .expect("session exists");
        assert_eq!(session.env_key, "general");
        assert_eq!(session.env_title, "General");
        assert_eq!(session.agy_conversation_id, "");
        assert_eq!(session.agy_context_hash, "");
        assert!(!session.has_build);
        assert_eq!(session.loaded_build, LoadedBuild::Missing);
        assert_eq!(session.character_memory["class_name"], json!("Ranger"));
        assert_eq!(session.character_memory["notes"], json!(""));
    }

    #[test]
    fn legacy_messages_table_gains_comparisons_column() {
        let db = TestDb::new("messages-migrate");
        {
            let connection = Connection::open(&db.path).expect("open legacy");
            connection
                .execute_batch(
                    "CREATE TABLE sessions (
                        id TEXT PRIMARY KEY,
                        title TEXT NOT NULL,
                        character_memory TEXT NOT NULL,
                        created_at REAL NOT NULL,
                        updated_at REAL NOT NULL
                    );
                    CREATE TABLE messages (
                        id TEXT PRIMARY KEY,
                        session_id TEXT NOT NULL,
                        role TEXT NOT NULL,
                        content TEXT NOT NULL,
                        sources_json TEXT NOT NULL DEFAULT '[]',
                        created_at REAL NOT NULL,
                        FOREIGN KEY (session_id) REFERENCES sessions(id) ON DELETE CASCADE
                    );
                    INSERT INTO sessions VALUES ('s1', 'Old', '{}', 1.0, 2.0);
                    INSERT INTO messages (id, session_id, role, content, sources_json, created_at)
                    VALUES ('m1', 's1', 'user', 'hello', '[{\"title\":\"Wiki\"}]', 1.0);",
                )
                .expect("legacy schema");
        }
        let store = SessionStore::new(&db.path).expect("migrate");
        let columns = {
            let connection = store.connection.lock().expect("connection lock");
            table_columns(&connection, "messages").expect("columns")
        };
        assert!(columns.contains("comparisons_json"));
        let messages = store.get_messages("s1").expect("messages");
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].sources[0]["title"], json!("Wiki"));
        assert_eq!(messages[0].comparisons, json!([]));
    }

    #[test]
    fn legacy_row_without_new_columns_reads_empty_defaults() {
        let db = TestDb::new("legacy-row");
        let connection = Connection::open(&db.path).expect("open legacy");
        connection
            .execute_batch(
                "CREATE TABLE sessions (
                    id TEXT PRIMARY KEY,
                    title TEXT NOT NULL,
                    character_memory TEXT NOT NULL,
                    created_at REAL NOT NULL,
                    updated_at REAL NOT NULL
                );
                INSERT INTO sessions VALUES ('old', 'Old', '{}', 1.0, 2.0);",
            )
            .expect("legacy schema");
        let mut statement = connection
            .prepare("SELECT * FROM sessions")
            .expect("prepare");
        let mut rows = statement.query([]).expect("query");
        let row = rows.next().expect("step").expect("row");
        let raw = SessionRow::read(row).expect("read");
        assert_eq!(raw.id, "old");
        assert_eq!(raw.env_key, "");
        assert_eq!(raw.env_title, "");
        assert_eq!(raw.loaded_build_json, "");
        assert_eq!(raw.agy_conversation_id, "");
        assert_eq!(raw.agy_context_hash, "");
    }

    #[test]
    fn malformed_json_columns_fall_back() {
        let (_db, store) = open_store("corrupt");
        insert_raw_session(&store, "bad-json", "not json", "{broken");
        insert_raw_message(&store, "message-1", "bad-json", "not json", "not json", 1.0);

        let session = store
            .get_session("bad-json", SessionLoad::BUILD)
            .expect("get")
            .expect("session exists");
        assert_eq!(session.character_memory, default_character_memory());
        assert!(session.has_build);
        assert_eq!(session.loaded_build, LoadedBuild::Missing);

        let messages = store.get_messages("bad-json").expect("messages");
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].sources, json!([]));
        assert_eq!(messages[0].comparisons, json!([]));
    }

    #[test]
    fn non_object_character_memory_falls_back_to_defaults() {
        let (_db, store) = open_store("non-object");
        insert_raw_session(&store, "list-memory", "[1, 2]", "");
        let session = store
            .get_session("list-memory", SessionLoad::SUMMARY)
            .expect("get")
            .expect("session exists");
        assert_eq!(session.character_memory, default_character_memory());
    }

    #[test]
    fn deleting_a_session_cascades_to_messages() {
        let (_db, store) = open_store("cascade");
        let session = store
            .create_session(SessionDraft::default())
            .expect("create");
        store
            .append_message(&session.id, "user", "one", &[], &[])
            .expect("append");
        assert_eq!(store.get_messages(&session.id).expect("messages").len(), 1);

        assert!(store.delete_session(&session.id).expect("delete"));
        assert!(
            store
                .get_session(&session.id, SessionLoad::SUMMARY)
                .expect("get")
                .is_none()
        );
        assert!(
            store
                .get_messages(&session.id)
                .expect("messages")
                .is_empty()
        );
        assert!(!store.delete_session(&session.id).expect("delete again"));
    }

    #[test]
    fn missing_session_returns_none() {
        let (_db, store) = open_store("missing");
        assert!(
            store
                .get_session("missing", SessionLoad::DETAIL)
                .expect("get")
                .is_none()
        );
        assert!(
            store
                .update_session("missing", SessionUpdate::default())
                .expect("update")
                .is_none()
        );
        assert!(
            store
                .merge_auto_memory("missing", AutoMemory::default())
                .expect("merge")
                .is_none()
        );
        assert!(!store.delete_session("missing").expect("delete"));
        assert_eq!(
            store.get_latest_build_for_env("missing").expect("latest"),
            None
        );
    }

    #[test]
    fn empty_ids_are_rejected() {
        let (_db, store) = open_store("empty-id");
        for id in ["", "   "] {
            assert!(is_invalid_id(store.get_session(id, SessionLoad::SUMMARY)));
            assert!(is_invalid_id(
                store.update_session(id, SessionUpdate::default())
            ));
            assert!(is_invalid_id(store.delete_session(id)));
            assert!(is_invalid_id(
                store.merge_auto_memory(id, AutoMemory::default())
            ));
            assert!(is_invalid_id(store.get_messages(id)));
            assert!(is_invalid_id(store.append_message(
                id,
                "user",
                "hi",
                &[],
                &[]
            )));
        }
    }

    #[test]
    fn duplicate_auto_memory_entries_are_merged() {
        let (_db, store) = open_store("duplicates");
        let session = store
            .create_session(SessionDraft::default())
            .expect("create");
        let first = AutoMemory {
            passive_nodes: Some(vec!["Alpha".to_string(), "alpha".to_string()]),
            parsed_items: Some(vec![json!({"name": "Storm Song", "dps": 1.0})]),
            ..AutoMemory::default()
        };
        let updated = store
            .merge_auto_memory(&session.id, first)
            .expect("merge")
            .expect("session exists");
        assert_eq!(updated.character_memory["passive_nodes"], json!(["Alpha"]));
        assert_eq!(
            updated.character_memory["equipped_items"]
                .as_array()
                .map(Vec::len),
            Some(1)
        );

        let second = AutoMemory {
            passive_nodes: Some(vec!["ALPHA".to_string(), "Beta".to_string()]),
            parsed_items: Some(vec![json!({"name": "storm song", "dps": 2.0})]),
            ..AutoMemory::default()
        };
        let updated = store
            .merge_auto_memory(&session.id, second)
            .expect("merge")
            .expect("session exists");
        assert_eq!(
            updated.character_memory["passive_nodes"],
            json!(["Alpha", "Beta"])
        );
        let items = updated.character_memory["equipped_items"]
            .as_array()
            .expect("items");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["dps"], json!(2.0));
    }

    #[test]
    fn auto_memory_caps_nodes_and_items() {
        let (_db, store) = open_store("caps");
        let session = store
            .create_session(SessionDraft::default())
            .expect("create");
        let nodes: Vec<String> = (0..35).map(|index| format!("Node {index}")).collect();
        let items: Vec<Value> = (0..20)
            .map(|index| json!({"name": format!("Item {index}")}))
            .collect();
        let auto = AutoMemory {
            passive_nodes: Some(nodes),
            parsed_items: Some(items),
            ..AutoMemory::default()
        };
        let updated = store
            .merge_auto_memory(&session.id, auto)
            .expect("merge")
            .expect("session exists");
        let stored_nodes = updated.character_memory["passive_nodes"]
            .as_array()
            .expect("nodes");
        assert_eq!(stored_nodes.len(), MAX_PASSIVE_NODES);
        assert_eq!(stored_nodes[0], json!("Node 0"));
        assert_eq!(stored_nodes[MAX_PASSIVE_NODES - 1], json!("Node 29"));
        let stored_items = updated.character_memory["equipped_items"]
            .as_array()
            .expect("items");
        assert_eq!(stored_items.len(), MAX_EQUIPPED_ITEMS);
        assert_eq!(stored_items[0]["name"], json!("Item 0"));
    }

    #[test]
    fn auto_memory_only_fills_empty_class_and_ascendancy() {
        let (_db, store) = open_store("fill-once");
        let session = store
            .create_session(SessionDraft::default())
            .expect("create");
        let first = AutoMemory {
            class_name: Some("Ranger".to_string()),
            ascendancy: Some("Deadeye".to_string()),
            ..AutoMemory::default()
        };
        store.merge_auto_memory(&session.id, first).expect("merge");
        let second = AutoMemory {
            class_name: Some("Witch".to_string()),
            ascendancy: Some("Necromancer".to_string()),
            ..AutoMemory::default()
        };
        let updated = store
            .merge_auto_memory(&session.id, second)
            .expect("merge")
            .expect("session exists");
        assert_eq!(updated.character_memory["class_name"], json!("Ranger"));
        assert_eq!(updated.character_memory["ascendancy"], json!("Deadeye"));
    }

    #[test]
    fn auto_memory_keeps_a_custom_title() {
        let (_db, store) = open_store("custom-title");
        let draft = SessionDraft {
            title: "My Build".to_string(),
            ..SessionDraft::default()
        };
        let session = store.create_session(draft).expect("create");
        let auto = AutoMemory {
            user_text_for_title: Some("A much better title".to_string()),
            ..AutoMemory::default()
        };
        let updated = store
            .merge_auto_memory(&session.id, auto)
            .expect("merge")
            .expect("session exists");
        assert_eq!(updated.title, "My Build");

        let draft = SessionDraft {
            title: TURKISH_DEFAULT_TITLE.to_string(),
            ..SessionDraft::default()
        };
        let turkish = store.create_session(draft).expect("create");
        let auto = AutoMemory {
            user_text_for_title: Some("Yeni başlık".to_string()),
            ..AutoMemory::default()
        };
        let updated = store
            .merge_auto_memory(&turkish.id, auto)
            .expect("merge")
            .expect("session exists");
        assert_eq!(updated.title, "Yeni başlık");
    }

    #[test]
    fn new_session_inherits_the_latest_build_for_its_env() {
        let (_db, store) = open_store("env");
        let build = json!({"title": "Ranger build", "variants": [{"id": "v1"}]});
        let first = store
            .create_session(SessionDraft {
                env_key: "ranger".to_string(),
                env_title: "Ranger".to_string(),
                loaded_build: Some(build.clone()),
                ..SessionDraft::default()
            })
            .expect("create");
        assert!(first.has_build);

        let second = store
            .create_session(SessionDraft {
                env_key: "ranger".to_string(),
                ..SessionDraft::default()
            })
            .expect("create");
        assert!(second.has_build);
        assert_eq!(second.loaded_build, LoadedBuild::Present(build.clone()));
        assert_eq!(second.env_title, GENERAL_ENV_TITLE);

        let general = store
            .create_session(SessionDraft::default())
            .expect("create");
        assert!(!general.has_build);
        assert_eq!(
            store.get_latest_build_for_env("general").expect("latest"),
            None
        );
        assert_eq!(store.get_latest_build_for_env("").expect("latest"), None);
        assert_eq!(
            store.get_latest_build_for_env("ranger").expect("latest"),
            Some(build)
        );

        let explicit = store
            .create_session(SessionDraft {
                env_key: "ranger".to_string(),
                loaded_build: Some(json!({"title": "explicit"})),
                ..SessionDraft::default()
            })
            .expect("create");
        assert_eq!(
            explicit.loaded_build,
            LoadedBuild::Present(json!({"title": "explicit"}))
        );
    }

    #[test]
    fn empty_build_is_stored_as_no_build() {
        let (_db, store) = open_store("empty-build");
        let draft = SessionDraft {
            loaded_build: Some(json!({})),
            ..SessionDraft::default()
        };
        let session = store.create_session(draft).expect("create");
        assert!(!session.has_build);
        assert_eq!(session.loaded_build, LoadedBuild::Missing);

        let build = json!({"title": "kept"});
        let update = SessionUpdate {
            loaded_build: Some(build.clone()),
            ..SessionUpdate::default()
        };
        let updated = store
            .update_session(&session.id, update)
            .expect("update")
            .expect("session exists");
        assert!(updated.has_build);

        let kept = store
            .update_session(&session.id, SessionUpdate::default())
            .expect("update")
            .expect("session exists");
        assert_eq!(kept.loaded_build, LoadedBuild::Present(build));

        let update = SessionUpdate {
            loaded_build: Some(json!({})),
            ..SessionUpdate::default()
        };
        let cleared = store
            .update_session(&session.id, update)
            .expect("update")
            .expect("session exists");
        assert!(!cleared.has_build);
        assert_eq!(cleared.loaded_build, LoadedBuild::Missing);
    }

    #[test]
    fn list_sessions_is_newest_first_without_messages_or_build() {
        let (_db, store) = open_store("list");
        let draft = SessionDraft {
            loaded_build: Some(json!({"title": "first"})),
            ..SessionDraft::default()
        };
        let first = store.create_session(draft).expect("create");
        let second = store
            .create_session(SessionDraft::default())
            .expect("create");
        store
            .append_message(&first.id, "user", "hello", &[], &[])
            .expect("append");
        {
            let connection = store.lock_connection().expect("connection lock");
            connection
                .execute(
                    "UPDATE sessions SET updated_at = 2.0 WHERE id = ?1",
                    params![first.id],
                )
                .expect("stamp first");
            connection
                .execute(
                    "UPDATE sessions SET updated_at = 1.0 WHERE id = ?1",
                    params![second.id],
                )
                .expect("stamp second");
        }

        let sessions = store.list_sessions().expect("list");
        assert_eq!(sessions.len(), 2);
        assert_eq!(sessions[0].id, first.id);
        assert_eq!(sessions[1].id, second.id);
        assert!(sessions[0].messages.is_none());
        assert_eq!(sessions[0].loaded_build, LoadedBuild::Absent);
        assert!(sessions[0].has_build);
        assert!(!sessions[1].has_build);
    }

    #[test]
    fn messages_are_ordered_by_created_at() {
        let (_db, store) = open_store("message-order");
        let session = store
            .create_session(SessionDraft::default())
            .expect("create");
        insert_raw_message(&store, "late", &session.id, "[]", "[]", 2.0);
        insert_raw_message(&store, "early", &session.id, "[]", "[]", 1.0);
        let messages = store.get_messages(&session.id).expect("messages");
        let ids: Vec<&str> = messages.iter().map(|message| message.id.as_str()).collect();
        assert_eq!(ids, ["early", "late"]);
    }

    #[test]
    fn message_comparisons_round_trip() {
        let (_db, store) = open_store("comparisons");
        let session = store
            .create_session(SessionDraft::default())
            .expect("create");
        let session_id = session.id.clone();
        let comparisons = vec![json!({
            "comparison": {
                "session_id": session_id,
                "deltas": {"character": {"dps_after": 190.0}},
            }
        })];
        store
            .append_message(&session_id, "assistant", "answer", &[], &comparisons)
            .expect("append");
        let messages = store.get_messages(&session_id).expect("messages");
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].comparisons, json!(comparisons));

        let detail = store
            .get_session(&session_id, SessionLoad::DETAIL)
            .expect("get")
            .expect("session exists");
        let stored = detail.messages.expect("messages");
        assert_eq!(
            stored[0].comparisons[0]["comparison"]["session_id"],
            json!(session_id)
        );
        let value = serde_json::to_value(&stored[0]).expect("serialize");
        assert_eq!(value["comparisons"], json!(comparisons));
    }

    #[test]
    fn session_json_uses_the_python_field_names() {
        let (_db, store) = open_store("json-shape");
        let draft = SessionDraft {
            loaded_build: Some(json!({"title": "build"})),
            ..SessionDraft::default()
        };
        let session = store.create_session(draft).expect("create");
        let sources = [json!({"title": "Wiki", "url": "https://x", "domain": "x"})];
        store
            .append_message(&session.id, "user", "hello", &sources, &[])
            .expect("append");
        let detail = store
            .get_session(&session.id, SessionLoad::DETAIL)
            .expect("get")
            .expect("session exists");
        let value = serde_json::to_value(&detail).expect("serialize");
        let object = value.as_object().expect("object");
        let session_keys = [
            "id",
            "title",
            "env_key",
            "env_title",
            "has_build",
            "character_memory",
            "agy_conversation_id",
            "agy_context_hash",
            "created_at",
            "updated_at",
            "loaded_build",
            "messages",
        ];
        for key in session_keys {
            assert!(object.contains_key(key), "missing {key}");
        }
        let message = object["messages"][0].as_object().expect("message");
        for key in [
            "id",
            "role",
            "content",
            "sources",
            "comparisons",
            "created_at",
        ] {
            assert!(message.contains_key(key), "missing {key}");
        }

        let sessions = store.list_sessions().expect("list");
        let summary = serde_json::to_value(&sessions[0]).expect("serialize");
        let object = summary.as_object().expect("object");
        assert!(!object.contains_key("messages"));
        assert!(!object.contains_key("loaded_build"));
    }

    #[test]
    fn agy_state_round_trips_and_clears() {
        let (_db, store) = open_store("agy");
        let session = store
            .create_session(SessionDraft::default())
            .expect("create");
        store
            .set_agy_state(&session.id, "conversation-1", "hash-1")
            .expect("set");
        let stored = store
            .get_session(&session.id, SessionLoad::SUMMARY)
            .expect("get")
            .expect("session exists");
        assert_eq!(stored.agy_conversation_id, "conversation-1");
        assert_eq!(stored.agy_context_hash, "hash-1");

        store.clear_agy_state(&session.id).expect("clear");
        let cleared = store
            .get_session(&session.id, SessionLoad::SUMMARY)
            .expect("get")
            .expect("session exists");
        assert_eq!(cleared.agy_conversation_id, "");
        assert_eq!(cleared.agy_context_hash, "");
        let missing = store.set_agy_state("missing", "c", "h");
        assert!(matches!(missing, Err(SessionError::Invariant(_))));
    }

    #[test]
    fn appending_to_a_missing_session_fails_without_writing() {
        let (_db, store) = open_store("append-missing");
        let result = store.append_message("missing", "user", "hello", &[], &[]);
        assert!(matches!(result, Err(SessionError::Sqlite(_))));
        assert!(store.get_messages("missing").expect("messages").is_empty());
    }

    #[test]
    fn create_session_applies_python_defaults() {
        let (_db, store) = open_store("defaults");
        let draft = SessionDraft {
            title: "   ".to_string(),
            env_key: String::new(),
            env_title: String::new(),
            ..SessionDraft::default()
        };
        let session = store.create_session(draft).expect("create");
        assert_eq!(session.title, DEFAULT_TITLE);
        assert_eq!(session.env_key, GENERAL_ENV_KEY);
        assert_eq!(session.env_title, GENERAL_ENV_TITLE);
        assert_eq!(session.loaded_build, LoadedBuild::Missing);
        assert_eq!(session.messages.as_ref().map(Vec::len), Some(0));
        assert_eq!(session.character_memory, default_character_memory());

        let draft = SessionDraft {
            title: "  Custom  ".to_string(),
            ..SessionDraft::default()
        };
        let titled = store.create_session(draft).expect("create");
        assert_eq!(titled.title, "Custom");
    }

    #[test]
    fn null_and_non_text_message_json_falls_back() {
        let db = TestDb::new("message-null");
        {
            let connection = Connection::open(&db.path).expect("open legacy");
            connection
                .execute_batch(
                    "CREATE TABLE sessions (
                        id TEXT PRIMARY KEY,
                        title TEXT NOT NULL,
                        character_memory TEXT NOT NULL,
                        created_at REAL NOT NULL,
                        updated_at REAL NOT NULL
                    );
                    CREATE TABLE messages (
                        id TEXT PRIMARY KEY,
                        session_id TEXT NOT NULL,
                        role TEXT NOT NULL,
                        content TEXT NOT NULL,
                        sources_json TEXT,
                        comparisons_json TEXT,
                        created_at REAL NOT NULL
                    );
                    INSERT INTO sessions VALUES ('s1', 'Old', '{}', 1.0, 2.0);
                    INSERT INTO messages VALUES ('m1', 's1', 'user', 'hi', NULL, X'2A', 1.0);",
                )
                .expect("legacy schema");
        }
        let store = SessionStore::new(&db.path).expect("migrate");
        let messages = store.get_messages("s1").expect("messages");
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].sources, json!([]));
        assert_eq!(messages[0].comparisons, json!([]));
    }

    #[test]
    fn null_or_missing_character_memory_uses_default() {
        let null_db = TestDb::new("memory-null");
        {
            let connection = Connection::open(&null_db.path).expect("open legacy");
            connection
                .execute_batch(
                    "CREATE TABLE sessions (
                        id TEXT PRIMARY KEY,
                        title TEXT NOT NULL,
                        character_memory TEXT,
                        created_at REAL NOT NULL,
                        updated_at REAL NOT NULL
                    );
                    INSERT INTO sessions VALUES ('null', 'Old', NULL, 1.0, 2.0);",
                )
                .expect("legacy schema");
        }
        let store = SessionStore::new(&null_db.path).expect("migrate");
        let session = store
            .get_session("null", SessionLoad::SUMMARY)
            .expect("get")
            .expect("session exists");
        assert_eq!(session.character_memory, default_character_memory());

        let missing_db = TestDb::new("memory-missing");
        {
            let connection = Connection::open(&missing_db.path).expect("open legacy");
            connection
                .execute_batch(
                    "CREATE TABLE sessions (
                        id TEXT PRIMARY KEY,
                        title TEXT NOT NULL,
                        created_at REAL NOT NULL,
                        updated_at REAL NOT NULL
                    );
                    INSERT INTO sessions VALUES ('missing', 'Old', 1.0, 2.0);",
                )
                .expect("legacy schema");
        }
        let store = SessionStore::new(&missing_db.path).expect("migrate");
        let session = store
            .get_session("missing", SessionLoad::SUMMARY)
            .expect("get")
            .expect("session exists");
        assert_eq!(session.character_memory, default_character_memory());
    }

    #[test]
    fn busy_timeout_is_five_seconds() {
        let (_db, store) = open_store("busy-timeout");
        let timeout = {
            let connection = store.lock_connection().expect("connection lock");
            connection
                .query_row("PRAGMA busy_timeout", [], |row| row.get::<_, i64>(0))
                .expect("busy timeout")
        };
        assert_eq!(timeout, 5_000);
    }

    #[test]
    fn list_sessions_is_capped_at_max() {
        let (_db, store) = open_store("list-cap");
        {
            let connection = store.lock_connection().expect("connection lock");
            for index in 0..=MAX_LISTED_SESSIONS {
                connection
                    .execute(
                        "INSERT INTO sessions
                           (id, title, env_key, env_title, loaded_build_json,
                            character_memory, agy_conversation_id, agy_context_hash,
                            created_at, updated_at)
                         VALUES (?1, 'T', 'general', 'General', '', '{}', '', '', ?2, ?2)",
                        params![format!("s{index}"), index as f64],
                    )
                    .expect("insert session");
            }
        }
        assert_eq!(MAX_LISTED_SESSIONS, 500);
        let sessions = store.list_sessions().expect("list");
        assert_eq!(sessions.len(), MAX_LISTED_SESSIONS);
        assert_eq!(sessions[0].id, format!("s{MAX_LISTED_SESSIONS}"));
    }

    #[test]
    fn messages_are_capped_at_max_keeping_newest() {
        let (_db, store) = open_store("message-cap");
        let session = store
            .create_session(SessionDraft::default())
            .expect("create");
        {
            let connection = store.lock_connection().expect("connection lock");
            let mut statement = connection
                .prepare(
                    "INSERT INTO messages
                       (id, session_id, role, content, sources_json, comparisons_json,
                        created_at)
                     VALUES (?1, ?2, 'user', 'hello', '[]', '[]', ?3)",
                )
                .expect("prepare");
            for index in 0..=MAX_MESSAGES_PER_SESSION {
                statement
                    .execute(params![format!("m{index}"), session.id, index as f64])
                    .expect("insert message");
            }
        }
        assert_eq!(MAX_MESSAGES_PER_SESSION, 2_000);
        let messages = store.get_messages(&session.id).expect("messages");
        assert_eq!(messages.len(), MAX_MESSAGES_PER_SESSION);
        assert_eq!(messages[0].created_at, 1.0);
        assert_eq!(
            messages[MAX_MESSAGES_PER_SESSION - 1].created_at,
            MAX_MESSAGES_PER_SESSION as f64
        );
    }

    #[test]
    fn reopening_a_migrated_database_is_idempotent() {
        let db = TestDb::new("reopen");
        {
            let store = SessionStore::new(&db.path).expect("first open");
            store
                .create_session(SessionDraft::default())
                .expect("create");
        }
        let store = SessionStore::new(&db.path).expect("second open");
        assert_eq!(store.list_sessions().expect("list").len(), 1);
    }

    #[test]
    fn duplicate_column_errors_are_tolerated() {
        let duplicate = rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(1),
            Some("duplicate column name: env_key".to_string()),
        );
        assert!(is_duplicate_column(&duplicate));
        let other = rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(1),
            Some("no such table: sessions".to_string()),
        );
        assert!(!is_duplicate_column(&other));
        assert!(!is_duplicate_column(&rusqlite::Error::InvalidQuery));
    }

    #[test]
    fn title_only_update_keeps_malformed_stored_json() {
        let (_db, store) = open_store("title-preserve");
        insert_raw_session(&store, "keep-raw", "not json", "{broken");
        let update = SessionUpdate {
            title: Some("Renamed".to_string()),
            ..SessionUpdate::default()
        };
        let updated = store
            .update_session("keep-raw", update)
            .expect("update")
            .expect("session exists");
        assert_eq!(updated.title, "Renamed");
        assert!(updated.has_build);
        assert_eq!(updated.loaded_build, LoadedBuild::Missing);
        assert_eq!(updated.character_memory, default_character_memory());

        let connection = store.lock_connection().expect("connection lock");
        let (memory, build): (String, String) = connection
            .query_row(
                "SELECT character_memory, loaded_build_json
                 FROM sessions WHERE id = 'keep-raw'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("raw row");
        assert_eq!(memory, "not json");
        assert_eq!(build, "{broken");
    }

    #[test]
    fn deleting_a_legacy_session_without_a_foreign_key_removes_messages() {
        let db = TestDb::new("legacy-delete");
        {
            let connection = Connection::open(&db.path).expect("open legacy");
            connection
                .execute_batch(
                    "CREATE TABLE sessions (
                        id TEXT PRIMARY KEY,
                        title TEXT NOT NULL,
                        character_memory TEXT NOT NULL,
                        created_at REAL NOT NULL,
                        updated_at REAL NOT NULL
                    );
                    CREATE TABLE messages (
                        id TEXT PRIMARY KEY,
                        session_id TEXT NOT NULL,
                        role TEXT NOT NULL,
                        content TEXT NOT NULL,
                        sources_json TEXT NOT NULL DEFAULT '[]',
                        created_at REAL NOT NULL
                    );
                    INSERT INTO sessions VALUES ('s1', 'Old', '{}', 1.0, 2.0);
                    INSERT INTO messages (id, session_id, role, content, created_at)
                    VALUES ('m1', 's1', 'user', 'hello', 1.0);",
                )
                .expect("legacy schema");
        }
        let store = SessionStore::new(&db.path).expect("migrate");
        assert!(store.delete_session("s1").expect("delete"));
        let remaining: i64 = {
            let connection = store.lock_connection().expect("connection lock");
            connection
                .query_row(
                    "SELECT COUNT(*) FROM messages WHERE session_id = 's1'",
                    [],
                    |row| row.get(0),
                )
                .expect("count")
        };
        assert_eq!(remaining, 0);
    }

    #[test]
    fn appending_to_a_missing_session_on_a_legacy_table_returns_invariant() {
        let db = TestDb::new("legacy-append");
        {
            let connection = Connection::open(&db.path).expect("open legacy");
            connection
                .execute_batch(
                    "CREATE TABLE sessions (
                        id TEXT PRIMARY KEY,
                        title TEXT NOT NULL,
                        character_memory TEXT NOT NULL,
                        created_at REAL NOT NULL,
                        updated_at REAL NOT NULL
                    );
                    CREATE TABLE messages (
                        id TEXT PRIMARY KEY,
                        session_id TEXT NOT NULL,
                        role TEXT NOT NULL,
                        content TEXT NOT NULL,
                        sources_json TEXT NOT NULL DEFAULT '[]',
                        created_at REAL NOT NULL
                    );",
                )
                .expect("legacy schema");
        }
        let store = SessionStore::new(&db.path).expect("migrate");
        let result = store.append_message("missing", "user", "hello", &[], &[]);
        assert!(matches!(result, Err(SessionError::Invariant(_))));
        assert!(store.get_messages("missing").expect("messages").is_empty());
    }

    #[test]
    fn session_store_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<SessionStore>();
    }
}
