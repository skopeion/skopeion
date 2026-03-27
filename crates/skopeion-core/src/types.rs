use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Problem {
  pub manifest: Manifest,
  pub description: String,
  pub template: String,
  pub tests: Vec<HiddenTest>,
  pub rubric: Option<Rubric>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Manifest {
  pub id: String,
  pub title: String,
  pub language: String,
  pub entry_point: String,
  pub time_limit_ms: u64,
  pub memory_limit_mb: u64,
  pub points: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HiddenTest {
  pub id: String,
  pub code: String,
  pub meta: Option<TestMeta>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TestMeta {
  pub label: Option<String>,
  pub weight: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Rubric {
  pub rule: Vec<RubricRule>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RubricRule {
  pub test: String,
  pub points: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Submission {
  pub meta: SubmissionMeta,
  pub solution: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SubmissionMeta {
  pub student_id: String,
  pub problem_id: String,
  pub timestamp: u64,
  pub language: String,
  pub app_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExecutionResult {
  pub stdout: String,
  pub stderr: String,
  pub exit_code: i32,
  pub fuel_used: u64,
  pub peak_mem_kb: u64,
  pub termination: TerminationReason,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum TerminationReason {
  Success,
  Timeout,
  OutOfMemory,
  Crash,
  CompilationFailed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Revision {
  pub id: i64,
  pub session_id: i64,
  pub code: String,
  pub created_at: i64,
  pub fuel_used: Option<u64>,
  pub peak_mem_kb: Option<u64>,
  pub tests_passed: Option<u32>,
  pub tests_total: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TestCase {
  pub id: i64,
  pub problem_id: String,
  pub label: Option<String>,
  pub test_code: String,
  pub created_at: i64,
  pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Grade {
  pub submission_id: i64,
  pub raw_score: f64,
  pub final_score: Option<f64>,
  pub llm_feedback: Option<String>,
  pub teacher_feedback: Option<String>,
  pub feedback_locked: bool,
}
