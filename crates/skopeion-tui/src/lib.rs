use anyhow::Result;
use ratatui::{
  Terminal,
  backend::CrosstermBackend,
  crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
  },
};
use std::io;
use std::path::PathBuf;

pub mod app;
pub mod app_tests;
pub mod markdown;
pub mod ui;

use app::App;
use ui::ui;

pub fn run_tui(skp_path: Option<PathBuf>) -> Result<()> {
  // setup terminal
  enable_raw_mode()?;
  let mut stdout = io::stdout();
  execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
  let backend = CrosstermBackend::new(stdout);
  let mut terminal = Terminal::new(backend)?;

  // create app and run it
  let app = App::new(skp_path);
  let res = run_app(&mut terminal, app);

  // restore terminal
  disable_raw_mode()?;
  execute!(
    terminal.backend_mut(),
    LeaveAlternateScreen,
    DisableMouseCapture
  )?;
  terminal.show_cursor()?;

  if let Err(err) = res {
    println!("{:?}", err);
  }

  Ok(())
}

fn run_app<B: ratatui::backend::Backend>(terminal: &mut Terminal<B>, mut app: App) -> Result<()> {
  loop {
    terminal.draw(|f| ui(f, &mut app))?;

    if event::poll(std::time::Duration::from_millis(50))? {
      if let Event::Key(key) = event::read()? {
        if key.kind == KeyEventKind::Press {
          match key.code {
            KeyCode::Char('c')
              if key
                .modifiers
                .contains(ratatui::crossterm::event::KeyModifiers::CONTROL) =>
            {
              return Ok(());
            }
            KeyCode::Char('y') => {
              if app.hash_mismatch_warning {
                app.hash_mismatch_warning = false;
              } else if app.show_restore_dialog {
                app.restore_selected_revision();
              } else if app.show_identity_dialog {
                app.identity_input.input(key);
              } else if app.show_file_picker {
                app.file_picker_input.input(key);
              } else if app.active_pane == app::Pane::Editor && app.mode == app::AppMode::Student {
                app.editor.input(key);
              } else if app.active_pane == app::Pane::Tests && app.mode == app::AppMode::Student {
                if let Some(ta) = app.student_tests.get_mut(app.active_test_idx) {
                  ta.input(key);
                }
              }
            }
            KeyCode::Char('n') | KeyCode::Esc => {
              if app.hash_mismatch_warning {
                if key.code == KeyCode::Char('n') {
                  app.hash_mismatch_warning = false;
                  // start fresh mock
                }
              } else if app.show_restore_dialog {
                app.show_restore_dialog = false;
              } else if app.show_identity_dialog {
                if key.code == KeyCode::Esc {
                  app.should_quit = true;
                } else {
                  app.identity_input.input(key);
                }
              } else if app.show_file_picker {
                if key.code == KeyCode::Esc {
                  app.should_quit = true;
                } else {
                  app.file_picker_input.input(key);
                }
              } else if app.active_pane == app::Pane::Editor && app.mode == app::AppMode::Student {
                app.editor.input(key);
              } else if app.active_pane == app::Pane::Tests && app.mode == app::AppMode::Student {
                if let Some(ta) = app.student_tests.get_mut(app.active_test_idx) {
                  ta.input(key);
                }
              }
            }
            KeyCode::Char('q') => {
              if app.hash_mismatch_warning {
                app.should_quit = true;
              } else if app.show_restore_dialog {
                app.show_restore_dialog = false;
              } else if app.show_identity_dialog {
                app.identity_input.input(key);
              } else if app.show_file_picker {
                app.file_picker_input.input(key);
              } else if app.active_pane == app::Pane::Editor && app.mode == app::AppMode::Student {
                app.editor.input(key);
              } else if app.active_pane == app::Pane::Tests && app.mode == app::AppMode::Student {
                if let Some(ta) = app.student_tests.get_mut(app.active_test_idx) {
                  ta.input(key);
                }
              } else {
                app.should_quit = true;
              }
            }
            KeyCode::F(2) => {
              app.toggle_mode();
            }
            KeyCode::Tab => {
              app.cycle_focus();
            }
            KeyCode::Enter => {
              if app.hash_mismatch_warning {
                app.hash_mismatch_warning = false;
              } else if app.show_identity_dialog {
                app.submit_identity();
              } else if app.show_file_picker {
                app.submit_file_picker();
              } else if app.mode == app::AppMode::Student {
                if app.show_restore_dialog {
                  app.restore_selected_revision();
                } else if app.active_pane == app::Pane::Editor {
                  app.editor.input(key);
                } else if app.active_pane == app::Pane::Tests {
                  if let Some(ta) = app.student_tests.get_mut(app.active_test_idx) {
                    ta.input(key);
                  }
                } else {
                  app.show_restore_dialog = true;
                }
              }
            }
            KeyCode::Left => {
              if app.hash_mismatch_warning {
                // ignore
              } else if app.show_identity_dialog {
                app.identity_input.input(key);
              } else if app.show_file_picker {
                app.file_picker_input.input(key);
              } else if app.active_pane == app::Pane::Editor {
                app.editor.input(key);
              } else if app.active_pane == app::Pane::Tests {
                if let Some(ta) = app.student_tests.get_mut(app.active_test_idx) {
                  ta.input(key);
                }
              } else {
                app.previous_revision();
              }
            }
            KeyCode::Right => {
              if app.hash_mismatch_warning {
                // ignore
              } else if app.show_identity_dialog {
                app.identity_input.input(key);
              } else if app.show_file_picker {
                app.file_picker_input.input(key);
              } else if app.active_pane == app::Pane::Editor {
                app.editor.input(key);
              } else if app.active_pane == app::Pane::Tests {
                if let Some(ta) = app.student_tests.get_mut(app.active_test_idx) {
                  ta.input(key);
                }
              } else {
                app.next_revision();
              }
            }
            _ => {
              if app.hash_mismatch_warning {
                // ignore
              } else if app.show_identity_dialog {
                app.identity_input.input(key);
              } else if app.show_file_picker {
                app.file_picker_input.input(key);
              } else if app.active_pane == app::Pane::Editor && app.mode == app::AppMode::Student {
                app.editor.input(key);
              } else if app.active_pane == app::Pane::Tests && app.mode == app::AppMode::Student {
                if let Some(ta) = app.student_tests.get_mut(app.active_test_idx) {
                  ta.input(key);
                }
              }
            }
          }
        }
      }
    }
    if app.should_quit {
      return Ok(());
    }
  }
}
