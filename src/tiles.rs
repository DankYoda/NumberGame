//! Overworld tile art and the map widget.
//!
//! Ground tiles are a base color plus scattered details (grass blades, pebbles, waves) placed by
//! hashing the tile's map position, so every tile looks a little different but never changes.
//! Trees, mountains and the camp tent are hand-drawn grids, like the battle sprites.

use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

use crate::sprites::{self, rgb, Grid, Legend, Sprite, SIZE, TRANSPARENT};
use crate::world::{Pos, Tile, World, HEIGHT, WIDTH};

/// Tiles shown across and down. Odd, so the hero can stand in the middle.
pub const VIEW_COLS: i32 = 13;
pub const VIEW_ROWS: i32 = 11;
/// Screen pixels per tile pixel.
pub const TILE_SCALE: f32 = 3.0;

/// A snapshot of the part of the world around the hero, ready to draw.
pub struct MapView {
    /// Map position of the top-left tile shown.
    corner: Pos,
    hero: (Pos, Sprite),
    monsters: Vec<(Pos, Sprite)>,
}

impl MapView {
    pub fn new(world: &World, hero: Sprite) -> Self {
        // Keep the hero centered, but stop scrolling at the edges of the map.
        let corner = Pos {
            x: (world.hero.x - VIEW_COLS / 2).clamp(0, WIDTH as i32 - VIEW_COLS),
            y: (world.hero.y - VIEW_ROWS / 2).clamp(0, HEIGHT as i32 - VIEW_ROWS),
        };
        let monsters = world.roamers.iter().filter_map(|m| Some((m.pos, sprites::monster(&m.monster.name)?))).collect();
        MapView { corner, hero: (world.hero, hero), monsters }
    }

    pub fn view<'a, Message: 'a>(self) -> Element<'a, Message> {
        let tile = SIZE as f32 * TILE_SCALE;
        Canvas::new(self).width(Length::Fixed(VIEW_COLS as f32 * tile)).height(Length::Fixed(VIEW_ROWS as f32 * tile)).into()
    }

    /// Screen position of a map position's top-left corner.
    fn screen(&self, pos: Pos) -> Point {
        let tile = SIZE as f32 * TILE_SCALE;
        Point::new((pos.x - self.corner.x) as f32 * tile, (pos.y - self.corner.y) as f32 * tile)
    }
}

impl<Message> canvas::Program<Message> for MapView {
    type State = ();

    fn draw(&self, _state: &(), renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        for row in 0..VIEW_ROWS {
            for col in 0..VIEW_COLS {
                let pos = Pos { x: self.corner.x + col, y: self.corner.y + row };
                draw_tile(&mut frame, pos, self.screen(pos), TILE_SCALE);
            }
        }
        for (pos, sprite) in self.monsters.iter().chain([&self.hero]) {
            sprite.draw(&mut frame, self.screen(*pos), TILE_SCALE);
        }
        vec![frame.into_geometry()]
    }
}

// ============================================================================
// Painting
// ============================================================================

/// Draws into one tile's 16x16 square.
struct Painter<'a> {
    frame: &'a mut Frame,
    origin: Point,
    px: f32,
    pos: Pos,
}

impl Painter<'_> {
    fn rect(&mut self, x: u32, y: u32, w: u32, h: u32, color: Color) {
        let at = Point::new(self.origin.x + x as f32 * self.px, self.origin.y + y as f32 * self.px);
        self.frame.fill_rectangle(at, Size::new(w as f32 * self.px, h as f32 * self.px), color);
    }

    fn fill(&mut self, color: Color) {
        self.rect(0, 0, SIZE as u32, SIZE as u32, color);
    }

    /// `count` little `w` x `h` marks, scattered the same way every time for this tile.
    fn scatter(&mut self, salt: u32, count: u32, w: u32, h: u32, color: Color) {
        for i in 0..count {
            let r = hash(self.pos, salt * 64 + i);
            let x = r % (SIZE as u32 - w + 1);
            let y = (r >> 8) % (SIZE as u32 - h + 1);
            self.rect(x, y, w, h, color);
        }
    }

    fn grid(&mut self, grid: &Grid, legend: Legend) {
        for (y, line) in grid.iter().enumerate() {
            for (x, ch) in line.chars().enumerate() {
                if ch == TRANSPARENT {
                    continue;
                }
                if let Some((_, color)) = legend.iter().find(|(c, _)| *c == ch) {
                    self.rect(x as u32, y as u32, 1, 1, *color);
                }
            }
        }
    }
}

/// A stable pseudo-random number for a tile.
fn hash(pos: Pos, salt: u32) -> u32 {
    let mut h = (pos.x as u32).wrapping_mul(0x9E37_79B1) ^ (pos.y as u32).wrapping_mul(0x85EB_CA77) ^ salt.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^ (h >> 15)
}

