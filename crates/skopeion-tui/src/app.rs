use ratatui::crossterm::event;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use tui_textarea::TextArea;

use crate::ui::Pane;
use skopeion_core::db;
use skopeion_core::types::{Problem, Revision, TestCase};

#[derive(Deserialize, Serialize, Default)]
pub struct Config {
  pub student: Option<StudentConfig>,
}

#[derive(Deserialize, Serialize, Default)]
pub struct StudentConfig {
  pub id: Option<String>,
  pub submissions_dir: Option<PathBuf>,
}

pub fn load_config() -> Config {
  let mut config = Config::default();
  if let Some(config_dir) = dirs::config_dir() {
    let config_path = config_dir.join("skopeion/config.toml");
    if let Ok(content) = fs::read_to_string(config_path) {
      if let Ok(parsed) = toml::from_str(&content) {
        config = parsed;
      }
    }
  }
  config
}

pub fn save_config(config: &Config) -> Result<(), Box<dyn std::error::Error>> {
  if let Some(config_dir) = dirs::config_dir() {
    let skopeion_config_dir = config_dir.join("skopeion");
    fs::create_dir_all(&skopeion_config_dir)?;
    let config_path = skopeion_config_dir.join("config.toml");
    let content = toml::to_string(config)?;
    fs::write(config_path, content)?;
  }
  Ok(())
}

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum AppMode {
  Student,
  Teacher,
}

pub struct App<'a> {
  pub mode: AppMode,
  pub should_quit: bool,
  pub active_pane: Pane,
  pub editor: TextArea<'a>,

  // DB interaction
  pub db_conn: Option<libsql::Connection>,
  pub session_id: Option<i64>,

  // Config and identity
  pub config: Config,
  pub student_id: Option<String>,
  pub show_identity_dialog: bool,
  pub identity_input: TextArea<'a>,

  pub skp_path: Option<PathBuf>,
  pub problem: Option<Problem>,
  pub show_file_picker: bool,
  pub file_picker_input: TextArea<'a>,

  // Timeline data
  pub revisions: Vec<Revision>,
  pub selected_revision: usize,
  pub show_restore_dialog: bool,

  // M4 features
  pub hash_mismatch_warning: bool,
  pub student_tests: Vec<TextArea<'a>>,
  pub test_cases: Vec<TestCase>,
  pub active_test_idx: usize,

  // M7 features
  pub last_run_error: Option<String>,
}

impl<'a> App<'a> {
  pub fn new(skp_path: Option<PathBuf>) -> App<'a> {
    let mut editor = TextArea::default();
    editor.insert_str("def solution():\n    pass\n");

    let config = load_config();
    let student_id = config.student.as_ref().and_then(|s| s.id.clone());
    let identity_input = TextArea::default();

    let file_picker_input = TextArea::default();

    let show_identity_dialog = student_id.is_none();
    let show_file_picker = skp_path.is_none();

