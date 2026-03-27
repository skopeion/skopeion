use anyhow::{Result, anyhow};
use libsql::{Builder, Connection};
use rmcp::{ServerHandler, model::ServerInfo, tool};
use schemars::JsonSchema;
use serde::Deserialize;
use std::path::PathBuf;

fn get_teacher_db_path() -> Result<PathBuf> {
  let db_path = std::env::current_dir()?.join("grade.db");
  if !db_path.exists() {
    return Err(anyhow!(
      "grade.db not found in current directory. Run grading first."
    ));
  }
  Ok(db_path)
}

async fn get_db() -> Result<Connection> {
  let db_path = get_teacher_db_path()?;
  let db = Builder::new_local(db_path).build().await?;
  let conn = db.connect()?;
  Ok(conn)
}

#[derive(Debug, Clone)]
pub struct TeacherMcpServer;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetSubmissionReq {
  pub student_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QueryGradesReq {
  pub sql: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SetFeedbackReq {
  pub student_id: String,
  pub feedback: String,
}

#[tool(tool_box)]
impl TeacherMcpServer {
  #[tool(description = "List all student submissions and basic info")]
  async fn list_submissions(&self) -> String {
    let conn = match get_db().await {
      Ok(c) => c,
      Err(e) => return format!("{{\"error\": \"{}\"}}", e),
    };
    let mut rows = match conn
      .query(
        "SELECT s.id, s.student_id, s.problem_id, g.raw_score, g.final_score 
             FROM submissions s 
             LEFT JOIN grades g ON s.id = g.submission_id",
        (),
      )
      .await
    {
      Ok(r) => r,
      Err(e) => return format!("{{\"error\": \"{}\"}}", e),
    };

    let mut res = Vec::new();
    while let Ok(Some(row)) = rows.next().await {
      let id: i64 = row.get(0).unwrap_or(0);
      let student_id: String = row.get(1).unwrap_or_default();
      let problem_id: String = row.get(2).unwrap_or_default();
      let raw_score: f64 = row.get(3).unwrap_or(0.0);
      let final_score: Option<f64> = row.get::<Option<f64>>(4).unwrap_or(None);

      let mut passed = 0;
      let mut total = 0;
      if let Ok(mut t_rows) = conn
        .query(
          "SELECT passed FROM hidden_test_results WHERE submission_id = ?1",
          [id],
        )
        .await
      {
        while let Ok(Some(tr)) = t_rows.next().await {
          let p: i64 = tr.get(0).unwrap_or(0);
          if p == 1 {
            passed += 1;
          }
          total += 1;
        }
      }

      res.push(serde_json::json!({
          "student_id": student_id,
          "problem_id": problem_id,
          "score": final_score.unwrap_or(raw_score) as f64,
          "tests_passed": passed,
          "tests_total": total,
      }));
    }
    serde_json::to_string(&res).unwrap_or_default()
  }

  #[tool(description = "Get detailed submission info for a specific student")]
  async fn get_submission(&self, #[tool(aggr)] req: GetSubmissionReq) -> String {
    let conn = match get_db().await {
      Ok(c) => c,
      Err(e) => return format!("{{\"error\": \"{}\"}}", e),
    };
    let mut rows = match conn
      .query(
        "SELECT s.id, s.code, g.raw_score, g.final_score 
             FROM submissions s 
             LEFT JOIN grades g ON s.id = g.submission_id
             WHERE s.student_id = ?1",
        [req.student_id.clone()],
      )
      .await
    {
      Ok(r) => r,
      Err(e) => return format!("{{\"error\": \"{}\"}}", e),
    };
    if let Ok(Some(row)) = rows.next().await {
      let id: i64 = row.get(0).unwrap_or(0);
      let code: String = row.get(1).unwrap_or_default();
      let raw_score: f64 = row.get(2).unwrap_or(0.0);
      let final_score: Option<f64> = row.get::<Option<f64>>(3).unwrap_or(None);

      let mut test_results = Vec::new();
      if let Ok(mut t_rows) = conn
        .query(
          "SELECT test_file, passed, error_msg FROM hidden_test_results WHERE submission_id = ?1",
          [id],
        )
        .await
      {
        while let Ok(Some(tr)) = t_rows.next().await {
          let test_file: String = tr.get(0).unwrap_or_default();
          let passed: i64 = tr.get(1).unwrap_or(0);
          let error_msg: Option<String> = tr.get::<Option<String>>(2).unwrap_or(None);
          test_results.push(serde_json::json!({
              "test_file": test_file,
              "passed": passed == 1,
              "error_msg": error_msg,
          }));
        }
      }

      let res = serde_json::json!({
          "code": code,
          "score": final_score.unwrap_or(raw_score) as f64,
          "test_results": test_results,
      });
      return serde_json::to_string(&res).unwrap_or_default();
    }
    "{\"error\": \"Student not found\"}".into()
  }

  #[tool(description = "Query the read-only grading DB with SQL")]
  async fn query_grades(&self, #[tool(aggr)] req: QueryGradesReq) -> String {
    let sql_upper = req.sql.to_uppercase();
    if sql_upper.contains("INSERT")
      || sql_upper.contains("UPDATE")
      || sql_upper.contains("DELETE")
      || sql_upper.contains("DROP")
      || sql_upper.contains("ALTER")
    {
      return "{\"error\": \"Mutations are rejected\"}".into();
    }
    let conn = match get_db().await {
      Ok(c) => c,
      Err(e) => return format!("{{\"error\": \"{}\"}}", e),
    };
    if let Err(e) = conn.execute("PRAGMA query_only = ON;", ()).await {
      return format!("{{\"error\": \"Failed to set PRAGMA query_only: {}\"}}", e);
    }
    let mut rows = match conn.query(&req.sql, ()).await {
      Ok(r) => r,
      Err(e) => return format!("{{\"error\": \"{}\"}}", e),
    };

    let mut res = Vec::new();
    let count = rows.column_count();
    while let Ok(Some(row)) = rows.next().await {
      let mut obj = serde_json::Map::new();
      for i in 0..count {
        let col_name = rows.column_name(i).unwrap_or("col");
        if let Ok(val) = row.get_value(i) {
          let j_val = match val {
            libsql::Value::Null => serde_json::Value::Null,
            libsql::Value::Integer(v) => serde_json::json!(v),
            libsql::Value::Real(v) => serde_json::json!(v),
            libsql::Value::Text(v) => serde_json::json!(v),
            libsql::Value::Blob(v) => serde_json::json!(hex::encode(v)),
          };
          obj.insert(col_name.to_string(), j_val);
        }
      }
      res.push(serde_json::Value::Object(obj));
    }
    serde_json::to_string(&res).unwrap_or_default()
  }

  #[tool(description = "Set LLM feedback for a student without overwriting teacher feedback")]
  async fn set_feedback(&self, #[tool(aggr)] req: SetFeedbackReq) -> String {
    let conn = match get_db().await {
      Ok(c) => c,
      Err(e) => return format!("{{\"error\": \"{}\"}}", e),
    };
    let mut rows = match conn
      .query(
        "SELECT id FROM submissions WHERE student_id = ?1",
        [req.student_id.clone()],
      )
      .await
    {
      Ok(r) => r,
      Err(e) => return format!("{{\"error\": \"{}\"}}", e),
    };
    if let Ok(Some(row)) = rows.next().await {
      let sub_id: i64 = row.get(0).unwrap_or(0);
      match conn
        .execute(
          "UPDATE grades SET llm_feedback = ?1 WHERE submission_id = ?2",
          libsql::params![req.feedback, sub_id],
        )
        .await
      {
        Ok(_) => return "{\"ok\": true}".into(),
        Err(e) => return format!("{{\"error\": \"{}\"}}", e),
      }
    }
    "{\"error\": \"Student not found\"}".into()
  }
}

#[tool(tool_box)]
impl ServerHandler for TeacherMcpServer {
  fn get_info(&self) -> ServerInfo {
    ServerInfo {
      instructions: Some("Skopeion Teacher Tools".into()),
      ..Default::default()
    }
  }
}

pub async fn run_teacher_mcp() -> Result<()> {
  use rmcp::ServiceExt;
  let server = TeacherMcpServer;
  let client = server
    .serve((tokio::io::stdin(), tokio::io::stdout()))
    .await?;
  let _ = client.waiting().await;
  Ok(())
}
