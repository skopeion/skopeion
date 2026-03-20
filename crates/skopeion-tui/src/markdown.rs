use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use ratatui::{
  style::{Color, Modifier, Style},
  text::{Line, Span, Text},
};

pub fn render_markdown(md: &str) -> Text<'static> {
  let parser = Parser::new(md);
  let mut lines = Vec::new();
  let mut current_line = Vec::new();
  let mut current_style = Style::default();

  for event in parser {
    match event {
      Event::Text(text) | Event::Code(text) => {
        let text_string = text.into_string();
        current_line.push(Span::styled(text_string, current_style));
      }
      Event::SoftBreak | Event::HardBreak => {
        lines.push(Line::from(current_line.clone()));
        current_line.clear();
      }
      Event::Start(Tag::Heading { .. }) => {
        current_style = current_style.add_modifier(Modifier::BOLD).fg(Color::Yellow);
      }
      Event::End(TagEnd::Heading { .. }) => {
        lines.push(Line::from(current_line.clone()));
        lines.push(Line::from(""));
        current_line.clear();
        current_style = current_style
          .remove_modifier(Modifier::BOLD)
          .fg(Color::Reset);
      }
      Event::Start(Tag::Emphasis) => {
        current_style = current_style.add_modifier(Modifier::ITALIC);
      }
      Event::End(TagEnd::Emphasis) => {
        current_style = current_style.remove_modifier(Modifier::ITALIC);
      }
      Event::Start(Tag::Strong) => {
        current_style = current_style.add_modifier(Modifier::BOLD);
      }
      Event::End(TagEnd::Strong) => {
        current_style = current_style.remove_modifier(Modifier::BOLD);
      }
      Event::End(TagEnd::Paragraph) => {
        if !current_line.is_empty() {
          lines.push(Line::from(current_line.clone()));
          current_line.clear();
        }
        lines.push(Line::from(""));
      }
      _ => {}
    }
  }
  if !current_line.is_empty() {
    lines.push(Line::from(current_line));
  }
  Text::from(lines)
}
