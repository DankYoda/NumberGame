mod arena;
#[cfg(test)]
mod balance;
mod battle;
mod dialogue;
mod gear;
mod hero;
mod monster;
mod notices;
mod png;
mod popups;
mod save;
mod shop;
mod stage;
mod status;
mod sprites;
mod tiles;
mod walk;
mod ui;
mod world;

use ui::Game;

fn main() -> iced::Result {
    // `cargo run -- --export-map [file.png]` saves a picture of the whole world instead of playing.
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--export-map") {
        let path = std::path::PathBuf::from(args.get(i + 1).map_or("world-map.png", String::as_str));
        let mut rng = rand::rng();
        let hero = hero::Hero::new(&mut rng);
        let world = world::World::new(&mut rng);
        match tiles::export_png(&world, sprites::hero_facing(&hero, world.facing), &path, 2) {
            Ok(()) => println!("Saved the world map to {}", path.display()),
            Err(e) => eprintln!("Couldn't save {}: {e}", path.display()),
        }
        return Ok(());
    }

    iced::application(Game::default, Game::update, Game::view)
        .subscription(Game::subscription)
        .theme(ui::theme)
        .title("Iced Iced Baby: Battle!")
        .window_size((960.0, 860.0))
        .centered()
        .run()
}
