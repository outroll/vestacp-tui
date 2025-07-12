use std::io;

use crossterm::event::{self, Event};
use ratatui::{Terminal, backend::CrosstermBackend};

mod config;
mod containers;
mod models;
mod templates;
mod ui;

use ui::{AppState, handle_events, render_ui};

fn main() {
    run_tui().unwrap();
}

fn run_tui() -> Result<(), io::Error> {
    let mut stdout = io::stdout();
    crossterm::execute!(
        stdout,
        crossterm::terminal::Clear(crossterm::terminal::ClearType::All)
    )?;
    crossterm::terminal::enable_raw_mode()?;
    let backend = CrosstermBackend::new(&mut stdout);
    let mut terminal = Terminal::new(backend)?;
    let mut app = AppState::default();

    loop {
        terminal.draw(|f| render_ui(f, &mut app))?;

        if event::poll(std::time::Duration::from_millis(200))? {
            if let Event::Key(key) = event::read()? {
                let should_quit = handle_events(&mut app, key);
                if should_quit {
                    break;
                }
            }
        }

        // Handle screen too small modal separately
        if app.show_screen_too_small_modal {
            if event::poll(std::time::Duration::from_millis(200))? {
                if let Event::Key(key) = event::read()? {
                    use crossterm::event::KeyCode;
                    match key.code {
                        KeyCode::Enter | KeyCode::Esc => {
                            app.show_screen_too_small_modal = false;
                        }
                        _ => {}
                    }
                }
            }
            continue;
        }
    }

    crossterm::terminal::disable_raw_mode()?;
    Ok(())
}
