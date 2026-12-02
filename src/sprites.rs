//! Pixel-art sprites, drawn as text grids and painted onto an iced `Canvas`.
//!
//! Each grid is 16 rows of 16 characters. A `.` is transparent, `*` is the
//! "trim" color (the item's rarity color for gear), and every other character
//! is looked up in the layer's legend. The hero is built by stacking layers:
//! body, then armor, helmet, and weapon, so equipped gear shows on the sprite. On the map the
//! hero turns to face the way they're going: the side view (mirrored for left), front, or back.

use iced::mouse;
use iced::widget::canvas::{self, Canvas};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

use crate::gear::{Armor, Weapon};
use crate::hero::Hero;
use crate::ui::rarity_color;
use crate::world::{Dir, Villager};

pub const SIZE: usize = 16;
pub(crate) const TRANSPARENT: char = '.';
const TRIM: char = '*';

pub(crate) type Grid = [&'static str; SIZE];
pub(crate) type Legend = &'static [(char, Color)];

pub(crate) const fn rgb(hex: u32) -> Color {
    Color::from_rgb8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

// ============================================================================
// Sprite
// ============================================================================

/// Something to paint pixels onto: the screen, or an image being exported.
pub trait Surface {
    fn fill(&mut self, at: Point, size: Size, color: Color);
}

impl Surface for canvas::Frame {
    fn fill(&mut self, at: Point, size: Size, color: Color) {
        self.fill_rectangle(at, size, color);
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sprite {
    pixels: [[Option<Color>; SIZE]; SIZE],
}

impl Sprite {
    fn blank() -> Self {
        Sprite { pixels: [[None; SIZE]; SIZE] }
    }

    /// Draws `grid` over whatever is already there. `trim` fills the `*` pixels.
    fn paint(mut self, grid: &Grid, legend: Legend, trim: Color) -> Self {
        for (y, line) in grid.iter().enumerate() {
            for (x, ch) in line.chars().enumerate().take(SIZE) {
                let color = match ch {
                    TRANSPARENT => continue,
                    TRIM => Some(trim),
                    _ => legend.iter().find(|(c, _)| *c == ch).map(|(_, color)| *color),
                };
                if color.is_some() {
                    self.pixels[y][x] = color;
                }
            }
        }
        self
    }

    /// The sprite mirrored left to right.
    pub fn flipped(mut self) -> Self {
        for row in &mut self.pixels {
            row.reverse();
        }
        self
    }

    /// Blends every pixel toward `color` by `amount` (0.0 to 1.0).
    pub fn tint(mut self, color: Color, amount: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * amount;
        for pixel in self.pixels.iter_mut().flatten().flatten() {
            *pixel = Color::from_rgb(mix(pixel.r, color.r), mix(pixel.g, color.g), mix(pixel.b, color.b));
        }
        self
    }

    /// Paints the sprite onto `surface` with its top-left corner at `origin`, `px` screen pixels per sprite pixel.
    pub fn draw(&self, surface: &mut dyn Surface, origin: Point, px: f32) {
        for (y, row) in self.pixels.iter().enumerate() {
            for (x, pixel) in row.iter().enumerate() {
                if let Some(color) = pixel {
                    surface.fill(Point::new(origin.x + x as f32 * px, origin.y + y as f32 * px), Size::new(px, px), *color);
                }
            }
        }
    }

    /// A widget that draws this sprite, `scale` screen pixels per sprite pixel.
    pub fn view<'a, Message: 'a>(self, scale: f32) -> Element<'a, Message> {
        let side = Length::Fixed(SIZE as f32 * scale);
        Canvas::new(self).width(side).height(side).into()
    }
}

impl<Message> canvas::Program<Message> for Sprite {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        // Whole screen pixels per sprite pixel keep the edges crisp.
        let px = (bounds.width.min(bounds.height) / SIZE as f32).floor().max(1.0);
        self.draw(&mut frame, Point::ORIGIN, px);
        vec![frame.into_geometry()]
    }
}

// ============================================================================
// Hero
// ============================================================================

/// Which way the hero is drawn from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    /// Facing right.
    Side,
    /// Facing the viewer.
    Front,
    /// Facing away.
    Back,
}

/// The hero in profile, facing right: how they stand in battle.
pub fn hero(hero: &Hero) -> Sprite {
    hero_view(hero, View::Side)
}

/// The hero turned to face `dir`, for the map.
pub fn hero_facing(hero: &Hero, dir: Dir) -> Sprite {
    match dir {
        Dir::Right => hero_view(hero, View::Side),
        Dir::Left => hero_view(hero, View::Side).flipped(),
        Dir::Down => hero_view(hero, View::Front),
        Dir::Up => hero_view(hero, View::Back),
    }
}

fn hero_view(hero: &Hero, view: View) -> Sprite {
    let body = match view {
        View::Side => &HERO_BODY,
        View::Front => &HERO_FRONT,
        View::Back => &HERO_BACK,
    };
    let mut sprite = Sprite::blank();
    // Seen from behind, the weapon is held in front of the hero, so the body covers it.
    let weapon = hero.weapon.as_ref().map(|weapon| (weapon_layer(weapon), rarity_color(weapon.rarity)));
    if view == View::Back {
        if let Some((grid, trim)) = weapon {
            sprite = sprite.paint(grid, WEAPON_LEGEND, trim);
        }
    }
    sprite = sprite.paint(body, HERO_LEGEND, Color::BLACK);
    if let Some(armor) = &hero.armor {
        let (grid, legend) = armor_layer(armor);
        sprite = sprite.paint(grid, legend, rarity_color(armor.rarity));
    }
    if let Some(helmet) = &hero.helmet {
        let (grid, legend) = helmet_layer(helmet, view);
        sprite = sprite.paint(grid, legend, rarity_color(helmet.rarity));
    }
    if view != View::Back {
        if let Some((grid, trim)) = weapon {
            sprite = sprite.paint(grid, WEAPON_LEGEND, trim);
        }
    }
    sprite
}

fn armor_layer(armor: &Armor) -> (&'static Grid, Legend) {
    match armor.class.to_lowercase().as_str() {
        "light" => (&ARMOR_LIGHT, LEATHER),
        "heavy" => (&ARMOR_HEAVY, PLATE),
        _ => (&ARMOR_MEDIUM, CHAIN),
    }
}

fn helmet_layer(helmet: &Armor, view: View) -> (&'static Grid, Legend) {
    match (helmet.class.to_lowercase().as_str(), view) {
        ("light", _) => (&HELMET_LIGHT, LEATHER),
        ("heavy", View::Side) => (&HELMET_HEAVY, PLATE),
        ("heavy", View::Front) => (&HELMET_HEAVY_FRONT, PLATE),
        ("heavy", View::Back) => (&HELMET_HEAVY_BACK, PLATE),
        (_, View::Side) => (&HELMET_MEDIUM, CHAIN),
        (_, View::Front) => (&HELMET_MEDIUM_FRONT, CHAIN),
        (_, View::Back) => (&HELMET_MEDIUM_BACK, CHAIN),
    }
}

fn weapon_layer(weapon: &Weapon) -> &'static Grid {
    match weapon.kind.as_str() {
        "Dagger" => &DAGGER,
        "Greatsword" => &GREATSWORD,
        "Warhammer" => &WARHAMMER,
        "Greathammer" => &GREATHAMMER,
        "Shortbow" => &SHORTBOW,
        "Longbow" => &LONGBOW,
        _ => &SWORD,
    }
}

