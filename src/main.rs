mod battle;
mod gear;
mod hero;
mod monster;
mod status;
mod ui;

use ui::Game;

fn main() -> iced::Result {
    iced::application(Game::default, Game::update, Game::view)
        .title("Iced Iced Baby: Battle!")
        .window_size((760.0, 820.0))
        .centered()
        .run()
}
