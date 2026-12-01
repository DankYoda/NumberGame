# Iced Battler

A small turn-based creature battle game I'm using to learn Rust and iced.
(It started out as the classic number guessing game.)

## How to play

- Pick a partner: **Emberpup** (Fire), **Tidalfin** (Water), or **Sproutle** (Grass).
- A random wild creature challenges you.
- Each turn, choose one of your 4 moves or drink a Potion (+20 HP, 3 per battle).
- Fire beats Grass, Grass beats Water, Water beats Fire. Moves that match the user's type get a 1.5x bonus.
- The faster creature acts first. Potions always go first.
- Moves use up PP. If every move is out of PP, you can only Struggle, which also damages you.

## Run

```sh
cargo run
cargo test
```