const HERO_LEGEND: Legend = &[
    ('h', rgb(0x6b4226)), // hair
    ('s', rgb(0xf1c27d)), // skin
    ('e', rgb(0x1f2937)), // eye
    ('c', rgb(0x3b6ea5)), // tunic
    ('b', rgb(0x5c3a1e)), // belt
    ('p', rgb(0x4b5563)), // trousers
    ('k', rgb(0x3f2a17)), // boots
];

#[rustfmt::skip]
const HERO_BODY: Grid = [
    "................",
    "................",
    ".....hhhh.......",
    "....hhhhhh......",
    "....hssses......",
    "....hsssss......",
    ".....ssss.......",
    "......ss........",
    "....cccccc......",
    "...sccccccs.....",
    "...sccccccs.....",
    "....bbbbbb......",
    "....pppppp......",
    "....pp..pp......",
    "....pp..pp......",
    "...kkk..kkk.....",
];

#[rustfmt::skip]
const HERO_FRONT: Grid = [
    "................",
    "................",
    ".....hhhh.......",
    "....hhhhhh......",
    "....hssssh......",
    "....hesseh......",
    ".....ssss.......",
    "......ss........",
    "....cccccc......",
    "...sccccccs.....",
    "...sccccccs.....",
    "....bbbbbb......",
    "....pppppp......",
    "....pp..pp......",
    "....pp..pp......",
    "...kkk..kkk.....",
];

