#[cfg(test)]
mod tests {
  use crate::app::{App, AppMode, Pane};

  #[test]
  fn test_app_new() {
    let app = App::new();
    assert_eq!(app.mode, AppMode::Student);
    assert_eq!(app.active_pane, Pane::Editor);
  }

  #[test]
  fn test_app_toggle_mode() {
    let mut app = App::new();
    app.toggle_mode();
    assert_eq!(app.mode, AppMode::Teacher);
    app.toggle_mode();
    assert_eq!(app.mode, AppMode::Student);
  }

  #[test]
  fn test_app_cycle_focus() {
    let mut app = App::new();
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
    let mut app = App::new();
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
