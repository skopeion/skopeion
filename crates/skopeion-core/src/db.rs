use crate::types::{Problem, Revision, TestCase};
use libsql::{Connection, params};
use std::time::{SystemTime, UNIX_EPOCH};

pub async fn run_migrations(conn: &Connection) -> Result<(), Box<dyn std::error::Error>> {
  conn
    .execute(
      "CREATE TABLE IF NOT EXISTS migrations (
            version INTEGER PRIMARY KEY
        )",
      (),
    )
    .await?;

  let mut rows = conn
    .query("SELECT MAX(version) FROM migrations", ())
    .await?;
  let mut current_version: i64 = 0;
  if let Some(row) = rows.next().await? {
    current_version = row.get::<i64>(0).unwrap_or(0);
  }

  let migrations = [(1, STUDENT_SCHEMA_MIGRATION), (2, TEACHER_SCHEMA_MIGRATION)];

  for (version, sql) in migrations.iter() {
    if *version > current_version {
      // libSQL execute_batch doesn't exist, we can just run execute on individual statements
      // or split by string. For simplicity we assume clean semi-colon separated.
      // But execute() only takes one query. We must split it or use execute_batch.
      // execute_batch is available on Connection in libsql.
      conn.execute_batch(sql).await?;
      conn
        .execute(
          "INSERT INTO migrations (version) VALUES (?1)",
          params![*version],
        )
        .await?;
    }
  }

  Ok(())
}

const STUDENT_SCHEMA_MIGRATION: &str = r#"
CREATE TABLE problems (
  id TEXT PRIMARY KEY,
  title TEXT NOT NULL,
  loaded_at INTEGER NOT NULL,
  skp_hash TEXT NOT NULL
);

CREATE TABLE sessions (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  problem_id TEXT NOT NULL REFERENCES problems(id),
  started_at INTEGER NOT NULL,
  submitted_at INTEGER
);

CREATE TABLE revisions (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  session_id INTEGER NOT NULL REFERENCES sessions(id),
  code TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  fuel_used INTEGER,
  peak_mem_kb INTEGER,
  tests_passed INTEGER,
  tests_total INTEGER
);

CREATE TABLE student_tests (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  problem_id TEXT NOT NULL REFERENCES problems(id),
  label TEXT,
  test_code TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  active INTEGER DEFAULT 1
);

CREATE TABLE revision_test_results (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  revision_id INTEGER NOT NULL REFERENCES revisions(id),
  test_id INTEGER NOT NULL REFERENCES student_tests(id),
  passed INTEGER NOT NULL,
  error_msg TEXT,
  fuel_used INTEGER
);
"#;

const TEACHER_SCHEMA_MIGRATION: &str = r#"
CREATE TABLE submissions (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  student_id TEXT NOT NULL,
  problem_id TEXT NOT NULL,
  submitted_at INTEGER,
  imported_at INTEGER NOT NULL,
  code TEXT NOT NULL,
  sks_hash TEXT NOT NULL
);

CREATE TABLE hidden_test_results (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  submission_id INTEGER NOT NULL REFERENCES submissions(id),
  test_file TEXT NOT NULL,
  passed INTEGER NOT NULL,
  error_msg TEXT,
  fuel_used INTEGER,
  peak_mem_kb INTEGER
);

CREATE TABLE grades (
  submission_id INTEGER PRIMARY KEY REFERENCES submissions(id),
  raw_score REAL NOT NULL,
  final_score REAL,
  llm_feedback TEXT,
  teacher_feedback TEXT,
  feedback_locked INTEGER DEFAULT 0
);

CREATE TABLE llm_queries (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  asked_at INTEGER NOT NULL,
  question TEXT NOT NULL,
  sql_query TEXT,
  answer TEXT NOT NULL
);
"#;

pub async fn upsert_problem(
  conn: &Connection,
  problem: &Problem,
  skp_hash: &str,
) -> Result<(), Box<dyn std::error::Error>> {
  let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() as i64;

  conn
    .execute(
      "INSERT OR REPLACE INTO problems (id, title, loaded_at, skp_hash) VALUES (?1, ?2, ?3, ?4)",
      params![
        problem.manifest.id.clone(),
        problem.manifest.title.clone(),
        now,
        skp_hash
      ],
    )
    .await?;

  Ok(())
}