#[rustfmt::skip]
const HERO_BACK: Grid = [
    "................",
    "................",
    ".....hhhh.......",
    "....hhhhhh......",
    "....hhhhhh......",
    "....hhhhhh......",
    ".....hhhh.......",
    "......ss........",
    "....cccccc......",
    "...sccccccs.....",
    "...sccccccs.....",
    "....bbbbbb......",
    "....pppppp......",
    "....pp..pp......",
    "....pp..pp......",
    "...kkk..kkk.....",
];

const LEATHER: Legend = &[('a', rgb(0x8b5a2b)), ('d', rgb(0x5c3a1e))];
const CHAIN: Legend = &[('a', rgb(0x9ca3af)), ('d', rgb(0x6b7280))];
const PLATE: Legend = &[('a', rgb(0xcbd5e1)), ('d', rgb(0x64748b))];

#[rustfmt::skip]
const ARMOR_LIGHT: Grid = [
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "....aaaaaa......",
    "....adaada......",
    "....aaaaaa......",
    "....******......",
    "................",
    "................",
    "................",
    "................",
];

#[rustfmt::skip]
const ARMOR_MEDIUM: Grid = [
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "...aaaaaaaa.....",
    "...adadadad.....",
    "...dadadada.....",
    "....******......",
    "....aaaaaa......",
    "................",
    "................",
    "................",
];

#[rustfmt::skip]
const ARMOR_HEAVY: Grid = [
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "...dd....dd.....",
    "..ddaaaaaadd....",
    "...daa*aaad.....",
    "...daaaaaad.....",
    "....******......",
    "....aaaaaa......",
    "....aa..aa......",
    "................",
    "................",
];

#[rustfmt::skip]
const HELMET_LIGHT: Grid = [
    "................",
    "................",
    ".....aaaa.......",
    "....******......",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
];

#[rustfmt::skip]
const HELMET_MEDIUM: Grid = [
    "................",
    ".....aaaa.......",
    "....aaaaaa......",
    "....******......",
    "....a...........",
    "....a...........",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
];

#[rustfmt::skip]
const HELMET_HEAVY: Grid = [
    "................",
    ".....aaaa.......",
    "....aaaaaa......",
    "....aaaaaa......",
    "....aaaadd......",
    "....a****a......",
    ".....aaaa.......",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
];

#[rustfmt::skip]
const HELMET_MEDIUM_FRONT: Grid = [
    "................",
    ".....aaaa.......",
    "....aaaaaa......",
    "....******......",
    "....a....a......",
    "....a....a......",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
];

#[rustfmt::skip]
const HELMET_MEDIUM_BACK: Grid = [
    "................",
    ".....aaaa.......",
    "....aaaaaa......",
    "....******......",
    "....aaaaaa......",
    "....aaaaaa......",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
];

