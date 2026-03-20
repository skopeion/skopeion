#[cfg(test)]
mod tests {
  use crate::app::{App, AppMode};
  use crate::ui::Pane;

  #[test]
  fn test_app_new() {
    let app = App::new(None);
    assert_eq!(app.mode, AppMode::Student);
    assert_eq!(app.active_pane, Pane::Editor);
  }

  #[test]
  fn test_app_toggle_mode() {
    let mut app = App::new(None);
    app.toggle_mode();
    assert_eq!(app.mode, AppMode::Teacher);
    app.toggle_mode();
    assert_eq!(app.mode, AppMode::Student);
  }

  #[test]
  fn test_app_cycle_focus() {
    let mut app = App::new(None);
    assert_eq!(app.active_pane, Pane::Editor);
    app.cycle_focus();
    assert_eq!(app.active_pane, Pane::Tests);
    app.cycle_focus();
    assert_eq!(app.active_pane, Pane::Metrics);
    app.cycle_focus();
    assert_eq!(app.active_pane, Pane::Problem);
    app.cycle_focus();
    assert_eq!(app.active_pane, Pane::Editor);
  }

  #[test]
  fn test_app_revisions() {
    let mut app = App::new(None);
    app.revisions = vec![
      skopeion_core::types::Revision {
        id: 1,
        session_id: 1,
        code: String::new(),
        created_at: 0,
        fuel_used: Some(10),
        peak_mem_kb: Some(10),
        tests_passed: Some(1),
        tests_total: Some(1),
      },
      skopeion_core::types::Revision {
        id: 2,
        session_id: 1,
        code: String::new(),
        created_at: 1,
        fuel_used: Some(20),
        peak_mem_kb: Some(20),
        tests_passed: Some(1),
        tests_total: Some(1),
      },
      skopeion_core::types::Revision {
        id: 3,
        session_id: 1,
        code: String::new(),
        created_at: 2,
        fuel_used: Some(30),
        peak_mem_kb: Some(30),
        tests_passed: Some(1),
        tests_total: Some(1),
      },
    ];
    app.selected_revision = 2;

    assert_eq!(app.selected_revision, 2);
    app.next_revision(); // should not exceed len - 1
    assert_eq!(app.selected_revision, 2);

    app.previous_revision();
    assert_eq!(app.selected_revision, 1);

    app.previous_revision();
    assert_eq!(app.selected_revision, 0);

    app.previous_revision(); // should not go below 0
    assert_eq!(app.selected_revision, 0);
  }
}

#[cfg(test)]
mod config_tests {
  #[test]
  fn test_load_config() {
    let config = crate::app::load_config();
    // Just verify it doesn't panic and returns a default or loaded config
    assert!(config.student.is_none() || config.student.is_some());
  }
}
