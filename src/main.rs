mod battle;
mod gear;
mod hero;
mod monster;
mod popups;
mod shop;
mod status;
mod sprites;
mod tiles;
mod ui;
mod world;

use ui::Game;

fn main() -> iced::Result {
    iced::application(Game::default, Game::update, Game::view)
        .subscription(Game::subscription)
        .title("Iced Iced Baby: Battle!")
        .window_size((760.0, 820.0))
        .centered()
        .run()
}