#[rustfmt::skip]
const HELMET_HEAVY_FRONT: Grid = [
    "................",
    ".....aaaa.......",
    "....aaaaaa......",
    "....aaaaaa......",
    "....adddda......",
    "....a****a......",
    ".....aaaa.......",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
];

#[rustfmt::skip]
const HELMET_HEAVY_BACK: Grid = [
    "................",
    ".....aaaa.......",
    "....aaaaaa......",
    "....aaaaaa......",
    "....aaaaaa......",
    "....a****a......",
    ".....aaaa.......",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
];

const WEAPON_LEGEND: Legend = &[
    ('m', rgb(0xd1d5db)), // metal
    ('g', rgb(0xd4a017)), // gold guard
    ('w', rgb(0x8b5a2b)), // wood / grip
    ('s', rgb(0xe5e7eb)), // bowstring
];

#[rustfmt::skip]
const SWORD: Grid = [
    "................",
    "................",
    "................",
    "...........m....",
    "...........m....",
    "...........m....",
    "...........m....",
    "...........m....",
    "..........ggg...",
    "...........w....",
    "...........*....",
    "................",
    "................",
    "................",
    "................",
    "................",
];

#[rustfmt::skip]
const DAGGER: Grid = [
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "...........m....",
    "...........m....",
    "..........ggg...",
    "...........w....",
    "...........*....",
    "................",
    "................",
    "................",
    "................",
    "................",
];

#[rustfmt::skip]
const GREATSWORD: Grid = [
    "...........mm...",
    "...........mm...",
    "...........mm...",
    "...........mm...",
    "...........mm...",
    "...........mm...",
    "...........mm...",
    "..........gggg..",
    "...........w....",
    "...........w....",
    "...........*....",
    "................",
    "................",
    "................",
    "................",
    "................",
];

#[rustfmt::skip]
const WARHAMMER: Grid = [
    "................",
    "................",
    "................",
    "..........mmmm..",
    "..........m*mm..",
    "...........w....",
    "...........w....",
    "...........w....",
    "...........w....",
    "...........w....",
    "...........w....",
    "................",
    "................",
    "................",
    "................",
    "................",
];

#[rustfmt::skip]
const GREATHAMMER: Grid = [
    "................",
    ".........mmmmm..",
    ".........mm*mm..",
    ".........mmmmm..",
    "...........w....",
    "...........w....",
    "...........w....",
    "...........w....",
    "...........w....",
    "...........w....",
    "...........w....",
    "...........w....",
    "................",
    "................",
    "................",
    "................",
];

#[rustfmt::skip]
const SHORTBOW: Grid = [
    "................",
    "................",
    "................",
    "................",
    "................",
    "...........ww...",
    "...........s.w..",
    "...........s..w.",
    "...........s..*.",
    "...........s..w.",
    "...........s.w..",
    "...........ww...",
    "................",
    "................",
    "................",
    "................",
];

#[rustfmt::skip]
const LONGBOW: Grid = [
    "................",
    "................",
    "...........ww...",
    "...........s.w..",
    "...........s..w.",
    "...........s..w.",
    "...........s..w.",
    "...........s..w.",
    "...........s..*.",
    "...........s..w.",
    "...........s..w.",
    "...........s..w.",
    "...........s.w..",
    "...........ww...",
    "................",
    "................",
];

// ============================================================================
// Monsters
// ============================================================================

/// The sprite for a monster, by its name. `None` for a monster without art yet.
pub fn monster(name: &str) -> Option<Sprite> {
    let (grid, legend) = match name {
        "Goblin" => (&GOBLIN, GOBLIN_LEGEND),
        "Skeleton" => (&SKELETON, SKELETON_LEGEND),
        "Dire Wolf" => (&DIRE_WOLF, WOLF_LEGEND),
        "Orc Brute" => (&ORC_BRUTE, ORC_LEGEND),
        "Cave Troll" => (&CAVE_TROLL, TROLL_LEGEND),
        _ => return None,
    };
    Some(Sprite::blank().paint(grid, legend, Color::BLACK))
}

