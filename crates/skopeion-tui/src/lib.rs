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
use tokio::runtime::Runtime;

pub mod app;
pub mod app_tests;
pub mod markdown;
pub mod ui;

use app::App;
use ui::ui;

pub fn run_tui(skp_path: Option<PathBuf>) -> Result<()> {
  let rt = Runtime::new()?;
  enable_raw_mode()?;
  let mut stdout = io::stdout();
  execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
  let backend = CrosstermBackend::new(stdout);
  let mut terminal = Terminal::new(backend)?;

  let mut app = App::new(skp_path);
  let res = rt.block_on(async {
    app
      .init()
      .await
      .map_err(|e| anyhow::anyhow!(e.to_string()))?;
    run_app(&mut terminal, &mut app).await
  });

  disable_raw_mode()?;
  execute!(
    terminal.backend_mut(),
    LeaveAlternateScreen,
    DisableMouseCapture
  )?;
  terminal.show_cursor()?;
  if let Err(err) = res {
    eprintln!("{:?}", err);
  }
  Ok(())
}

async fn run_app<B: ratatui::backend::Backend>(
  terminal: &mut Terminal<B>,
  app: &mut App<'_>,
) -> Result<()> {
  loop {
    terminal.draw(|f| ui(f, app))?;
    if event::poll(std::time::Duration::from_millis(50))? {
      if let Event::Key(key) = event::read()? {
        if key.kind == KeyEventKind::Press {
          match (key.code, key.modifiers) {
            (KeyCode::Char('c'), event::KeyModifiers::CONTROL) => return Ok(()),
            (KeyCode::Char('r'), event::KeyModifiers::CONTROL) => {
              if app.mode == app::AppMode::Student {
                app
                  .run_action()
                  .await
                  .map_err(|e| anyhow::anyhow!(e.to_string()))?;
              }
            }
            (KeyCode::Char('s'), event::KeyModifiers::CONTROL) => {
              if app.mode == app::AppMode::Student {
                app
                  .package_action()
                  .await
                  .map_err(|e| anyhow::anyhow!(e.to_string()))?;
              }
            }
            (KeyCode::Char('q'), _) => return Ok(()),
            (KeyCode::F(2), _) => app.toggle_mode(),
            (KeyCode::Tab, _) => app.cycle_focus(),
            (KeyCode::Enter, _) => {
              if app.show_identity_dialog {
                app.submit_identity();
              } else if app.show_file_picker {
                app
                  .submit_file_picker()
                  .await
                  .map_err(|e| anyhow::anyhow!(e.to_string()))?;
              } else if app.show_restore_dialog {
                app.restore_selected_revision();
              } else if app.active_pane == crate::ui::Pane::Metrics {
                app.show_restore_dialog = true;
              }
            }
            (KeyCode::Left, _) => {
              if !app.show_identity_dialog
                && !app.show_file_picker
                && app.active_pane == crate::ui::Pane::Metrics
              {
                app.previous_revision();
              } else {
                app.handle_input(key);
              }
            }
            (KeyCode::Right, _) => {
              if !app.show_identity_dialog
                && !app.show_file_picker
                && app.active_pane == crate::ui::Pane::Metrics
              {
                app.next_revision();
              } else {
                app.handle_input(key);
              }
            }
            _ => app.handle_input(key),
          }
        }
      }
    }
    if app.should_quit {
      return Ok(());
    }
  }
}
