use ratatui::{
  Frame,
  layout::{Constraint, Direction, Layout, Rect},
  style::{Color, Style, Stylize},
  text::Span,
  widgets::{Block, Borders, Cell, Clear, Paragraph, Row, Sparkline, Table},
};

use crate::app::{App, AppMode, Pane};

pub fn ui(f: &mut Frame, app: &mut App) {
  let main_chunks = Layout::default()
    .direction(Direction::Vertical)
    .constraints([Constraint::Min(0), Constraint::Length(1)])
    .split(f.area());

  match app.mode {
    AppMode::Student => render_student_mode(f, app, main_chunks[0]),
    AppMode::Teacher => render_teacher_mode(f, app, main_chunks[0]),
  }

  if app.hash_mismatch_warning {
    render_hash_mismatch_warning_dialog(f, f.area());
  }

  if app.show_restore_dialog {
    render_restore_dialog(f, f.area());
  }

  if app.show_identity_dialog {
    render_identity_dialog(f, app, f.area());
  }

  if app.show_file_picker && !app.show_identity_dialog {
    render_file_picker(f, app, f.area());
  }

  render_status_bar(f, app, main_chunks[1]);
}

fn render_identity_dialog(f: &mut Frame, app: &mut App, area: Rect) {
  let block = Block::default()
    .title(" Enter Student ID ")
    .borders(Borders::ALL)
    .style(Style::default().bg(Color::Blue).fg(Color::Yellow));
  let popup_area = centered_rect(50, 20, area);

  app.identity_input.set_block(block);
  f.render_widget(Clear, popup_area);
  f.render_widget(&app.identity_input, popup_area);
}

fn render_file_picker(f: &mut Frame, app: &mut App, area: Rect) {
  let block = Block::default()
    .title(" Enter Problem File Path (.skp) ")
    .borders(Borders::ALL)
    .style(Style::default().bg(Color::Magenta).fg(Color::White));
  let popup_area = centered_rect(60, 20, area);

  app.file_picker_input.set_block(block);
  f.render_widget(Clear, popup_area);
  f.render_widget(&app.file_picker_input, popup_area);
}

fn render_student_mode(f: &mut Frame, app: &mut App, area: Rect) {
  let student_chunks = Layout::default()
    .direction(Direction::Vertical)
    .constraints([Constraint::Min(0), Constraint::Length(4)]) // Increased sparkline area for two rows
    .split(area);

  let grid_chunks = Layout::default()
    .direction(Direction::Vertical)
    .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
    .split(student_chunks[0]);

  let top_chunks = Layout::default()
    .direction(Direction::Horizontal)
    .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
    .split(grid_chunks[0]);

  let bottom_chunks = Layout::default()
    .direction(Direction::Horizontal)
    .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
    .split(grid_chunks[1]);

  // Problem Pane
  let pb_style = if app.active_pane == Pane::Problem {
    Style::default().fg(Color::Yellow)
  } else {
    Style::default()
  };
  let markdown_content = "\
# Reverse a Linked List

Given the head of a singly linked list, reverse the list, and return the reversed list.

*Example 1:*
Input: `head = [1,2,3,4,5]`
Output: `[5,4,3,2,1]`
";
  let pb_text = crate::markdown::render_markdown(markdown_content);
  let problem_pane = Paragraph::new(pb_text).block(
    Block::default()
      .title(" Problem Description ")
      .borders(Borders::ALL)
      .border_style(pb_style),
  );
  f.render_widget(problem_pane, top_chunks[0]);

  // Editor Pane
  app.editor.set_block(
    Block::default()
      .title(" Code Editor ")
      .borders(Borders::ALL)
      .border_style(if app.active_pane == Pane::Editor {
        Style::default().fg(Color::Yellow)
      } else {
        Style::default()
      }),
  );
  f.render_widget(&app.editor, top_chunks[1]);

  // Tests Pane
  let tests_style = if app.active_pane == Pane::Tests {
    Style::default().fg(Color::Yellow)
  } else {
    Style::default()
  };
  if let Some(ta) = app.student_tests.get_mut(app.active_test_idx) {
    ta.set_block(
      Block::default()
        .title(" Test Pane (Inline Edit) ")
        .borders(Borders::ALL)
        .border_style(tests_style),
    );
    f.render_widget(&*ta, bottom_chunks[0]);
  } else {
    let empty = Paragraph::new("No tests available.").block(
      Block::default()
        .title(" Test Pane ")
        .borders(Borders::ALL)
        .border_style(tests_style),
    );
    f.render_widget(empty, bottom_chunks[0]);
  }

  // Metrics Pane
  let metrics_style = if app.active_pane == Pane::Metrics {
    Style::default().fg(Color::Yellow)
  } else {
    Style::default()
  };
  let metrics_pane = Paragraph::new("MCP: Connected\nFuel left: 1000\nMemory: 12MB/128MB").block(
    Block::default()
      .title(" Metrics / LLM ")
      .borders(Borders::ALL)
      .border_style(metrics_style),
  );
  f.render_widget(metrics_pane, bottom_chunks[1]);

  // Revision Timeline
  render_timeline(f, app, student_chunks[1]);
}