const GOBLIN_LEGEND: Legend = &[
    ('g', rgb(0x65a30d)), // skin
    ('y', rgb(0xfacc15)), // eye
    ('k', rgb(0x111827)), // pupil
    ('w', rgb(0xf5f5f4)), // teeth
    ('b', rgb(0x78716c)), // rags
    ('m', rgb(0xd1d5db)), // blade
    ('d', rgb(0x5c3a1e)), // hilt
];

#[rustfmt::skip]
const GOBLIN: Grid = [
    "................",
    "................",
    "................",
    "................",
    "g....gggggg....g",
    "gg..gggggggg..gg",
    ".gggykgggykggg..",
    "...gggggggggg...",
    "....gwwwwwwg....",
    ".....gggggg.....",
    "....bbbbbbbb....",
    "..m.gbbbbbbg....",
    "..m.gbbbbbbg....",
    "..dggbbbbbb.....",
    ".....gg..gg.....",
    "....ggg..ggg....",
];

const SKELETON_LEGEND: Legend = &[
    ('w', rgb(0xe7e5e4)), // bone
    ('k', rgb(0x1c1917)), // sockets
    ('r', rgb(0xc2814d)), // rusty blade
    ('h', rgb(0x57534e)), // hilt
];

#[rustfmt::skip]
const SKELETON: Grid = [
    "................",
    ".....wwwwww.....",
    "....wwwwwwww....",
    "....wkkwwkkw....",
    "....wkkwwkkw....",
    ".....wwkkww.....",
    ".....wkwkwk.....",
    "......wwww......",
    "..r.wwwwwwww....",
    "..r.w.wwww.w....",
    "..r.wwwwwwww....",
    "..r.w.wwww.w....",
    ".hhhw.wwww.w....",
    "......w..w......",
    "......w..w......",
    ".....ww..ww.....",
];

const WOLF_LEGEND: Legend = &[
    ('g', rgb(0x6b7280)), // fur
    ('d', rgb(0x374151)), // dark fur / paws
    ('y', rgb(0xfbbf24)), // eye
    ('k', rgb(0x111827)), // nose
    ('w', rgb(0xf9fafb)), // fangs
];

#[rustfmt::skip]
const DIRE_WOLF: Grid = [
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "..g.g...........",
    "..gggg..........",
    ".gyggg..........",
    "gggggggggggggg.d",
    "kgggggggggggggd.",
    ".wwgggggggggggg.",
    "...ggggggggggg..",
    "...gg.g...g.gg..",
    "...gg.g...g.gg..",
    "..ddd.d...d.ddd.",
];

const ORC_LEGEND: Legend = &[
    ('o', rgb(0x4d7c0f)), // skin
    ('r', rgb(0xdc2626)), // eye
    ('w', rgb(0xfef3c7)), // tusks
    ('l', rgb(0x7c4a24)), // leather
    ('k', rgb(0x292524)), // belt / boots
    ('b', rgb(0x92400e)), // club
];

#[rustfmt::skip]
const ORC_BRUTE: Grid = [
    "................",
    ".bb.............",
    "bbbb..oooooo....",
    "bbbb.oooooooo...",
    ".bb..orooroooo..",
    "..b..oooooooo...",
    "..b..owoooowoo..",
    "..b...oooooo....",
    "..oolllllllloo..",
    "...olllllllloo..",
    "....llllllll.oo.",
    "....kkkkkkkk....",
    "....llllllll....",
    "....ooo..ooo....",
    "....ooo..ooo....",
    "...kkkk..kkkk...",
];