fn draw_tile(frame: &mut Frame, pos: Pos, origin: Point, px: f32) {
    let mut p = Painter { frame, origin, px, pos };
    match World::tile(pos) {
        Tile::Grass => grass(&mut p),
        Tile::Flowers => {
            grass(&mut p);
            for i in 0..3 {
                let r = hash(pos, 900 + i);
                let (x, y) = (1 + r % 13, 1 + (r >> 8) % 13);
                let petal = [rgb(0xf5f5f4), rgb(0xf9a8d4), rgb(0xc4b5fd)][(r >> 16) as usize % 3];
                p.rect(x - 1, y, 3, 1, petal);
                p.rect(x, y - 1, 1, 3, petal);
                p.rect(x, y, 1, 1, rgb(0xfacc15));
            }
        }
        Tile::Forest => forest_floor(&mut p),
        Tile::Road => {
            p.fill(rgb(0xb89462));
            p.scatter(1, 8, 1, 1, rgb(0x93734a));
            p.scatter(2, 5, 2, 1, rgb(0xcfae7f));
        }
        Tile::Bridge => {
            p.fill(rgb(0x9a6a3a));
            for x in (3..SIZE as u32).step_by(4) {
                p.rect(x, 0, 1, 16, rgb(0x6b4423));
            }
            p.rect(0, 0, 16, 2, rgb(0x5c3a1e));
            p.rect(0, 14, 16, 2, rgb(0x5c3a1e));
        }
        Tile::Water => {
            p.fill(rgb(0x2d6cc0));
            p.scatter(1, 5, 3, 1, rgb(0x5b93dc));
            p.scatter(2, 3, 1, 1, rgb(0x9cc3f0));
        }
        Tile::Ruins => {
            p.fill(rgb(0x8a8580));
            let seam = rgb(0x6e6a65);
            p.rect(0, 7, 16, 1, seam);
            p.rect(0, 15, 16, 1, seam);
            p.rect(4, 0, 1, 7, seam);
            p.rect(12, 8, 1, 7, seam);
            p.scatter(1, 2, 1, 1, rgb(0x5f5a55));
            p.scatter(2, 2, 1, 1, rgb(0x6b7f45));
        }
        Tile::Wall => {
            p.fill(rgb(0x57524c));
            let mortar = rgb(0x3f3b37);
            for band in 0..4 {
                p.rect(0, band * 4 + 3, 16, 1, mortar);
                let offsets = if band % 2 == 0 { [4, 12] } else { [0, 8] };
                for x in offsets {
                    p.rect(x, band * 4, 1, 3, mortar);
                }
            }
            p.rect(0, 0, 16, 1, rgb(0x7a746d));
        }
        Tile::Cave => {
            p.fill(rgb(0x3a2e28));
            p.scatter(1, 10, 1, 1, rgb(0x2b211c));
            p.scatter(2, 6, 1, 1, rgb(0x4d3e35));
            if hash(pos, 3) % 4 == 0 {
                p.scatter(4, 1, 1, 2, rgb(0x67e8f9));
            }
        }
        Tile::Tree => {
            // Pines in the forest, round oaks everywhere else.
            if [(0, -1), (0, 1), (-1, 0), (1, 0)].iter().any(|(dx, dy)| World::tile(Pos { x: pos.x + dx, y: pos.y + dy }) == Tile::Forest) {
                forest_floor(&mut p);
                p.grid(&PINE, TREE_LEGEND);
            } else {
                grass(&mut p);
                p.grid(&OAK, TREE_LEGEND);
            }
        }
        Tile::Mountain => {
            p.fill(rgb(0x45403b));
            p.grid(&MOUNTAIN, MOUNTAIN_LEGEND);
        }
        Tile::Camp => {
            grass(&mut p);
            p.grid(&TENT, TENT_LEGEND);
        }
    }
}

fn grass(p: &mut Painter) {
    p.fill(rgb(0x5b9a35));
    p.scatter(10, 10, 1, 2, rgb(0x4a8229));
    p.scatter(11, 5, 1, 1, rgb(0x74b84a));
}

fn forest_floor(p: &mut Painter) {
    p.fill(rgb(0x2f5d22));
    p.scatter(20, 12, 1, 1, rgb(0x264d1b));
    p.scatter(21, 6, 2, 1, rgb(0x3f7330));
    p.scatter(22, 2, 1, 1, rgb(0x5c4a2a));
}

// ============================================================================
// Hand-drawn tiles
// ============================================================================