    App {
      mode: AppMode::Student,
      hash_mismatch_warning: false,
      student_tests: Vec::new(),
      test_cases: Vec::new(),
      active_test_idx: 0,
      last_run_error: None,
      should_quit: false,
      active_pane: Pane::Editor,
      editor,
      db_conn: None,
      session_id: None,
      config,
      student_id,
      show_identity_dialog,
      identity_input,
      skp_path,
      problem: None,
      show_file_picker,
      file_picker_input,
      revisions: Vec::new(),
      selected_revision: 0,
      show_restore_dialog: false,
    }
  }

  pub fn submit_identity(&mut self) {
    if !self.identity_input.lines().is_empty() {
      let id = self.identity_input.lines()[0].clone();
      if !id.is_empty() {
        self.student_id = Some(id.clone());
        if self.config.student.is_none() {
          self.config.student = Some(StudentConfig::default());
        }
        if let Some(ref mut student) = self.config.student {
          student.id = Some(id);
        }
        let _ = save_config(&self.config);
      }
    }
    self.show_identity_dialog = false;
  }

  pub async fn init(&mut self) -> Result<(), Box<dyn std::error::Error>> {
    let home_dir = dirs::data_local_dir()
      .ok_or("Could not determine local data directory")?
      .join("skopeion");
    fs::create_dir_all(&home_dir)?;

    let db_path = home_dir.join("skopeion.db");
    let db = libsql::Builder::new_local(db_path).build().await?;
    let conn = db.connect()?;
    db::run_migrations(&conn).await?;
    self.db_conn = Some(conn);

    if let Some(path) = self.skp_path.clone() {
      self.load_problem(path).await?;
    }

    Ok(())
  }

  pub async fn load_problem(&mut self, path: PathBuf) -> Result<(), Box<dyn std::error::Error>> {
    let problem = skopeion_core::archive::read_skp(&path)?;
    let skp_hash = "mock_hash"; // TODO: Implement real hashing

    if let Some(conn) = &self.db_conn {
      db::upsert_problem(conn, &problem, skp_hash).await?;
      let session_id = db::get_or_create_session(conn, &problem.manifest.id).await?;
      self.session_id = Some(session_id);

      // Load student tests
      let test_cases = db::get_student_tests(conn, &problem.manifest.id).await?;
      self.test_cases = test_cases;
      self.student_tests = self
        .test_cases
        .iter()
        .map(|tc| {
          let mut ta = TextArea::default();
          for line in tc.test_code.lines() {
            ta.insert_str(line);
            ta.insert_newline();
          }
          ta
        })
        .collect();

      // Load revisions
      let revisions = db::get_revisions(conn, session_id).await?;
      self.revisions = revisions;
      if !self.revisions.is_empty() {
        self.selected_revision = self.revisions.len() - 1;
        // Restore last code if not submitted?
        // For now just fill editor with template if no revisions, else last revision
        if let Some(last) = self.revisions.last() {
          self.editor = TextArea::default();
          for line in last.code.lines() {
            self.editor.insert_str(line);
            self.editor.insert_newline();
          }
        } else {
          self.editor = TextArea::default();
          for line in problem.template.lines() {
            self.editor.insert_str(line);
            self.editor.insert_newline();
          }
        }
      } else {
        self.editor = TextArea::default();
        for line in problem.template.lines() {
          self.editor.insert_str(line);
          self.editor.insert_newline();
        }
      }
    }

    self.problem = Some(problem);
    self.skp_path = Some(path);
    self.show_file_picker = false;

    Ok(())
  }

  pub async fn run_action(&mut self) -> Result<(), Box<dyn std::error::Error>> {
    if let (Some(problem), Some(session_id), Some(conn)) =
      (&self.problem, self.session_id, &self.db_conn)
    {
      let code = self.editor.lines().join("\n");
      let mut total_passed = 0;
      let mut total_tests = 0;
      let mut total_fuel = 0;
      let mut max_mem = 0;
      self.last_run_error = None;
      skopeion_sandbox::init()?;

      for (idx, ta) in self.student_tests.iter().enumerate() {
        let test_code = ta.lines().join("\n");
        let tc = &self.test_cases[idx];
        if !tc.active {
          continue;
        }

        total_tests += 1;
        let entry_point = &problem.manifest.entry_point;
        let language = &problem.manifest.language;
        let harness = skopeion_sandbox::compose_harness(&code, &test_code, entry_point, language)?;
        let result = skopeion_sandbox::execute(
          &harness,
          problem.manifest.time_limit_ms,
          problem.manifest.memory_limit_mb,
          language,
        );
        if result.termination == skopeion_core::types::TerminationReason::CompilationFailed {
          if self.last_run_error.is_none() {
            self.last_run_error = Some(format!("Compilation Failed:\n{}", result.stderr));
          }
        } else if result.termination != skopeion_core::types::TerminationReason::Success {
          if self.last_run_error.is_none() {
            self.last_run_error = Some(format!("{:?}:\n{}", result.termination, result.stderr));
          }
        }
        if result.termination == skopeion_core::types::TerminationReason::Success
          && result.exit_code == 0
        {
          total_passed += 1;
        }
        total_fuel += result.fuel_used;
        if result.peak_mem_kb > max_mem {
          max_mem = result.peak_mem_kb;
        }
      }

      // Record revision
      db::add_revision(
        conn,
        session_id,
        &code,
        Some(total_fuel),
        Some(max_mem),
        Some(total_passed),
        Some(total_tests),
      )
      .await?;

      // Refresh revisions
      self.revisions = db::get_revisions(conn, session_id).await?;
      self.selected_revision = self.revisions.len().saturating_sub(1);
    }
    Ok(())
  }

  pub async fn package_action(&mut self) -> Result<(), Box<dyn std::error::Error>> {
    if self.student_id.is_none() {
      self.show_identity_dialog = true;
      return Ok(());
    }

    if let (Some(problem), Some(student_id)) = (&self.problem, &self.student_id) {
      let submission = skopeion_core::types::Submission {
        meta: skopeion_core::types::SubmissionMeta {
          student_id: student_id.clone(),
          problem_id: problem.manifest.id.clone(),
          timestamp: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs(),
          language: "python".to_string(),
          app_version: "0.1.0".to_string(),
        },
        solution: self.editor.lines().join("\n"),
      };

      let submissions_dir = self
        .config
        .student
        .as_ref()
        .and_then(|s| s.submissions_dir.clone())
        .unwrap_or_else(|| dirs::home_dir().unwrap_or_else(|| std::path::PathBuf::from("/tmp")).join("skopeion-submissions"));

      fs::create_dir_all(&submissions_dir)?;
      let filename = format!(
        "{}_{}_{}.sks",
        student_id, problem.manifest.id, submission.meta.timestamp
      );
      let out_path = submissions_dir.join(filename);

      skopeion_core::archive::write_sks(out_path, &submission)?;

      // Update submitted_at in DB
      if let (Some(conn), Some(sid)) = (&self.db_conn, self.session_id) {
        conn
          .execute(
            "UPDATE sessions SET submitted_at = ?1 WHERE id = ?2",
            libsql::params![submission.meta.timestamp as i64, sid],
          )
          .await?;
      }
    }
    Ok(())
  }

  pub async fn submit_file_picker(&mut self) -> Result<(), Box<dyn std::error::Error>> {
    if !self.file_picker_input.lines().is_empty() {
      let p = self.file_picker_input.lines()[0].clone();
      if !p.is_empty() {
        self.load_problem(PathBuf::from(p)).await?;
      }
    }
    self.show_file_picker = false;
    Ok(())
  }

  pub fn add_test(&mut self) {
    if self.problem.is_some() {
      let mut ta = TextArea::default();
      ta.insert_str("def test_new():\n    assert solution() == ...\n");
      self.student_tests.push(ta);
      self.active_test_idx = self.student_tests.len() - 1;

      // Persistence to DB happens on "Run" or "Save" explicitly, or we can do it here
      // For M5, let's just keep them in memory until a "Run" action syncs everything.
    }
  }

  pub fn delete_test(&mut self) {
    if !self.student_tests.is_empty() {
      self.student_tests.remove(self.active_test_idx);
      if self.active_test_idx >= self.student_tests.len() && !self.student_tests.is_empty() {
        self.active_test_idx = self.student_tests.len() - 1;
      }
    }
  }

  pub fn handle_input(&mut self, key: event::KeyEvent) {
    if self.show_identity_dialog {
      self.identity_input.input(key);
    } else if self.show_file_picker {
      self.file_picker_input.input(key);
    } else if self.show_restore_dialog {
      // ignore mostly or handle y/n
      if key.code == event::KeyCode::Char('y') {
        self.restore_selected_revision();
      } else if key.code == event::KeyCode::Char('n') || key.code == event::KeyCode::Esc {
        self.show_restore_dialog = false;
      }
    } else if self.active_pane == Pane::Editor {
      self.editor.input(key);
    } else if self.active_pane == Pane::Tests {
      if let Some(ta) = self.student_tests.get_mut(self.active_test_idx) {
        ta.input(key);
      }
    }
  }

  pub fn toggle_mode(&mut self) {
    self.mode = match self.mode {
      AppMode::Student => AppMode::Teacher,
      AppMode::Teacher => AppMode::Student,
    };
  }

  pub fn cycle_focus(&mut self) {
    self.active_pane = match self.active_pane {
      Pane::Problem => Pane::Editor,
      Pane::Editor => Pane::Tests,
      Pane::Tests => Pane::Metrics,
      Pane::Metrics => Pane::Problem,
    };
  }

  pub fn next_revision(&mut self) {
    if self.selected_revision < self.revisions.len().saturating_sub(1) {
      self.selected_revision += 1;
    }
  }

  pub fn previous_revision(&mut self) {
    if self.selected_revision > 0 {
      self.selected_revision -= 1;
    }
  }

  pub fn restore_selected_revision(&mut self) {
    if let Some(rev) = self.revisions.get(self.selected_revision) {
      self.editor = TextArea::default();
      for line in rev.code.lines() {
        self.editor.insert_str(line);
        self.editor.insert_newline();
      }
      self.show_restore_dialog = false;
    }
  }
}
