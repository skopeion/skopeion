use serde::Deserialize;
use std::fs;
use std::path::PathBuf;
use tui_textarea::TextArea;

#[derive(Deserialize, Default)]
pub struct Config {
  pub student: Option<StudentConfig>,
}

#[derive(Deserialize, Default)]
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

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum AppMode {
  Student,
  Teacher,
}

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum Pane {
  Problem,
  Editor,
  Tests,
  Metrics,
}

pub struct Revision {
  pub fuel: u64,
  pub tests_passed: u64,
  pub tests_total: u64,
  pub code: String,
}

pub struct App<'a> {
  pub mode: AppMode,
  pub should_quit: bool,
  pub active_pane: Pane,
  pub editor: TextArea<'a>,

  // Config and identity
  pub config: Config,
  pub student_id: Option<String>,
  pub show_identity_dialog: bool,
  pub identity_input: TextArea<'a>,

  pub skp_path: Option<PathBuf>,
  pub show_file_picker: bool,
  pub file_picker_input: TextArea<'a>,

  // Dummy timeline data
  pub revisions: Vec<Revision>,
  pub selected_revision: usize,
  pub show_restore_dialog: bool,

  // M4 features
  pub hash_mismatch_warning: bool,
  pub student_tests: Vec<TextArea<'a>>,
  pub active_test_idx: usize,
}

impl<'a> Default for App<'a> {
  fn default() -> Self {
    Self::new(None)
  }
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

    let revisions = vec![
      Revision {
        fuel: 50,
        tests_passed: 1,
        tests_total: 5,
        code: "def solution():\n    return []\n".to_string(),
      },
      Revision {
        fuel: 60,
        tests_passed: 3,
        tests_total: 5,
        code: "def solution():\n    return [1]\n".to_string(),
      },
      Revision {
        fuel: 45,
        tests_passed: 5,
        tests_total: 5,
        code: "def solution():\n    return reversed()\n".to_string(),
      },
    ];

    let mut default_test = TextArea::default();
    default_test.insert_str("def test_simple():\n    assert solution() == []\n");

    App {
      mode: AppMode::Student,
      hash_mismatch_warning: true, // Show warning automatically for now to match prompt requirement
      student_tests: vec![default_test],
      active_test_idx: 0,
      should_quit: false,
      active_pane: Pane::Editor,
      editor,
      config,
      student_id,
      show_identity_dialog,
      identity_input,
      skp_path,
      show_file_picker,
      file_picker_input,
      revisions,
      selected_revision: 2,
      show_restore_dialog: false,
    }
  }

  pub fn submit_identity(&mut self) {
    if !self.identity_input.lines().is_empty() {
      self.student_id = Some(self.identity_input.lines()[0].clone());
    }
    self.show_identity_dialog = false;
  }

  pub fn submit_file_picker(&mut self) {
    if !self.file_picker_input.lines().is_empty() {
      let p = self.file_picker_input.lines()[0].clone();
      if !p.is_empty() {
        self.skp_path = Some(PathBuf::from(p));
      }
    }
    self.show_file_picker = false;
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