const TROLL_LEGEND: Legend = &[
    ('t', rgb(0x64748b)), // stony skin
    ('d', rgb(0x334155)), // dark skin
    ('m', rgb(0x4d7c0f)), // moss
    ('y', rgb(0xfde047)), // eye
    ('w', rgb(0xf5f5f4)), // teeth
    ('l', rgb(0x57534e)), // loincloth
];

#[rustfmt::skip]
const CAVE_TROLL: Grid = [
    "....tttttt......",
    "...tttttttt.....",
    "..tttyttytt.....",
    "..tttttttttt....",
    "..ttwttttwtt....",
    "...tttttttt.....",
    ".mtttttttttttm..",
    "mttttmttttttttm.",
    "ttt.tttttttt.ttt",
    "ttt.tttmtttt.ttt",
    "ttt.tttttttt.ttt",
    "tt..llllllll..tt",
    "dd..llllllll..dd",
    "....ttt..ttt....",
    "....ttt..ttt....",
    "...dddd..dddd...",
];

// ============================================================================
// Villagers
// ============================================================================

pub fn villager(villager: Villager) -> Sprite {
    let (grid, legend) = match villager {
        Villager::Badger => (&BADGER, BADGER_LEGEND),
        Villager::Hare => (&HARE, HARE_LEGEND),
        Villager::Owl => (&OWL, OWL_LEGEND),
    };
    Sprite::blank().paint(grid, legend, Color::BLACK)
}

const BADGER_LEGEND: Legend = &[
    ('k', rgb(0x1f1f1f)), // black face stripes
    ('w', rgb(0xf5f5f4)), // white stripe
    ('g', rgb(0x6b6b6b)), // gray fur
    ('e', rgb(0xfacc15)), // eye glint
    ('n', rgb(0x111111)), // nose
    ('a', rgb(0xd6c7a1)), // apron
    ('p', rgb(0x3f3f3f)), // paws
];

#[rustfmt::skip]
const BADGER: Grid = [
    "................",
    ".....kwwwwk.....",
    "....kkwwwwkk....",
    "...gkkkwwkkkg...",
    "...gkekwwkekg...",
    "...gkkkwwkkkg...",
    "....gkwwwwkg....",
    ".....gwnnwg.....",
    "......wwww......",
    "....gggaaggg....",
    "...ggaaaaaagg...",
    "..gg.aaaaaa.gg..",
    "..pg.aaaaaa.gp..",
    ".....aaaaaa.....",
    ".....gg..gg.....",
    ".....pp..pp.....",
];

const HARE_LEGEND: Legend = &[
    ('b', rgb(0xa47148)), // fur
    ('l', rgb(0xe7d3b0)), // pale belly
    ('p', rgb(0xf4a6b6)), // inner ear
    ('n', rgb(0xe11d48)), // nose
    ('k', rgb(0x111111)), // eye
    ('s', rgb(0x2f7d3b)), // travelling scarf
];

#[rustfmt::skip]
const HARE: Grid = [
    "....bb....bb....",
    "....bp....pb....",
    "....bp....pb....",
    "....bp....pb....",
    "....bb....bb....",
    ".....bbbbbb.....",
    "....bbbbbbbb....",
    "....bkbbbbkb....",
    "....bbbllbbb....",
    ".....bbnnbb.....",
    "....ssssssss....",
    "...bbllllllbs...",
    "...b.llllll.s...",
    "....bllllllb....",
    "....bbb..bbb....",
    "...bbb....bbb...",
];

const OWL_LEGEND: Legend = &[
    ('b', rgb(0x8b5a2b)), // feathers
    ('l', rgb(0xd9b98a)), // pale breast
    ('w', rgb(0xe7e5e4)), // face disc
    ('y', rgb(0xfacc15)), // eye
    ('k', rgb(0x111111)), // pupil
    ('o', rgb(0xf59e0b)), // beak and talons
];