fn render_timeline(f: &mut Frame, app: &mut App, area: Rect) {
  let timeline_block = Block::default()
    .title(" Revision Timeline ")
    .borders(Borders::ALL);
  let inner_area = timeline_block.inner(area);
  f.render_widget(timeline_block, area);

  if inner_area.height < 2 {
    return;
  }

  let rows = Layout::default()
    .direction(Direction::Vertical)
    .constraints([Constraint::Length(1), Constraint::Length(1)])
    .split(inner_area);

  let fuel_data: Vec<u64> = app.revisions.iter().map(|r| r.fuel).collect();
  let tests_data: Vec<u64> = app.revisions.iter().map(|r| r.tests_passed).collect();

  // Fuel layout: left label, right sparkline
  let row1 = Layout::default()
    .direction(Direction::Horizontal)
    .constraints([Constraint::Length(6), Constraint::Min(0)])
    .split(rows[0]);
  f.render_widget(Paragraph::new("fuel  "), row1[0]);
  let fuel_spark = Sparkline::default()
    .data(&fuel_data)
    .max(100)
    .style(Style::default().fg(Color::LightRed));
  f.render_widget(fuel_spark, row1[1]);

  // Tests layout: left label, right sparkline
  let row2 = Layout::default()
    .direction(Direction::Horizontal)
    .constraints([Constraint::Length(6), Constraint::Min(0)])
    .split(rows[1]);
  f.render_widget(Paragraph::new("tests "), row2[0]);
  let test_spark = Sparkline::default()
    .data(&tests_data)
    .max(5)
    .style(Style::default().fg(Color::Green));
  f.render_widget(test_spark, row2[1]);

  if !app.revisions.is_empty() {
    let rev = &app.revisions[app.selected_revision];
    let tooltip = format!(
      " Rev {} (Fuel: {}, Tests: {}/{}) [Press Enter to Restore]",
      app.selected_revision, rev.fuel, rev.tests_passed, rev.tests_total
    );
    let tooltip_area = Rect {
      x: area.x + 20,
      y: area.y,
      width: tooltip.len() as u16,
      height: 1,
    };
    f.render_widget(
      Paragraph::new(tooltip).style(Style::default().fg(Color::Cyan)),
      tooltip_area,
    );

    // Cursor string over Sparklines
    for i in 0..2 {
      let cursor_area = Rect {
        x: row1[1].x + app.selected_revision as u16,
        y: rows[i].y,
        width: 1,
        height: 1,
      };
      f.render_widget(Block::default().bg(Color::White), cursor_area);
    }
  }
}

fn render_teacher_mode(f: &mut Frame, _app: &mut App, area: Rect) {
  let chunks = Layout::default()
    .direction(Direction::Vertical)
    .constraints([Constraint::Percentage(70), Constraint::Percentage(30)])
    .split(area);

  let header_cells = ["Student ID", "Score", "Test 1", "Test 2", "Test 3"]
    .iter()
    .map(|h| Cell::from(*h).style(Style::default().fg(Color::Yellow)));
  let header = Row::new(header_cells).height(1).bottom_margin(1);
  let rows = vec![
    Row::new(vec!["stu001", "100", "PASS", "PASS", "PASS"]),
    Row::new(vec!["stu002", "80", "PASS", "FAIL", "PASS"]),
  ];

  let table = Table::new(
    rows,
    [
      Constraint::Percentage(20),
      Constraint::Percentage(20),
      Constraint::Percentage(20),
      Constraint::Percentage(20),
      Constraint::Percentage(20),
    ],
  )
  .header(header)
  .block(
    Block::default()
      .title(" Submissions (Not Loaded) ")
      .borders(Borders::ALL),
  );
  f.render_widget(table, chunks[0]);

  let feedback = Paragraph::new(
    "Good job on the basic cases. Make sure to cover the edge case when the list is empty.",
  )
  .block(
    Block::default()
      .title(" Feedback (Select a student) ")
      .borders(Borders::ALL),
  );
  f.render_widget(feedback, chunks[1]);
}

fn render_status_bar(f: &mut Frame, app: &App, area: Rect) {
  let mode_str = match app.mode {
    AppMode::Student => "Student Mode",
    AppMode::Teacher => "Teacher Mode",
  };

  let p = Paragraph::new(Span::raw(format!(
    " [{}] | F2: switch mode | Tab: cycle focus | q: quit",
    mode_str
  )))
  .style(Style::default().bg(Color::Blue).fg(Color::White));
  f.render_widget(p, area);
}

fn render_hash_mismatch_warning_dialog(f: &mut Frame, area: Rect) {
  let dialog_area = centered_rect(60, 20, area);
  let p = Paragraph::new("WARNING: The problem file (.skp) hash differs from the one in your session.\nDo you want to continue with the current session anyway?\n\nPress 'y' to continue, or 'n' to start fresh.")
      .block(Block::default().title(" Hash Mismatch ").borders(Borders::ALL).style(Style::default().fg(Color::LightRed)))
      .style(Style::default().fg(Color::White));
  f.render_widget(Clear, dialog_area);
  f.render_widget(p, dialog_area);
}

fn render_restore_dialog(f: &mut Frame, area: Rect) {
  let dialog_area = centered_rect(60, 20, area);
  let p = Paragraph::new("Are you sure you want to restore this revision? Current unsaved code will be lost.\n\nPress 'y' to confirm, or 'n' to cancel.")
        .block(Block::default().title(" Confirm Restore ").borders(Borders::ALL).style(Style::default().fg(Color::LightRed)))
        .style(Style::default().fg(Color::White));

  f.render_widget(Clear, dialog_area); // clear the background
  f.render_widget(p, dialog_area);
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
  let popup_layout = Layout::default()
    .direction(Direction::Vertical)
    .constraints([
      Constraint::Percentage((100 - percent_y) / 2),
      Constraint::Percentage(percent_y),
      Constraint::Percentage((100 - percent_y) / 2),
    ])
    .split(r);

  Layout::default()
    .direction(Direction::Horizontal)
    .constraints([
      Constraint::Percentage((100 - percent_x) / 2),
      Constraint::Percentage(percent_x),
      Constraint::Percentage((100 - percent_x) / 2),
    ])
    .split(popup_layout[1])[1]
}
