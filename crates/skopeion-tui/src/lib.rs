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

pub mod app;
pub mod app_tests;
pub mod markdown;
pub mod ui;

use app::App;
use ui::ui;

pub fn run_tui() -> Result<()> {
  // setup terminal
  enable_raw_mode()?;
  let mut stdout = io::stdout();
  execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
  let backend = CrosstermBackend::new(stdout);
  let mut terminal = Terminal::new(backend)?;

  // create app and run it
  let app = App::new();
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
              if app.show_restore_dialog {
                app.restore_selected_revision();
              } else if app.active_pane == app::Pane::Editor && app.mode == app::AppMode::Student {
                app.editor.input(key);
              }
            }
            KeyCode::Char('n') | KeyCode::Esc => {
              if app.show_restore_dialog {
                app.show_restore_dialog = false;
              } else if app.active_pane == app::Pane::Editor && app.mode == app::AppMode::Student {
                app.editor.input(key);
              }
            }
            KeyCode::Char('q') => {
              if app.show_restore_dialog {
                app.show_restore_dialog = false;
              } else if app.active_pane == app::Pane::Editor && app.mode == app::AppMode::Student {
                app.editor.input(key);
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
              if app.mode == app::AppMode::Student {
                if app.show_restore_dialog {
                  app.restore_selected_revision();
                } else if app.active_pane != app::Pane::Editor {
                  app.show_restore_dialog = true;
                } else {
                  app.editor.input(key);
                }
              }
            }
            KeyCode::Left => {
              if app.active_pane != app::Pane::Editor {
                app.previous_revision();
              } else {
                app.editor.input(key);
              }
            }
            KeyCode::Right => {
              if app.active_pane != app::Pane::Editor {
                app.next_revision();
              } else {
                app.editor.input(key);
              }
            }
            _ => {
              if app.active_pane == app::Pane::Editor && app.mode == app::AppMode::Student {
                app.editor.input(key);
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