#[rustfmt::skip]
const OWL: Grid = [
    "................",
    "...bb......bb...",
    "...bbbbbbbbbb...",
    "..bbwwwbbwwwbb..",
    "..bwykywwykywb..",
    "..bwwwwbbwwwwb..",
    "..bbbbbobbbbbb..",
    "..bbllbbbbllbb..",
    "..bllllllllllb..",
    "..blbllllllblb..",
    "..bllllllllllb..",
    "..bblllllllbb...",
    "...bbllllllbb...",
    "....bbbbbbbb....",
    ".....o.oo.o.....",
    "................",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn all_layers() -> Vec<(&'static str, &'static Grid, Legend)> {
        vec![
            ("hero body", &HERO_BODY, HERO_LEGEND),
            ("hero front", &HERO_FRONT, HERO_LEGEND),
            ("hero back", &HERO_BACK, HERO_LEGEND),
            ("medium helmet front", &HELMET_MEDIUM_FRONT, CHAIN),
            ("medium helmet back", &HELMET_MEDIUM_BACK, CHAIN),
            ("heavy helmet front", &HELMET_HEAVY_FRONT, PLATE),
            ("heavy helmet back", &HELMET_HEAVY_BACK, PLATE),
            ("light armor", &ARMOR_LIGHT, LEATHER),
            ("medium armor", &ARMOR_MEDIUM, CHAIN),
            ("heavy armor", &ARMOR_HEAVY, PLATE),
            ("light helmet", &HELMET_LIGHT, LEATHER),
            ("medium helmet", &HELMET_MEDIUM, CHAIN),
            ("heavy helmet", &HELMET_HEAVY, PLATE),
            ("sword", &SWORD, WEAPON_LEGEND),
            ("dagger", &DAGGER, WEAPON_LEGEND),
            ("greatsword", &GREATSWORD, WEAPON_LEGEND),
            ("warhammer", &WARHAMMER, WEAPON_LEGEND),
            ("greathammer", &GREATHAMMER, WEAPON_LEGEND),
            ("shortbow", &SHORTBOW, WEAPON_LEGEND),
            ("longbow", &LONGBOW, WEAPON_LEGEND),
            ("goblin", &GOBLIN, GOBLIN_LEGEND),
            ("skeleton", &SKELETON, SKELETON_LEGEND),
            ("dire wolf", &DIRE_WOLF, WOLF_LEGEND),
            ("orc brute", &ORC_BRUTE, ORC_LEGEND),
            ("cave troll", &CAVE_TROLL, TROLL_LEGEND),
            ("badger", &BADGER, BADGER_LEGEND),
            ("hare", &HARE, HARE_LEGEND),
            ("owl", &OWL, OWL_LEGEND),
        ]
    }

    #[test]
    fn grids_are_square_and_use_known_colors() {
        for (name, grid, legend) in all_layers() {
            for (y, line) in grid.iter().enumerate() {
                assert_eq!(line.chars().count(), SIZE, "{name}: row {y} is {} wide", line.chars().count());
                for ch in line.chars() {
                    let known = ch == TRANSPARENT || ch == TRIM || legend.iter().any(|(c, _)| *c == ch);
                    assert!(known, "{name}: row {y} uses {ch:?}, which isn't in its legend");
                }
            }
        }
    }

    #[test]
    fn the_hero_looks_different_facing_each_way() {
        let hero = Hero::new(&mut rand::rng());
        let sprites = Dir::ALL.map(|dir| hero_facing(&hero, dir));
        for (i, a) in sprites.iter().enumerate() {
            for b in &sprites[i + 1..] {
                assert_ne!(a, b);
            }
        }
        assert_eq!(hero_facing(&hero, Dir::Left), hero_facing(&hero, Dir::Right).flipped());
        assert_eq!(hero_facing(&hero, Dir::Right), self::hero(&hero));
    }

    #[test]
    fn every_monster_has_a_sprite() {
        for name in crate::monster::names() {
            assert!(monster(name).is_some(), "no sprite for {name}");
        }
    }
}
