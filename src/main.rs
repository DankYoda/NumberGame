mod battle;
mod creature;
mod element;
mod moves;
mod ui;

use ui::Game;

fn main() -> iced::Result {
    iced::application(Game::default, Game::update, Game::view)
        .title("Iced Iced Baby: Battle!")
        .window_size((720.0, 720.0))
        .centered()
        .run()
}
