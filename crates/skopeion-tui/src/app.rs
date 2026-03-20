use tui_textarea::TextArea;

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

  // Dummy timeline data
  pub revisions: Vec<Revision>,
  pub selected_revision: usize,
  pub show_restore_dialog: bool,
}

impl<'a> Default for App<'a> {
  fn default() -> Self {
    Self::new()
  }
}

impl<'a> App<'a> {
  pub fn new() -> App<'a> {
    let mut editor = TextArea::default();
    editor.insert_str("def solution():\n    pass\n");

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

    App {
      mode: AppMode::Student,
      should_quit: false,
      active_pane: Pane::Editor,
      editor,
      revisions,
      selected_revision: 2,
      show_restore_dialog: false,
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
