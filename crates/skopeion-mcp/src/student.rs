use anyhow::{Result, anyhow};
use libsql::{Builder, Connection};
use rmcp::{ServerHandler, model::ServerInfo, tool};
use schemars::JsonSchema;
use serde::Deserialize;
use skopeion_core::{archive, types::Problem};
use skopeion_sandbox::{self, compose_harness, execute};
use std::fs;
use std::path::{Path, PathBuf};

fn get_student_db_path() -> Result<PathBuf> {
  let home_dir = dirs::data_local_dir()
    .ok_or_else(|| anyhow!("Could not determine local data directory"))?
    .join("skopeion");
  Ok(home_dir.join("skopeion.db"))
}

async fn get_db() -> Result<Connection> {
  let db_path = get_student_db_path()?;
  let db = Builder::new_local(db_path).build().await?;
  let conn = db.connect()?;
  Ok(conn)
}

fn find_skp_by_id(problem_id: &str) -> Result<Problem> {
  if let Ok(entries) = fs::read_dir(".") {
    for entry in entries.flatten() {
      let path = entry.path();
      if path.extension().and_then(|s| s.to_str()) == Some("skp") {
        if let Ok(problem) = archive::read_skp(&path) {
          if problem.manifest.id == problem_id {
            return Ok(problem);
          }
        }
      }
    }
  }
  let direct_path = format!("{}.skp", problem_id);
  if Path::new(&direct_path).exists() {
    if let Ok(problem) = archive::read_skp(direct_path) {
      return Ok(problem);
    }
  }
  Err(anyhow!("Could not find .skp for {}", problem_id))
}