pub async fn get_or_create_session(
  conn: &Connection,
  problem_id: &str,
) -> Result<i64, Box<dyn std::error::Error>> {
  let mut rows = conn
    .query(
      "SELECT id FROM sessions WHERE problem_id = ?1 AND submitted_at IS NULL ORDER BY started_at DESC LIMIT 1",
      params![problem_id],
    )
    .await?;

  if let Some(row) = rows.next().await? {
    return Ok(row.get::<i64>(0)?);
  }

  let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() as i64;

  conn
    .execute(
      "INSERT INTO sessions (problem_id, started_at) VALUES (?1, ?2)",
      params![problem_id, now],
    )
    .await?;

  Ok(conn.last_insert_rowid())
}

pub async fn get_student_tests(
  conn: &Connection,
  problem_id: &str,
) -> Result<Vec<TestCase>, Box<dyn std::error::Error>> {
  let mut rows = conn
    .query(
      "SELECT id, problem_id, label, test_code, created_at, active FROM student_tests WHERE problem_id = ?1",
      params![problem_id],
    )
    .await?;

  let mut tests = Vec::new();
  while let Some(row) = rows.next().await? {
    tests.push(TestCase {
      id: row.get::<i64>(0)?,
      problem_id: row.get::<String>(1)?,
      label: row.get::<Option<String>>(2)?,
      test_code: row.get::<String>(3)?,
      created_at: row.get::<i64>(4)?,
      active: row.get::<i64>(5)? != 0,
    });
  }
  Ok(tests)
}

pub async fn save_student_test(
  conn: &Connection,
  test: &TestCase,
) -> Result<i64, Box<dyn std::error::Error>> {
  if test.id != 0 {
    conn
      .execute(
        "UPDATE student_tests SET label = ?1, test_code = ?2, active = ?3 WHERE id = ?4",
        params![
          test.label.clone(),
          test.test_code.clone(),
          if test.active { 1 } else { 0 },
          test.id
        ],
      )
      .await?;
    Ok(test.id)
  } else {
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() as i64;
    conn.execute(
            "INSERT INTO student_tests (problem_id, label, test_code, created_at, active) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![test.problem_id.clone(), test.label.clone(), test.test_code.clone(), now, if test.active { 1 } else { 0 }],
        ).await?;
    Ok(conn.last_insert_rowid())
  }
}

pub async fn add_revision(
  conn: &Connection,
  session_id: i64,
  code: &str,
  fuel: Option<u64>,
  mem: Option<u64>,
  passed: Option<u32>,
  total: Option<u32>,
) -> Result<i64, Box<dyn std::error::Error>> {
  let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() as i64;

  conn.execute(
        "INSERT INTO revisions (session_id, code, created_at, fuel_used, peak_mem_kb, tests_passed, tests_total) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![session_id, code, now, fuel.map(|f| f as i64), mem.map(|m| m as i64), passed.map(|p| p as i64), total.map(|t| t as i64)],
    ).await?;

  Ok(conn.last_insert_rowid())
}

pub async fn get_revisions(
  conn: &Connection,
  session_id: i64,
) -> Result<Vec<Revision>, Box<dyn std::error::Error>> {
  let mut rows = conn
    .query(
      "SELECT id, session_id, code, created_at, fuel_used, peak_mem_kb, tests_passed, tests_total FROM revisions WHERE session_id = ?1 ORDER BY created_at ASC",
      params![session_id],
    )
    .await?;

  let mut revisions = Vec::new();
  while let Some(row) = rows.next().await? {
    revisions.push(Revision {
      id: row.get::<i64>(0)?,
      session_id: row.get::<i64>(1)?,
      code: row.get::<String>(2)?,
      created_at: row.get::<i64>(3)?,
      fuel_used: row.get::<Option<i64>>(4)?.map(|f| f as u64),
      peak_mem_kb: row.get::<Option<i64>>(5)?.map(|m| m as u64),
      tests_passed: row.get::<Option<i64>>(6)?.map(|p| p as u32),
      tests_total: row.get::<Option<i64>>(7)?.map(|t| t as u32),
    });
  }
  Ok(revisions)
}
