pub mod student;
pub mod teacher;

use anyhow::Result;

pub async fn run_mcp_server(mode: &str) -> Result<()> {
  match mode {
    "student" => student::run_student_mcp().await,
    "teacher" => teacher::run_teacher_mcp().await,
    _ => anyhow::bail!("Unknown mode. Use 'student' or 'teacher'."),
  }
}