#[derive(Debug, Clone)]
pub struct StudentMcpServer;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetProblemReq {
  pub problem_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetRevisionsReq {
  pub problem_id: String,
  pub limit: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetRevisionCodeReq {
  pub revision_id: i64,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RunCodeReq {
  pub problem_id: String,
  pub code: String,
  pub test_blocks: Vec<String>,
}

#[tool(tool_box)]
impl StudentMcpServer {
  #[tool(description = "Get problem metadata and description")]
  async fn get_problem(&self, #[tool(aggr)] req: GetProblemReq) -> String {
    let prob = match find_skp_by_id(&req.problem_id) {
      Ok(p) => p,
      Err(e) => return format!("{{\"error\": \"{}\"}}", e),
    };
    let res = serde_json::json!({
        "id": prob.manifest.id,
        "title": prob.manifest.title,
        "description": prob.description,
        "entry_point": prob.manifest.entry_point,
        "language": prob.manifest.language,
    });
    serde_json::to_string(&res).unwrap_or_default()
  }

  #[tool(description = "Get problem starter template")]
  async fn get_template(&self, #[tool(aggr)] req: GetProblemReq) -> String {
    let prob = match find_skp_by_id(&req.problem_id) {
      Ok(p) => p,
      Err(e) => return format!("{{\"error\": \"{}\"}}", e),
    };
    let res = serde_json::json!({
        "code": prob.template
    });
    serde_json::to_string(&res).unwrap_or_default()
  }

  #[tool(description = "Get run history / revisions")]
  async fn get_revisions(&self, #[tool(aggr)] req: GetRevisionsReq) -> String {
    let conn = match get_db().await {
      Ok(c) => c,
      Err(e) => return format!("{{\"error\": \"{}\"}}", e),
    };
    let session_id = match skopeion_core::db::get_or_create_session(&conn, &req.problem_id).await {
      Ok(s) => s,
      Err(e) => return format!("{{\"error\": \"{}\"}}", e),
    };
    let mut rows = match conn.query("SELECT id, created_at, fuel_used, peak_mem_kb, tests_passed, tests_total FROM revisions WHERE session_id = ?1 ORDER BY created_at DESC", [session_id]).await {
            Ok(r) => r,
            Err(e) => return format!("{{\"error\": \"{}\"}}", e),
        };
    let mut revs = Vec::new();
    while let Ok(Some(row)) = rows.next().await {
      let id: i64 = row.get(0).unwrap_or(0);
      let created_at: i64 = row.get(1).unwrap_or(0);
      let fuel_used: Option<i64> = row.get::<Option<i64>>(2).unwrap_or(None);
      let peak_mem_kb: Option<i64> = row.get::<Option<i64>>(3).unwrap_or(None);
      let tests_passed: Option<i64> = row.get::<Option<i64>>(4).unwrap_or(None);
      let tests_total: Option<i64> = row.get::<Option<i64>>(5).unwrap_or(None);
      revs.push(serde_json::json!({
          "id": id,
          "created_at": created_at,
          "fuel_used": fuel_used,
          "peak_mem_kb": peak_mem_kb,
          "tests_passed": tests_passed,
          "tests_total": tests_total,
      }));
      if let Some(l) = req.limit {
        if revs.len() >= l {
          break;
        }
      }
    }
    serde_json::to_string(&revs).unwrap_or_default()
  }

  #[tool(description = "Get the specific code of a revision")]
  async fn get_revision_code(&self, #[tool(aggr)] req: GetRevisionCodeReq) -> String {
    let conn = match get_db().await {
      Ok(c) => c,
      Err(e) => return format!("{{\"error\": \"{}\"}}", e),
    };
    let mut rows = match conn
      .query(
        "SELECT code FROM revisions WHERE id = ?1",
        [req.revision_id],
      )
      .await
    {
      Ok(r) => r,
      Err(e) => return format!("{{\"error\": \"{}\"}}", e),
    };
    if let Ok(Some(row)) = rows.next().await {
      if let Ok(code) = row.get::<String>(0) {
        let res = serde_json::json!({ "code": code });
        return serde_json::to_string(&res).unwrap_or_default();
      }
    }
    "{\"error\": \"Revision not found\"}".into()
  }

  #[tool(description = "Run code inside WASI sandbox using problem limits")]
  async fn run_code(&self, #[tool(aggr)] req: RunCodeReq) -> String {
    let _ = tokio::task::spawn_blocking(|| skopeion_sandbox::init()).await;
    let mut res_arr = Vec::new();

    let prob = match find_skp_by_id(&req.problem_id) {
      Ok(p) => p,
      Err(e) => {
        return format!(
          "[{{\"passed\": false, \"error_msg\": \"Problem not found: {}\", \"fuel_used\": 0, \"peak_mem_kb\": 0}}]",
          e
        );
      }
    };

    let time_limit_ms = prob.manifest.time_limit_ms;
    let mem_limit_mb = prob.manifest.memory_limit_mb;
    let entry_point = &prob.manifest.entry_point;
    let language = &prob.manifest.language;

    for block in req.test_blocks {
      let composed = match compose_harness(&req.code, &block, entry_point, language) {
        Ok(c) => c,
        Err(e) => {
          res_arr.push(serde_json::json!({
              "passed": false,
              "error_msg": e.to_string(),
              "fuel_used": 0,
              "peak_mem_kb": 0,
          }));
          continue;
        }
      };
      let lang_clone = language.clone();
      let er = tokio::task::spawn_blocking(move || {
        execute(&composed, time_limit_ms, mem_limit_mb, &lang_clone)
      })
      .await
      .unwrap_or_else(|e| skopeion_core::types::ExecutionResult {
        exit_code: 1,
        stdout: String::new(),
        stderr: format!("Sandbox thread panicked: {}", e),
        fuel_used: 0,
        peak_mem_kb: 0,
        termination: skopeion_core::types::TerminationReason::Crash,
      });
      let passed = er.exit_code == 0;
      res_arr.push(serde_json::json!({
          "passed": passed,
          "error_msg": er.stderr,
          "fuel_used": er.fuel_used,
          "peak_mem_kb": er.peak_mem_kb,
      }));
    }
    serde_json::to_string(&res_arr).unwrap_or_default()
  }
}

#[tool(tool_box)]
impl ServerHandler for StudentMcpServer {
  fn get_info(&self) -> ServerInfo {
    ServerInfo {
      instructions: Some("Skopeion Student Tools".into()),
      ..Default::default()
    }
  }
}

pub async fn run_student_mcp() -> Result<()> {
  use rmcp::ServiceExt;
  let server = StudentMcpServer {};
  let client = server
    .serve((tokio::io::stdin(), tokio::io::stdout()))
    .await?;
  let _ = client.waiting().await;
  Ok(())
}
