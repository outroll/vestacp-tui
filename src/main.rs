use std::io;

mod config;
mod container_ctrl;
mod models;
mod templates;
mod ui;

use ui::App;

fn main() {
    run_tui().unwrap();
}

fn run_tui() -> Result<(), io::Error> {
    let mut terminal = ratatui::init();
    let app_result = App::load().run(&mut terminal);
    ratatui::restore();

    app_result
}
