use libsql::{Connection, params};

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