const TREE_LEGEND: Legend = &[
    ('G', rgb(0x5fae45)), // lit leaves
    ('g', rgb(0x3b7d2b)), // leaves
    ('d', rgb(0x24521a)), // shaded leaves
    ('t', rgb(0x6b4423)), // trunk
    ('T', rgb(0x4a2e17)), // trunk shadow
    ('s', rgb(0x1f3d14)), // shadow on the ground
];

#[rustfmt::skip]
const OAK: Grid = [
    "................",
    ".....dggggd.....",
    "...dgGGgggggd...",
    "..dgGGgggggggd..",
    ".dgGGgggggGgggd.",
    ".dgGgggggGGgggd.",
    ".dggggggggggggd.",
    ".ddgggggggggGgd.",
    "..dgggGgggggggd.",
    "..ddggggggggdd..",
    "....dddggddd....",
    "......tTtt......",
    "......tTtt......",
    "......tTtt......",
    ".....sttTts.....",
    "....sssssssss...",
];

#[rustfmt::skip]
const PINE: Grid = [
    "................",
    ".......dd.......",
    "......dgGd......",
    ".....dgGggd.....",
    "....dggGgggd....",
    "......dgGd......",
    ".....dgGggd.....",
    "....dgGggggd....",
    "...dggGgggggd...",
    ".....dgGggd.....",
    "....dgGggggd....",
    "...dgGgggggdd...",
    "..ddddddddddddd.",
    ".......tT.......",
    ".......tT.......",
    "......sttTs.....",
];

const MOUNTAIN_LEGEND: Legend = &[
    ('r', rgb(0x78716c)), // rock
    ('R', rgb(0xa8a29e)), // lit rock
    ('w', rgb(0xe7e5e4)), // snow
    ('k', rgb(0x3a3532)), // crevice
];

#[rustfmt::skip]
const MOUNTAIN: Grid = [
    "................",
    "......w.........",
    ".....wwr........",
    "....wRrrr.......",
    "....Rrrkrr...w..",
    "...Rrrkrrrr.wwr.",
    "..RRrkrrrrrRrrrr",
    "..Rrrrrkrrrrrkrr",
    ".RrrkrrrrrRrrrkr",
    ".RrrrrkrrRrrrrrr",
    "RrrkrrrrRrrkrrrr",
    "RrrrrrrkrrrrrrRr",
    "rrrrkrrrrrkrrrrr",
    "rrkrrrrrrrrrkrrr",
    "rrrrrrkrrrrrrrrr",
    "rrrrrrrrrrrrrrrr",
];

const TENT_LEGEND: Legend = &[
    ('c', rgb(0xe7d7b1)), // canvas
    ('C', rgb(0xc2ad83)), // canvas in shade
    ('o', rgb(0x3b2a1a)), // doorway
    ('p', rgb(0x6b4423)), // pole
    ('f', rgb(0xf97316)), // flame
    ('y', rgb(0xfacc15)), // flame tip
    ('l', rgb(0x5c3a1e)), // log
    ('s', rgb(0x78716c)), // stone
];

#[rustfmt::skip]
const TENT: Grid = [
    "................",
    ".......p........",
    "......pcC.......",
    ".....cccCC......",
    "....cccoCCC.....",
    "...cccooCCCC....",
    "..cccoooCCCCC...",
    ".cccooooCCCCCC..",
    "cccoooooCCCCCCC.",
    "................",
    "...........y....",
    "..........yfy...",
    ".........sfyfs..",
    ".........llfll..",
    "..........sss...",
    "................",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_grids_are_16_by_16_and_fully_colored() {
        for (grid, legend) in [(&OAK, TREE_LEGEND), (&PINE, TREE_LEGEND), (&MOUNTAIN, MOUNTAIN_LEGEND), (&TENT, TENT_LEGEND)] {
            for line in grid {
                assert_eq!(line.chars().count(), SIZE, "{line:?}");
                for ch in line.chars().filter(|&c| c != TRANSPARENT) {
                    assert!(legend.iter().any(|(c, _)| *c == ch), "{ch:?} missing from legend");
                }
            }
        }
    }

    #[test]
    fn the_view_stays_on_the_map() {
        let mut world = World::new(&mut rand::rng());
        for hero in [Pos { x: 1, y: 1 }, Pos { x: WIDTH as i32 - 2, y: HEIGHT as i32 - 2 }] {
            world.hero = hero;
            let view = MapView::new(&world, sprites::monster("Goblin").unwrap());
            assert!(view.corner.x >= 0 && view.corner.x + VIEW_COLS <= WIDTH as i32);
            assert!(view.corner.y >= 0 && view.corner.y + VIEW_ROWS <= HEIGHT as i32);
        }
    }
}
