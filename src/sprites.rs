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

use crate::gear::{Armor, Rarity, Weapon};
use crate::hero::{Blessing, Gender, Hero};
use crate::ui::rarity_color;
use crate::world::{Dir, Villager};

pub const SIZE: usize = 16;
/// Sprite widget size in sprite pixels, including 1px room on each side for the outline.
pub const VIEW_SIZE: usize = SIZE + 2;
pub(crate) const TRANSPARENT: char = '.';
const TRIM: char = '*';
const OUTLINE: Color = rgb(0x18141e);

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

    /// Every pixel the same dark shade: the outline of something not yet seen up close.
    pub fn silhouette(mut self) -> Self {
        for pixel in self.pixels.iter_mut().flatten().flatten() {
            *pixel = rgb(0x2a2533);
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

    /// Alternating 2-frame walking stride: lifts either the left or right foot pixels by 1px so
    /// walking heroes and roaming monsters visibly step as they glide between tiles.
    pub fn walk_pose(&self, left_foot: bool) -> Self {
        let mut out = *self;
        let xs = if left_foot { 0..SIZE / 2 } else { SIZE / 2..SIZE };
        for x in xs {
            for y in 12..SIZE - 1 {
                out.pixels[y][x] = self.pixels[y + 1][x];
            }
            out.pixels[SIZE - 1][x] = None;
        }
        out
    }

    /// Dynamic forward-leaning attack pose for battle lunges (`facing_right = true` for the hero).
    pub fn attack_pose(&self, facing_right: bool) -> Self {
        let mut out = *self;
        for (row, source) in out.pixels.iter_mut().zip(&self.pixels).take(12) {
            for (x, pixel) in row.iter_mut().enumerate() {
                let src = if facing_right { x.checked_sub(1) } else { (x + 1 < SIZE).then_some(x + 1) };
                *pixel = src.and_then(|sx| source[sx]);
            }
        }
        out
    }

    /// Planted low combat crouch used when the hero is Braced on the battle stage.
    pub fn guard_pose(&self) -> Self {
        let mut out = Sprite::blank();
        for y in 1..SIZE {
            out.pixels[y] = self.pixels[y - 1];
        }
        // Keep the boots firmly planted on the bottom row.
        for x in 0..SIZE {
            if self.pixels[SIZE - 1][x].is_some() {
                out.pixels[SIZE - 1][x] = self.pixels[SIZE - 1][x];
            }
        }
        out
    }

    fn has_pixel(&self, x: i32, y: i32) -> bool {
        (0..SIZE as i32).contains(&x)
            && (0..SIZE as i32).contains(&y)
            && self.pixels[y as usize][x as usize].is_some()
    }

    fn is_outline(&self, x: i32, y: i32) -> bool {
        !self.has_pixel(x, y)
            && [(-1, 0), (1, 0), (0, -1), (0, 1)]
                .into_iter()
                .any(|(dx, dy)| self.has_pixel(x + dx, y + dy))
    }

    /// Computes a selective colored outline ("sel-out") for an outline pixel at `(x, y)` by
    /// darkening the average color of its adjacent sprite pixels toward cool midnight.
    fn outline_color_at(&self, x: i32, y: i32) -> Color {
        let mut r = 0.0f32;
        let mut g = 0.0f32;
        let mut b = 0.0f32;
        let mut count = 0.0f32;
        for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let (nx, ny) = (x + dx, y + dy);
            if (0..SIZE as i32).contains(&nx) && (0..SIZE as i32).contains(&ny) {
                if let Some(c) = self.pixels[ny as usize][nx as usize] {
                    r += c.r;
                    g += c.g;
                    b += c.b;
                    count += 1.0;
                }
            }
        }
        if count == 0.0 {
            return OUTLINE;
        }
        r /= count;
        g /= count;
        b /= count;
        // Deepen to ~26% brightness and nudge slightly toward cool shadow so every sprite pops cleanly.
        Color::from_rgb(
            (r * 0.24 + OUTLINE.r * 0.45).min(1.0),
            (g * 0.22 + OUTLINE.g * 0.45).min(1.0),
            (b * 0.28 + OUTLINE.b * 0.45).min(1.0),
        )
    }

    /// Subtle directional volume shading: top edges catch warm sky light; undersides cool-shade.
    fn shade_pixel(&self, x: usize, y: usize, color: Color) -> Color {
        let above_empty = y == 0 || self.pixels[y - 1][x].is_none();
        let below_empty = y + 1 >= SIZE || self.pixels[y + 1][x].is_none();
        if above_empty && !below_empty {
            // Subtle warm top rim light.
            Color::from_rgb(
                (color.r + (1.0 - color.r) * 0.11).min(1.0),
                (color.g + (0.97 - color.g) * 0.09).min(1.0),
                (color.b + (0.88 - color.b) * 0.05).min(1.0),
            )
        } else if below_empty && !above_empty {
            // Subtle cool underside shadow.
            Color::from_rgb(
                (color.r * 0.86).max(0.0),
                (color.g * 0.85).max(0.0),
                (color.b * 0.90).max(0.0),
            )
        } else {
            color
        }
    }

    /// Paints the sprite onto `surface` with its top-left corner at `origin`, `px` screen pixels
    /// per sprite pixel, using selective colored outlines and subtle directional volume shading.
    pub fn draw(&self, surface: &mut dyn Surface, origin: Point, px: f32) {
        self.draw_inner(surface, origin, px, None);
    }

    /// Paints the sprite surrounded by a 1-sprite-pixel outline in `outline` (used for Rare Elites).
    pub fn draw_outlined(&self, surface: &mut dyn Surface, origin: Point, px: f32, outline: Color) {
        self.draw_inner(surface, origin, px, Some(outline));
    }

    fn draw_inner(&self, surface: &mut dyn Surface, origin: Point, px: f32, fixed_outline: Option<Color>) {
        let size = Size::new(px, px);
        for y in -1..=SIZE as i32 {
            for x in -1..=SIZE as i32 {
                if self.is_outline(x, y) {
                    let color = fixed_outline.unwrap_or_else(|| self.outline_color_at(x, y));
                    surface.fill(Point::new(origin.x + x as f32 * px, origin.y + y as f32 * px), size, color);
                }
            }
        }
        for (y, row) in self.pixels.iter().enumerate() {
            for (x, pixel) in row.iter().enumerate() {
                if let Some(color) = pixel {
                    let shaded = self.shade_pixel(x, y, *color);
                    surface.fill(Point::new(origin.x + x as f32 * px, origin.y + y as f32 * px), size, shaded);
                }
            }
        }
    }

    /// A treasure chest sitting out in the wilds, closed and gleaming or already looted.
    pub fn chest(opened: bool) -> Sprite {
        const CLOSED: Grid = [
            "................",
            "................",
            "................",
            "................",
            "...gggggggggg...",
            "..gwwwwwwwwwwg..",
            "..g*wwwwwwww*g..",
            "..ggggg**ggggg..",
            "..gdddd**ddddg..",
            "..gddddggddddg..",
            "..gwwwwwwwwwwg..",
            "..gddddddddddg..",
            "..gwwwwwwwwwwg..",
            "...gggggggggg...",
            "................",
            "................",
        ];
        const OPENED: Grid = [
            "................",
            "................",
            "...gggggggggg...",
            "..gddddddddddg..",
            "..gkkkkkkkkkkg..",
            "..gggggggggggg..",
            "..gkkkkkkkkkkg..",
            "..gkkkkkkkkkkg..",
            "..gddddddddddg..",
            "..gwwwwwwwwwwg..",
            "..gddddddddddg..",
            "..gwwwwwwwwwwg..",
            "..gddddddddddg..",
            "...gggggggggg...",
            "................",
            "................",
        ];
        const LEGEND: Legend = &[
            ('w', rgb(0x9a5b2c)),
            ('d', rgb(0x6b3a19)),
            ('g', rgb(0xd99b26)),
            ('k', rgb(0x231710)),
        ];
        let trim = if opened { rgb(0x8a6d3b) } else { rgb(0xfef08a) };
        let grid = if opened { &OPENED } else { &CLOSED };
        Sprite::blank().paint(grid, LEGEND, trim)
    }

    /// A weathered stone shrine topped with a crystal orb tinted by its blessing.
    pub fn shrine(blessing: Blessing, used: bool) -> Sprite {
        const GRID: Grid = [
            "................",
            ".......h........",
            "......h*h.......",
            ".....h***h......",
            "......***.......",
            ".......*........",
            ".....lllll......",
            "....lsssssl.....",
            ".....sddds......",
            ".....s*s*s......",
            ".....sssss......",
            "....lsssssl.....",
            "...lsssssssl....",
            "...ddddddddd....",
            "................",
            "................",
        ];
        const LEGEND: Legend = &[
            ('l', rgb(0xcbd5e1)),
            ('s', rgb(0x94a3b8)),
            ('d', rgb(0x475569)),
            ('h', rgb(0xf8fafc)),
        ];
        let trim = if used {
            rgb(0x64748b)
        } else {
            match blessing {
                Blessing::Mending => rgb(0x34d399),
                Blessing::Keenness => rgb(0xf97316),
                Blessing::Ward => rgb(0x60a5fa),
                Blessing::Wind => rgb(0x38bdf8),
            }
        };
        Sprite::blank().paint(&GRID, LEGEND, trim)
    }

    /// A widget that draws this sprite (with its 1px outline), `scale` screen pixels per sprite pixel.
    pub fn view<'a, Message: 'a>(self, scale: f32) -> Element<'a, Message> {
        let side = Length::Fixed(VIEW_SIZE as f32 * scale);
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
        let px = (bounds.width.min(bounds.height) / VIEW_SIZE as f32).floor().max(1.0);
        self.draw(&mut frame, Point::new(px, px), px);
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

/// Preview of a bare hero of `gender` facing `dir`, for character creation.
pub fn hero_preview(gender: Gender, dir: Dir) -> Sprite {
    let view = match dir {
        Dir::Right | Dir::Left => View::Side,
        Dir::Down => View::Front,
        Dir::Up => View::Back,
    };
    let (body, legend) = hero_body_layer(gender, view);
    let sprite = Sprite::blank().paint(body, legend, Color::BLACK);
    if dir == Dir::Left { sprite.flipped() } else { sprite }
}

fn hero_body_layer(gender: Gender, view: View) -> (&'static Grid, Legend) {
    match (gender, view) {
        (Gender::Male, View::Side) => (&HERO_BODY, HERO_LEGEND),
        (Gender::Male, View::Front) => (&HERO_FRONT, HERO_LEGEND),
        (Gender::Male, View::Back) => (&HERO_BACK, HERO_LEGEND),
        (Gender::Female, View::Side) => (&HERO_FEMALE_BODY, HERO_FEMALE_LEGEND),
        (Gender::Female, View::Front) => (&HERO_FEMALE_FRONT, HERO_FEMALE_LEGEND),
        (Gender::Female, View::Back) => (&HERO_FEMALE_BACK, HERO_FEMALE_LEGEND),
    }
}

fn hero_view(hero: &Hero, view: View) -> Sprite {
    let (body, legend) = hero_body_layer(hero.gender, view);
    let mut sprite = Sprite::blank();
    let cloak = hero.armor.as_ref().filter(|a| a.rarity >= Rarity::Rare).map(|a| rarity_color(a.rarity));
    // Rare+ armor grants a flowing adventurer's cloak (drawn behind the hero on Side/Front views).
    if let Some(trim) = cloak {
        if view != View::Back {
            let grid = if view == View::Side { &CLOAK_SIDE } else { &CLOAK_FRONT };
            sprite = sprite.paint(grid, CLOAK_LEGEND, trim);
        }
    }
    // Seen from behind, the weapon is held in front of the hero, so the body covers it.
    let weapon = hero.weapon.as_ref().map(|weapon| (weapon_layer(weapon), rarity_color(weapon.rarity)));
    if view == View::Back {
        if let Some((grid, trim)) = weapon {
            sprite = sprite.paint(grid, WEAPON_LEGEND, trim);
        }
    }
    sprite = sprite.paint(body, legend, Color::BLACK);
    if let Some(armor) = &hero.armor {
        let (grid, legend) = armor_layer(armor, hero.gender);
        sprite = sprite.paint(grid, legend, rarity_color(armor.rarity));
    }
    if let Some(trim) = cloak {
        if view == View::Back {
            sprite = sprite.paint(&CLOAK_BACK, CLOAK_LEGEND, trim);
        }
    }
    if hero.gender == Gender::Female && view == View::Back {
        sprite = sprite.paint(&HERO_FEMALE_BACK_HAIR, HERO_FEMALE_LEGEND, Color::BLACK);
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

fn armor_layer(armor: &Armor, gender: Gender) -> (&'static Grid, Legend) {
    match (armor.class.to_lowercase().as_str(), gender) {
        ("light", Gender::Male) => (&ARMOR_LIGHT, LEATHER),
        ("light", Gender::Female) => (&ARMOR_LIGHT_FEMALE, LEATHER),
        ("heavy", Gender::Male) => (&ARMOR_HEAVY, PLATE),
        ("heavy", Gender::Female) => (&ARMOR_HEAVY_FEMALE, PLATE),
        (_, Gender::Male) => (&ARMOR_MEDIUM, CHAIN),
        (_, Gender::Female) => (&ARMOR_MEDIUM_FEMALE, CHAIN),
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
    ('h', rgb(0x52321b)), // dark brown hair
    ('H', rgb(0x7c4f2b)), // warm hair highlight
    ('s', rgb(0xf1c27d)), // skin
    ('S', rgb(0xd49b5c)), // skin shade
    ('e', rgb(0x1f2937)), // eye
    ('l', rgb(0x4a82bd)), // tunic highlight
    ('c', rgb(0x2f649e)), // blue tunic
    ('C', rgb(0x1e436b)), // tunic shading
    ('b', rgb(0x5c3a1e)), // belt
    ('g', rgb(0xfacc15)), // belt buckle
    ('p', rgb(0x3f4956)), // trousers
    ('P', rgb(0x2b3340)), // trouser shade
    ('k', rgb(0x472d18)), // leather boots
    ('K', rgb(0x2e1b0d)), // boot sole
];

#[rustfmt::skip]
const HERO_BODY: Grid = [
    "................",
    ".....hHHh.......",
    "....hHHhhh......",
    "....hssssh......",
    "....hssses......",
    "....hsssss......",
    "....ssSSss......",
    ".....sSSs.......",
    "...clllllcc.....",
    "..scCccccCcs....",
    "...sCccccCs.....",
    "....bbggbb......",
    "....ppPPpp......",
    "....pP..pP......",
    "....pP..pP......",
    "...kkK..kkK.....",
];

#[rustfmt::skip]
const HERO_FRONT: Grid = [
    "................",
    ".....hHHh.......",
    "....hHHHHh......",
    "....hssssh......",
    "....hssssh......",
    "....hesseh......",
    "....sSSSSs......",
    ".....sSSs.......",
    "...clllllcc.....",
    "..scCccccCcs....",
    "..s.CccccC.s....",
    "....bbggbb......",
    "....ppPPpp......",
    "....pP..pP......",
    "....pP..pP......",
    "...kkK..kkK.....",
];

#[rustfmt::skip]
const HERO_BACK: Grid = [
    "................",
    ".....hHHh.......",
    "....hHHHHh......",
    "....hhhhhh......",
    "....hhhhhh......",
    "....hhhhhh......",
    ".....hhhh.......",
    ".....sSSs.......",
    "...clllllcc.....",
    "..scCccccCcs....",
    "..s.CccccC.s....",
    "....bbbbbb......",
    "....ppPPpp......",
    "....pP..pP......",
    "....pP..pP......",
    "...kkK..kkK.....",
];

const HERO_FEMALE_LEGEND: Legend = &[
    ('h', rgb(0xd9a826)), // golden blonde hair
    ('H', rgb(0xfde047)), // hair highlight
    ('s', rgb(0xf5caa0)), // skin
    ('S', rgb(0xd9a273)), // skin shade
    ('r', rgb(0xe58a8a)), // rosy cheek
    ('e', rgb(0x1f2937)), // eye
    ('c', rgb(0xa83256)), // rose-crimson tunic
    ('C', rgb(0xd45d7e)), // tunic highlight / pleats
    ('d', rgb(0x7c203d)), // tunic shadow
    ('b', rgb(0x6b3e1f)), // slender belt
    ('g', rgb(0xfacc15)), // belt clasp
    ('p', rgb(0x374151)), // leggings
    ('k', rgb(0x4a2c18)), // boots
];

#[rustfmt::skip]
const HERO_FEMALE_BODY: Grid = [
    "................",
    "................",
    "....hHHHh.......",
    "...hHHhhhh......",
    "..hhhssses......",
    "..hhhssrs.......",
    ".hhhh.sS........",
    ".hhh..sS........",
    ".hh..cCcc.......",
    ".h...cCccds.....",
    ".....bggb.......",
    "....cCcccd......",
    "...cCcccccd.....",
    "...dCccccCd.....",
    ".....p..p.......",
    "....kk..kk......",
];

#[rustfmt::skip]
const HERO_FEMALE_FRONT: Grid = [
    "................",
    "................",
    "....hHHHHh......",
    "...hhHHHHhh.....",
    "..hhhsssshhh....",
    "..hhhessehhh....",
    "..hhhrssrhhh....",
    "..hhh.sS.hhh....",
    "..hh.cSSc.hh....",
    "..h.sCccCs.h....",
    "....sbggbs......",
    "....cCcccd......",
    "...cCcccccd.....",
    "...dCccccCd.....",
    ".....p..p.......",
    "....kk..kk......",
];

#[rustfmt::skip]
const HERO_FEMALE_BACK: Grid = [
    "................",
    "................",
    "....hHHHHh......",
    "...hhHHHHhh.....",
    "..hhhhhhhhhh....",
    "..hhhhhhhhhh....",
    "..hhhhhhhhhh....",
    "..hhhhhhhhhh....",
    "..hhhhhhhhhh....",
    "..h.hhhhhh.h....",
    "....shhhhs......",
    "....cCcccd......",
    "...cCcccccd.....",
    "...dCccccCd.....",
    ".....p..p.......",
    "....kk..kk......",
];

#[rustfmt::skip]
const HERO_FEMALE_BACK_HAIR: Grid = [
    "................",
    "................",
    "....hHHHHh......",
    "...hhHHHHhh.....",
    "..hhhhhhhhhh....",
    "..hhhhhhhhhh....",
    "..hhhhhhhhhh....",
    "..hhhhhhhhhh....",
    "..hhhhhhhhhh....",
    "..h.hhhhhh.h....",
    ".....hhhh.......",
    "................",
    "................",
    "................",
    "................",
    "................",
];

/// Flowing adventurer's cloak granted by Rare, Legendary, and Mythic armor.
const CLOAK_LEGEND: Legend = &[
    ('k', rgb(0x27202e)), // dark cloak fold
    ('g', rgb(0xfacc15)), // cloak clasp
];

#[rustfmt::skip]
const CLOAK_SIDE: Grid = [
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "..g*............",
    ".k**............",
    ".k***...........",
    "k***............",
    "k***............",
    "k**.............",
    ".k..............",
    "................",
];

#[rustfmt::skip]
const CLOAK_FRONT: Grid = [
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "..g........g....",
    ".k*........*k...",
    ".k*........*k...",
    ".k*........*k...",
    ".k*........*k...",
    "..k........k....",
    "................",
    "................",
];

#[rustfmt::skip]
const CLOAK_BACK: Grid = [
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "...g******g.....",
    "..k********k....",
    "..k**k**k**k....",
    "..k********k....",
    "..k**k**k**k....",
    "...k******k.....",
    "................",
    "................",
];

const LEATHER: Legend = &[('h', rgb(0xb87d44)), ('a', rgb(0x8b5a2b)), ('d', rgb(0x5c3a1e))];
const CHAIN: Legend = &[('h', rgb(0xd1d5db)), ('a', rgb(0x9ca3af)), ('d', rgb(0x5b6472))];
const PLATE: Legend = &[('h', rgb(0xf8fafc)), ('a', rgb(0xcbd5e1)), ('d', rgb(0x5e6e84))];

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
    "...hhaaaahh.....",
    "...aadaadaa.....",
    "....aaddaa......",
    "....******......",
    "................",
    "................",
    "................",
    "................",
];

#[rustfmt::skip]
const ARMOR_LIGHT_FEMALE: Grid = [
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    ".....hhaa.......",
    ".....adda.......",
    ".....****.......",
    "....haaaad......",
    "................",
    "................",
    "................",
    "................",
];

#[rustfmt::skip]
const ARMOR_MEDIUM_FEMALE: Grid = [
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "....hhaaah......",
    ".....adad.......",
    ".....****.......",
    "....haaaad......",
    "...adadadad.....",
    "................",
    "................",
    "................",
];

#[rustfmt::skip]
const ARMOR_HEAVY_FEMALE: Grid = [
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "....h....h......",
    "...dhaaaahd.....",
    "....ha**ad......",
    ".....****.......",
    "....haaaad......",
    "...daaaaaad.....",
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
    "...hhaaaahh.....",
    "...adadadad.....",
    "...dadadada.....",
    "....******......",
    "....haaaad......",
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
    "...hh....hh.....",
    "..dhaaaaahd.....",
    "...haa*aaad.....",
    "...daaaaaad.....",
    "....******......",
    "....haaaad......",
    "....aa..aa......",
    "................",
    "................",
];

#[rustfmt::skip]
const HELMET_LIGHT: Grid = [
    "................",
    "................",
    ".....hhaa.......",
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
    ".....hhaa.......",
    "....hhaaaa......",
    "....******......",
    "....d...........",
    "....d...........",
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
    ".....hhaa.......",
    "....hhaaaa......",
    "....haaaad......",
    "....aaaadd......",
    "....a****d......",
    ".....aaad.......",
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
    ".....hhaa.......",
    "....hhaaaa......",
    "....******......",
    "....a....d......",
    "....a....d......",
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
    ".....hhaa.......",
    "....hhaaaa......",
    "....******......",
    "....aaaaad......",
    "....aaaadd......",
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
    ".....hhaa.......",
    "....hhaaaa......",
    "....haaaad......",
    "....adddda......",
    "....a****d......",
    ".....aaad.......",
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
    ".....hhaa.......",
    "....hhaaaa......",
    "....haaaad......",
    "....aaaaad......",
    "....a****d......",
    ".....aaad.......",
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
    ('M', rgb(0xf8fafc)), // bright steel edge
    ('m', rgb(0xcbd5e1)), // steel body
    ('d', rgb(0x64748b)), // shaded steel fuller
    ('g', rgb(0xd4a017)), // gold guard
    ('G', rgb(0xfef08a)), // gold highlight
    ('w', rgb(0x8b5a2b)), // wood / grip
    ('W', rgb(0xb87d44)), // warm wood highlight
    ('s', rgb(0xe5e7eb)), // bowstring
];

#[rustfmt::skip]
const SWORD: Grid = [
    "................",
    "................",
    "................",
    "...........M....",
    "...........M....",
    "...........m....",
    "...........m....",
    "...........d....",
    "..........Ggg...",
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
    "...........M....",
    "...........m....",
    "..........Ggg...",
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
    "...........Mm...",
    "...........Mm...",
    "...........Mm...",
    "...........md...",
    "...........Mm...",
    "...........md...",
    "...........md...",
    "..........Gggg..",
    "...........W....",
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
    "..........MMmm..",
    "..........m*dd..",
    "...........W....",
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
    ".........MMMmm..",
    ".........mm*md..",
    ".........mdddd..",
    "...........W....",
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
    "...........Ww...",
    "...........s.W..",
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
    "...........Ww...",
    "...........s.W..",
    "...........s..W.",
    "...........s..W.",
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
        "Marsh Leech" => (&MARSH_LEECH, LEECH_LEGEND),
        "Bog Wraith" => (&BOG_WRAITH, WRAITH_LEGEND),
        "Yeti" => (&YETI, YETI_LEGEND),
        "Ice Wyrm" => (&ICE_WYRM, WYRM_LEGEND),
        "Fire Imp" => (&FIRE_IMP, IMP_LEGEND),
        "Salamander" => (&SALAMANDER, SALAMANDER_LEGEND),
        "Reefclaw" => (&REEFCLAW, REEFCLAW_LEGEND),
        "Siren" => (&SIREN, SIREN_LEGEND),
        "Dune Scorpion" => (&DUNE_SCORPION, SCORPION_LEGEND),
        "Sandworm" => (&SANDWORM, SANDWORM_LEGEND),
        "Starspawn" => (&STARSPAWN, STARSPAWN_LEGEND),
        "Sporeling" => (&SPORELING, SPORELING_LEGEND),
        "Harpy" => (&HARPY, HARPY_LEGEND),
        "Brass Sentinel" => (&SENTINEL, SENTINEL_LEGEND),
        "Gearwasp" => (&GEARWASP, GEARWASP_LEGEND),
        "Will-o'-Wisp" => (&WISP, WISP_LEGEND),
        "Doppelganger" => (&DOPPELGANGER, DOPPELGANGER_LEGEND),
        "Thunderbird" => (&THUNDERBIRD, THUNDERBIRD_LEGEND),
        "Mycelid Shaman" => (&MYCELID, MYCELID_LEGEND),
        "Crater Golem" => (&CRATER_GOLEM, GOLEM_LEGEND),
        crate::monster::HEART => (&HEART, HEART_LEGEND),
        _ => return None,
    };
    Some(Sprite::blank().paint(grid, legend, Color::BLACK))
}

const GOBLIN_LEGEND: Legend = &[
    ('G', rgb(0x84cc16)), // bright skin highlight
    ('g', rgb(0x65a30d)), // skin
    ('S', rgb(0x3f6212)), // skin shadow
    ('y', rgb(0xfacc15)), // eye
    ('k', rgb(0x111827)), // pupil
    ('w', rgb(0xf5f5f4)), // teeth
    ('b', rgb(0x78716c)), // rags
    ('B', rgb(0x524c47)), // shaded rags
    ('M', rgb(0xf8fafc)), // bright blade tip
    ('m', rgb(0xd1d5db)), // blade
    ('d', rgb(0x5c3a1e)), // hilt
];

#[rustfmt::skip]
const GOBLIN: Grid = [
    "................",
    "................",
    "................",
    "................",
    "G....GGGGgg....G",
    "Gg..GGgggggg..gS",
    ".gSgykgggykgSS..",
    "...ggggggggSS...",
    "....gwwwwwwS....",
    ".....ggSSSS.....",
    "....bbbBBBBB....",
    "..M.gbbBBBBg....",
    "..m.SbbBBBBg....",
    "..dSgBBBBBB.....",
    ".....gS..gS.....",
    "....ggS..ggS....",
];

const SKELETON_LEGEND: Legend = &[
    ('W', rgb(0xfafaf9)), // sunlit skull crown
    ('w', rgb(0xe7e5e4)), // bone
    ('s', rgb(0xa8a29e)), // shaded bone
    ('k', rgb(0x1c1917)), // sockets
    ('R', rgb(0xe09f63)), // bright rust edge
    ('r', rgb(0xc2814d)), // rusty blade
    ('h', rgb(0x57534e)), // hilt
];

#[rustfmt::skip]
const SKELETON: Grid = [
    "................",
    ".....WWWWww.....",
    "....WWwwwwss....",
    "....wkkwwkks....",
    "....wkkwwkks....",
    ".....wwkkss.....",
    ".....wkwksk.....",
    "......wwss......",
    "..R.WWwwwwss....",
    "..R.w.wwss.s....",
    "..r.wwwwssss....",
    "..r.w.wwss.s....",
    ".hhhw.wwss.s....",
    "......w..s......",
    "......w..s......",
    ".....ws..ss.....",
];

const WOLF_LEGEND: Legend = &[
    ('l', rgb(0x9ca3af)), // silver back fur
    ('g', rgb(0x6b7280)), // mid fur
    ('d', rgb(0x374151)), // dark fur / belly / paws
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
    "..l.l...........",
    "..llgg..........",
    ".lyggg..........",
    "llggggglllllll.d",
    "kggggggggggggld.",
    ".wwggggggggggdd.",
    "...ggdddddddd...",
    "...gg.d...g.dd..",
    "...gg.d...g.dd..",
    "..ddd.d...d.ddd.",
];

const ORC_LEGEND: Legend = &[
    ('O', rgb(0x65a30d)), // lit skin
    ('o', rgb(0x4d7c0f)), // skin
    ('s', rgb(0x365314)), // shaded skin
    ('r', rgb(0xdc2626)), // eye
    ('w', rgb(0xfef3c7)), // tusks
    ('l', rgb(0x8c552b)), // leather
    ('L', rgb(0x5c3618)), // shaded leather
    ('k', rgb(0x292524)), // belt / boots
    ('b', rgb(0x92400e)), // club
    ('m', rgb(0xcbd5e1)), // iron club studs
];

#[rustfmt::skip]
const ORC_BRUTE: Grid = [
    "................",
    ".bm.............",
    "bbmb..OOOOoo....",
    "mbbb.OOooooos...",
    ".bb..oroorooos..",
    "..b..ooooooos...",
    "..b..owoooowos..",
    "..b...ooooss....",
    "..OOllLLLLllss..",
    "...olllLLLLlss..",
    "....llLLLLLL.os.",
    "....kkkkkkkk....",
    "....llLLLLLL....",
    "....oos..oos....",
    "....oos..oos....",
    "...kkkk..kkkk...",
];

const TROLL_LEGEND: Legend = &[
    ('T', rgb(0x94a3b8)), // sunlit stone skin
    ('t', rgb(0x64748b)), // stony skin
    ('d', rgb(0x334155)), // dark skin
    ('M', rgb(0x65a30d)), // bright moss
    ('m', rgb(0x4d7c0f)), // moss
    ('y', rgb(0xfde047)), // eye
    ('w', rgb(0xf5f5f4)), // teeth
    ('l', rgb(0x57534e)), // loincloth
];

#[rustfmt::skip]
const CAVE_TROLL: Grid = [
    "....TTTTtt......",
    "...TTttttdd.....",
    "..tttyttytd.....",
    "..ttttttttdd....",
    "..ttwttttwdd....",
    "...ttttttdd.....",
    ".MTTtttttttttM..",
    "mTTttmtttttttdm.",
    "ttt.tttttttd.ttd",
    "ttt.tttMtttd.ttd",
    "ttd.ttttttdd.ttd",
    "td..llllllll..td",
    "dd..llllllll..dd",
    "....ttd..ttd....",
    "....ttd..ttd....",
    "...dddd..dddd...",
];

const LEECH_LEGEND: Legend = &[
    ('l', rgb(0x4d5b2a)), // body
    ('L', rgb(0x6b7c3a)), // stripe
    ('d', rgb(0x2a3217)), // underside
    ('m', rgb(0x7f1d1d)), // mouth
    ('w', rgb(0xf5f5f4)), // teeth
    ('s', rgb(0x86efac)), // slime
];

#[rustfmt::skip]
const MARSH_LEECH: Grid = [
    "................",
    "................",
    "................",
    "................",
    "..........dddd..",
    ".........dllllld",
    "........dlLLLLlm",
    ".....dddlllllldw",
    "...ddlllLLLllldm",
    "..dlllLLLllllld.",
    ".dlLLLllllllldd.",
    "dlllllldddddd...",
    "dllldddd........",
    ".ddd............",
    "..s....s...s....",
    "................",
];

const WRAITH_LEGEND: Legend = &[
    ('c', rgb(0x3f6152)), // tattered shroud
    ('C', rgb(0x5f8f7a)), // pale shroud
    ('k', rgb(0x0f1a14)), // empty hood
    ('e', rgb(0xbef264)), // eye
    ('w', rgb(0x9fd8c0)), // marsh-light wisp
];

#[rustfmt::skip]
const BOG_WRAITH: Grid = [
    "......cccc......",
    ".....cCCCCc.....",
    "....cCkkkkCc....",
    "....cCekkeCc....",
    "....cCkkkkCc....",
    "...ccCCkkCCcc...",
    "..wcCCCCCCCCcw..",
    ".w.cCCCCCCCCc.w.",
    "...cCCcCCcCCc...",
    "...cCCCCCCCCc...",
    "....cCCcCCcCc...",
    "....cCCCCCCCc...",
    ".....cCcCcCc....",
    ".....c.c.c.c....",
    "....w..w..w..w..",
    "................",
];

const YETI_LEGEND: Legend = &[
    ('f', rgb(0xe5e7eb)), // shaggy white fur
    ('F', rgb(0xb6bcc6)), // shaded fur
    ('k', rgb(0x6b7280)), // grey face
    ('e', rgb(0x1e3a8a)), // eye
    ('w', rgb(0xf8fafc)), // fang
    ('c', rgb(0x374151)), // claws
];

#[rustfmt::skip]
const YETI: Grid = [
    ".....ffffff.....",
    "....ffffffff....",
    "...ffkkkkkkff...",
    "...fkekkkkekf...",
    "...fkkwkkwkkf...",
    "..ffFkkkkkkFff..",
    ".ffffFFFFFFffff.",
    "ffffffffffffffff",
    "fff.ffFFFFff.fff",
    "fff.ffffffff.fff",
    "cff.ffFFFFff.ffc",
    ".c..ffffffff..c.",
    "....fffFFfff....",
    "....fff..fff....",
    "...ffff..ffff...",
    "...cccc..cccc...",
];

const WYRM_LEGEND: Legend = &[
    ('b', rgb(0x93c5fd)), // pale scales
    ('B', rgb(0x60a5fa)), // scales
    ('d', rgb(0x1e40af)), // dark belly scales
    ('e', rgb(0xfde047)), // eye
    ('k', rgb(0x0f172a)), // maw
    ('w', rgb(0xf0f9ff)), // frost spines
];

#[rustfmt::skip]
const ICE_WYRM: Grid = [
    "..........ww....",
    ".........wbbw...",
    "........bbbbbb..",
    ".......bbebbbbk.",
    ".......bbbbbbkkw",
    "......bbbBBbbb..",
    ".w...bbbBB......",
    "wbw.bbbBB.......",
    ".bbbbbBB...w....",
    "..bbBBBbbbwbw...",
    "...BBdbbbbbbbw..",
    "....ddBBBBBbbb..",
    ".....dddBBBBbb..",
    "........dddbb...",
    "..........ddb...",
    "...........dd...",
];

const IMP_LEGEND: Legend = &[
    ('r', rgb(0xdc2626)), // red skin
    ('R', rgb(0x991b1b)), // shaded skin
    ('o', rgb(0xf97316)), // flame
    ('y', rgb(0xfde047)), // flame tip
    ('e', rgb(0xfef08a)), // glowing eye
    ('k', rgb(0x1c1917)), // horns and mouth
];

#[rustfmt::skip]
const FIRE_IMP: Grid = [
    "......y..y......",
    ".....oy..yo.....",
    ".....oo..oo.....",
    "....kRrrrrRk....",
    "....RrerrerR....",
    "....RrrkkrrR....",
    ".....RrrrrR.....",
    "..o.rrrrrrrr.o..",
    ".oyrrRrrrrRrryo.",
    "..o.rrrrrrrr.o..",
    "....rRrrrrRr....",
    ".....rr..rr.....",
    ".....rr..rr.....",
    "....RR....RR....",
    "......oyyo......",
    ".......oo.......",
];

const SALAMANDER_LEGEND: Legend = &[
    ('s', rgb(0xea580c)), // scales
    ('S', rgb(0x9a3412)), // shaded scales
    ('b', rgb(0xfdba74)), // belly
    ('k', rgb(0x1c1917)), // spots and mouth
    ('e', rgb(0xfde047)), // eye
    ('f', rgb(0xfbbf24)), // flame on the tail
];

#[rustfmt::skip]
const SALAMANDER: Grid = [
    "................",
    "................",
    "................",
    "................",
    "..........sss...",
    ".........ssesss.",
    "..ff.....ssssssk",
    ".fsf..sSsssssbb.",
    "..ssSsskssSsbbb.",
    "...sssssssssbb..",
    "....SsbbbbbsS...",
    "....s.s...s.s...",
    "...ss.ss.ss.ss..",
    "................",
    "................",
    "................",
];

/// A zone's mini boss: its kind of monster, wearing a gold crown. The Crater's Heart needs no crown.
pub fn boss(species: &str) -> Option<Sprite> {
    let sprite = monster(species)?;
    if species == crate::monster::HEART {
        return Some(sprite);
    }
    Some(sprite.paint(&CROWN, CROWN_LEGEND, Color::BLACK))
}

const CROWN_LEGEND: Legend = &[
    ('y', rgb(0xfacc15)), // gold
    ('Y', rgb(0xfde047)), // lit gold
    ('r', rgb(0xdc2626)), // ruby
];

#[rustfmt::skip]
const CROWN: Grid = [
    "....y..y..y.....",
    "....yyYyyYyy....",
    "....yryyyyry....",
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
    "................",
];

const WISP_LEGEND: Legend = &[
    ('w', rgb(0xe0f2fe)), // pale flame edge
    ('b', rgb(0x7dd3fc)), // flame
    ('B', rgb(0x38bdf8)), // bright heart
    ('k', rgb(0x1e3a8a)), // eyes
    ('g', rgb(0xbae6fd)), // trailing sparks
];

#[rustfmt::skip]
const WISP: Grid = [
    "................",
    ".......w........",
    "......wbw.......",
    ".....wbBbw......",
    "....wbBBBbw.....",
    "...wbBkBkBbw....",
    "...wbBBBBBbw....",
    "....wbBBBbw.....",
    ".....wbbbw......",
    "......wbw..g....",
    ".......w..g.....",
    "....g...w.......",
    "........g.......",
    "......g.........",
    "................",
    "................",
];

const DOPPELGANGER_LEGEND: Legend = &[
    ('d', rgb(0x1e1b2e)), // shadowy head
    ('D', rgb(0x312e4a)), // shadowy body
    ('s', rgb(0xc7d2fe)), // mirror-silver edge
    ('e', rgb(0xf8fafc)), // white eyes
    ('w', rgb(0x94a3b8)), // a copy of a blade
];

#[rustfmt::skip]
const DOPPELGANGER: Grid = [
    "................",
    "......ssss......",
    ".....sdddds.....",
    ".....dedded.....",
    ".....sdddds.....",
    "......sdds......",
    "....ssDDDDss...w",
    "...sDDDDDDDDs.w.",
    "..sDDdDDdDDsw...",
    "..sD.DDDDDD.sw..",
    "....sDDDDDDs.w..",
    "....sDDDDDDs....",
    "....sDD..DDs....",
    "....sDD..DDs....",
    "...ssDs..sDss...",
    "................",
];

const SENTINEL_LEGEND: Legend = &[
    ('b', rgb(0xb08d57)), // brass plating
    ('B', rgb(0xd4b06a)), // polished brass
    ('d', rgb(0x6b5530)), // dark joints
    ('e', rgb(0x38bdf8)), // glowing eye slit
    ('r', rgb(0x9a4a22)), // rust
];

#[rustfmt::skip]
const SENTINEL: Grid = [
    "................",
    ".....bbbbbb.....",
    ".....BeeeeB.....",
    ".....bbbbbb.....",
    "......dbbd......",
    "...dbbBBBBbbd...",
    "..dbBBbbbbBBbd..",
    "..db.bbrbbb.bd..",
    "..dd.bbbbbb.dd..",
    "..BB.bbbrbb.BB..",
    "......bbbb......",
    ".....dd..dd.....",
    ".....bb..bb.....",
    "....bbb..bbb....",
    "....ddd..ddd....",
    "................",
];

const GEARWASP_LEGEND: Legend = &[
    ('y', rgb(0xd4a017)), // brass stripes
    ('k', rgb(0x2a2624)), // iron stripes
    ('w', rgb(0xa8a29e)), // steel wings
    ('W', rgb(0xe7e5e4)), // bright wing edges
    ('e', rgb(0xef4444)), // red eyes
    ('s', rgb(0x6b625b)), // stinger
];

#[rustfmt::skip]
const GEARWASP: Grid = [
    "................",
    "...ww......ww...",
    "..wWWw....wWWw..",
    "..wWWWw..wWWWw..",
    "...wwwwkkwwww...",
    "......keek......",
    "......kkkk......",
    ".....yyyyyy.....",
    ".....kkkkkk.....",
    ".....yyyyyy.....",
    "......kkkk......",
    "......yyyy......",
    ".......kk.......",
    ".......ss.......",
    "........s.......",
    "................",
];

const HARPY_LEGEND: Legend = &[
    ('h', rgb(0x7c2d12)), // wild hair
    ('f', rgb(0xf2c9a0)), // face
    ('k', rgb(0x111111)), // eyes
    ('b', rgb(0x57534e)), // feathered body
    ('w', rgb(0x6b7280)), // wings
    ('W', rgb(0x9ca3af)), // lit wing feathers
    ('t', rgb(0xfacc15)), // talons
];

#[rustfmt::skip]
const HARPY: Grid = [
    "................",
    "......hhhh......",
    ".....hffffh.....",
    ".....fkffkf.....",
    "w....hffffh....w",
    "Ww....hbbh....wW",
    "WWw..wbbbbw..wWW",
    ".WWwwwbbbbwwwWW.",
    "..WWwwbbbbwwWW..",
    "....wwbbbbww....",
    "......bbbb......",
    ".....bb..bb.....",
    ".....t....t.....",
    "....tt....tt....",
    "................",
    "................",
];

const THUNDERBIRD_LEGEND: Legend = &[
    ('d', rgb(0x1e3a8a)), // storm-blue feathers
    ('D', rgb(0x2563eb)), // lit feathers
    ('y', rgb(0xfacc15)), // lightning streaks and talons
    ('Y', rgb(0xfef08a)), // brightest lightning
    ('k', rgb(0xf8fafc)), // eye
    ('b', rgb(0xf59e0b)), // beak
];

#[rustfmt::skip]
const THUNDERBIRD: Grid = [
    "................",
    "..y.........y...",
    "...y..dDDd..y...",
    "..y..dDkDDbb.y..",
    ".....dDDDDb.....",
    "dd...ddDDdd...dd",
    "DDd.dDDyDDDd.dDD",
    "DDDddDDYyDDddDDD",
    ".DDDddDyDDDddDD.",
    "..DDDdDDyDDdDD..",
    "....ddDDDDdd....",
    "......dddd......",
    ".....yy..yy.....",
    "....yy....yy....",
    "................",
    "................",
];

const SPORELING_LEGEND: Legend = &[
    ('p', rgb(0x8b5cf6)), // puffball cap
    ('P', rgb(0xc4b5fd)), // lit cap
    ('w', rgb(0xf5f3ff)), // spots and mouth
    ('s', rgb(0xe7e5e4)), // body
    ('k', rgb(0x111111)), // eyes
    ('g', rgb(0x99f6e4)), // drifting spores
    ('d', rgb(0x57534e)), // little feet
];

#[rustfmt::skip]
const SPORELING: Grid = [
    "................",
    "..g..........g..",
    "......pppp......",
    "....pPPpppwp....",
    "...pPPpwpppppp..",
    "..pPPppppppwppp.",
    "..ppppppppppppp.",
    "...ssssssssss...",
    "...ssksssskss...",
    "...sssswwssss...",
    "....ssssssss....",
    ".....d....d.....",
    "....dd....dd....",
    "................",
    "................",
    "................",
];

const MYCELID_LEGEND: Legend = &[
    ('p', rgb(0x7c3aed)), // cap
    ('P', rgb(0xa78bfa)), // lit cap
    ('w', rgb(0xede9fe)), // spots
    ('g', rgb(0x4c1d95)), // gills
    ('f', rgb(0xd6d3d1)), // pale face, hands and feet
    ('k', rgb(0x2dd4bf)), // glowing eyes
    ('r', rgb(0x3f3a56)), // robe
    ('R', rgb(0x57507a)), // lit robe
    ('t', rgb(0x78350f)), // staff
    ('o', rgb(0x2dd4bf)), // glowing orb
    ('O', rgb(0xccfbf1)), // orb's bright heart
];

#[rustfmt::skip]
const MYCELID: Grid = [
    "...........ooo..",
    "....pppppp.oOo..",
    "..pPPwpppppp.t..",
    ".pPPppppwppp.t..",
    "..gggggggggg.t..",
    "....ffffff...t..",
    "....fkffkf...t..",
    "....ffffff...t..",
    "...rrrrrrrr.ft..",
    "..rrRrrrrRrrrt..",
    "..rRrrrrrrRr.t..",
    "...rrrrrrrrr.t..",
    "...rrrrrrrrr.t..",
    "....rrr..rrr.t..",
    "....ff....ff.t..",
    "................",
];

const STARSPAWN_LEGEND: Legend = &[
    ('v', rgb(0x6d28d9)), // violet body
    ('V', rgb(0xa78bfa)), // lit points
    ('k', rgb(0x0b0614)), // the void within
    ('y', rgb(0xfde047)), // eye
    ('w', rgb(0xf5f3ff)), // star glints
];

#[rustfmt::skip]
const STARSPAWN: Grid = [
    ".......w........",
    ".......V........",
    "......vVv.......",
    "w....vVVVv....w.",
    ".V..vVkkkVv..V..",
    "..vvVkkkkkVvv...",
    "...vVkkykkVv....",
    "vVVVVkyyykVVVVv.",
    "...vVkkykkVv....",
    "..vvVkkkkkVvv...",
    ".V..vVkkkVv..V..",
    "w....vVVVv....w.",
    "......vVv.......",
    ".......V........",
    ".......w........",
    "................",
];

const GOLEM_LEGEND: Legend = &[
    ('r', rgb(0x3b3152)), // rock
    ('R', rgb(0x5b4b78)), // lit rock
    ('k', rgb(0x1f1a2b)), // shadow
    ('c', rgb(0xa78bfa)), // glowing cracks
    ('e', rgb(0xfde047)), // eyes
];

#[rustfmt::skip]
const CRATER_GOLEM: Grid = [
    "................",
    "....rrrrrrrr....",
    "...rRRRRRRRRr...",
    "...rReRRRReRr...",
    "...rRRRccRRRr...",
    "..rrrRRRRRRrrr..",
    ".rRRrrcRRcrrRRr.",
    "rRRRRrRccRrRRRRr",
    "rRcRRrRRRRrRRcRr",
    "rRRRkrRRcRrkRRRr",
    ".rrr.rRRRRr.rrr.",
    "kRRk.rcRRRr.kRRk",
    ".kk..rRRcRr..kk.",
    ".....rrrrrr.....",
    "....rrr..rrr....",
    "...kkkk..kkkk...",
];

const HEART_LEGEND: Legend = &[
    ('d', rgb(0x4c1d95)), // dark shards
    ('P', rgb(0xa78bfa)), // crystal
    ('w', rgb(0xfdf4ff)), // white-hot rim
    ('y', rgb(0xfde047)), // burning core
    ('o', rgb(0xf97316)), // core embers
];

#[rustfmt::skip]
const HEART: Grid = [
    "......d..d......",
    ".d...dPddPd...d.",
    "..d.dPPPPPPd.d..",
    "...dPPwwwwPPd...",
    "..dPPwyyyywPPd..",
    ".dPPwyoyyoywPPd.",
    "dPPwyooyyooywPPd",
    "dPPwyoyyyyoywPPd",
    ".dPPwyoyyoywPPd.",
    "..dPPwyyyywPPd..",
    "...dPPwwwwPPd...",
    "..d.dPPPPPPd.d..",
    ".d...dPPPPd...d.",
    "......dPPd......",
    ".......dd.......",
    "................",
];

// ============================================================================
// Villagers
// ============================================================================

pub fn villager(villager: Villager) -> Sprite {
    let (grid, legend) = match villager {
        Villager::Badger => (&BADGER, BADGER_LEGEND),
        Villager::Hare => (&HARE, HARE_LEGEND),
        Villager::Owl => (&OWL, OWL_LEGEND),
        Villager::Toad => (&TOAD, TOAD_LEGEND),
        Villager::Frog => (&FROG, FROG_LEGEND),
        Villager::Turtle => (&TURTLE, TURTLE_LEGEND),
        Villager::Hedgehog => (&HEDGEHOG, HEDGEHOG_LEGEND),
        Villager::Porcupine => (&PORCUPINE, PORCUPINE_LEGEND),
        Villager::Ermine => (&ERMINE, ERMINE_LEGEND),
        Villager::Otter => (&OTTER, OTTER_LEGEND),
        Villager::Gull => (&GULL, GULL_LEGEND),
        Villager::Pelican => (&PELICAN, PELICAN_LEGEND),
        Villager::Chameleon => (&CHAMELEON, CHAMELEON_LEGEND),
        Villager::Gecko => (&GECKO, GECKO_LEGEND),
        Villager::Fox => (&FENNEC, FENNEC_LEGEND),
        Villager::Mole => (&MOLE, MOLE_LEGEND),
        Villager::Bat => (&BAT, BAT_LEGEND),
        Villager::Shrew => (&SHREW, SHREW_LEGEND),
        Villager::Eagle => (&EAGLE, EAGLE_LEGEND),
        Villager::Falcon => (&FALCON, FALCON_LEGEND),
        Villager::SnowyOwl => (&OWL, SNOWY_OWL_LEGEND),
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

/// Hollis wears the same shape as Elder Ashgrove, in winter white.
const SNOWY_OWL_LEGEND: Legend = &[
    ('b', rgb(0xd1d5db)), // speckled feathers
    ('l', rgb(0xf9fafb)), // white breast
    ('w', rgb(0xffffff)), // face disc
    ('y', rgb(0xfacc15)), // eye
    ('k', rgb(0x111111)), // pupil
    ('o', rgb(0x374151)), // beak and talons
];

const EAGLE_LEGEND: Legend = &[
    ('w', rgb(0xf5f5f4)), // white head
    ('k', rgb(0x111111)), // eye
    ('y', rgb(0xfacc15)), // beak and feet
    ('o', rgb(0x92400e)), // beak tip
    ('b', rgb(0x6b3f1d)), // brown feathers
    ('B', rgb(0x8b5a2b)), // lit feathers
];

#[rustfmt::skip]
const EAGLE: Grid = [
    "................",
    ".....wwwwww.....",
    "....wwwwwwww....",
    "....wwkwwwwyy...",
    "....wwwwwwyyyo..",
    ".....wwwwww.y...",
    "....bbwwwwbb....",
    "...bbbbbbbbbb...",
    "..bbBbbbbbbBbb..",
    ".bbBbbbbbbbbBbb.",
    ".bB.bbbbbbbb.Bb.",
    "....bbbbbbbb....",
    ".....bbbbbb.....",
    ".....yy..yy.....",
    "....yyy..yyy....",
    "................",
];

const FALCON_LEGEND: Legend = &[
    ('g', rgb(0x64748b)), // slate feathers
    ('G', rgb(0x475569)), // wingtips
    ('d', rgb(0x1e293b)), // dark cheek stripe
    ('k', rgb(0x111111)), // eye
    ('w', rgb(0xf1f5f9)), // cream breast
    ('l', rgb(0x94a3b8)), // breast bars
    ('y', rgb(0xfacc15)), // beak and feet
    ('o', rgb(0x1f2937)), // beak tip
];

#[rustfmt::skip]
const FALCON: Grid = [
    "................",
    ".....gggggg.....",
    "....gggggggg....",
    "....gkwggggyy...",
    "....gdwwgggyyo..",
    ".....dwwwgg.....",
    "....gwlwlwlg....",
    "...ggwlwlwlgg...",
    "..gGgwwlwlwgGg..",
    ".gGggwlwlwlggGg.",
    ".G..gwwwwwwg..G.",
    "....gggggggg....",
    ".....gggggg.....",
    ".....yy..yy.....",
    "....yyy..yyy....",
    "................",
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

const TOAD_LEGEND: Legend = &[
    ('b', rgb(0x8a7a3e)), // warty olive skin
    ('w', rgb(0x5f5428)), // warts and feet
    ('m', rgb(0x3f3517)), // wide mouth
    ('o', rgb(0xd97706)), // golden eye
    ('k', rgb(0x111111)), // pupil
    ('y', rgb(0xe3d6a3)), // pale belly
    ('s', rgb(0x7e4a8c)), // knitted shawl
];

#[rustfmt::skip]
const TOAD: Grid = [
    "................",
    "................",
    "....bbb..bbb....",
    "...bokbbbbokb...",
    "..bbbbbbbbbbbb..",
    "..bwbbbbbbbbwb..",
    "..bmmmmmmmmmmb..",
    "...bbbbbbbbbb...",
    "..ssssssssssss..",
    ".ssssyyyyyyssss.",
    ".bss.yyyyyy.ssb.",
    "..b.yyyyyyyy.b..",
    "...byyyyyyyyb...",
    "...bbbbbbbbbb...",
    "..wbbb....bbbw..",
    "..www......www..",
];

const FROG_LEGEND: Legend = &[
    ('g', rgb(0x5a9e3a)), // green skin
    ('d', rgb(0x3b6e26)), // mouth and feet
    ('y', rgb(0xd9e8a0)), // pale belly
    ('w', rgb(0xf5f5f4)), // eye white
    ('k', rgb(0x111111)), // pupil
    ('h', rgb(0xe0c068)), // straw hat
    ('r', rgb(0xb91c1c)), // hat band
];

#[rustfmt::skip]
const FROG: Grid = [
    "................",
    "....hhhhhhhh....",
    "...hrrrrrrrrh...",
    ".hhhhhhhhhhhhhh.",
    "...gwwggggwwg...",
    "..ggwkggggkwgg..",
    "..gggggggggggg..",
    "..gddddddddddg..",
    "...gggggggggg...",
    "....gyyyyyyg....",
    "...ggyyyyyygg...",
    "..gg.yyyyyy.gg..",
    "..d..yyyyyy..d..",
    "....ggyyyygg....",
    "...dddg..gddd...",
    "..dddd....dddd..",
];

const TURTLE_LEGEND: Legend = &[
    ('g', rgb(0x7fa65a)), // skin
    ('d', rgb(0x4e6b34)), // mouth
    ('k', rgb(0x111111)), // eye
    ('s', rgb(0x6b4f2a)), // shell
    ('l', rgb(0x9c7a44)), // shell ridges
    ('y', rgb(0xd8c98a)), // belly plate
    ('m', rgb(0x4f7d2a)), // moss on the shell
    ('t', rgb(0x8b6b3f)), // punting pole
];

#[rustfmt::skip]
const TURTLE: Grid = [
    "................",
    "......gggg......",
    ".....gggggg.....",
    ".....gkggkg....t",
    ".....gggggg....t",
    "......gddg.....t",
    "...mmmssssmmm..t",
    "..slssyyyysslsgt",
    ".sslsyyyyyyslsgt",
    ".gslsyyyyyyslg.t",
    ".g.lsyyyyyysl..t",
    "...slsyyyysls..t",
    "....sssssssss..t",
    "....gg....gg...t",
    "...ggg....ggg..t",
    "...............t",
];

const HEDGEHOG_LEGEND: Legend = &[
    ('s', rgb(0x6b4a2e)), // spines
    ('t', rgb(0xd6c2a0)), // spine tips
    ('f', rgb(0xe3c9a0)), // face and belly
    ('k', rgb(0x111111)), // eye
    ('n', rgb(0x2b1d14)), // nose
    ('a', rgb(0xc2410c)), // apron
    ('p', rgb(0x8a6a4a)), // paws
];

#[rustfmt::skip]
const HEDGEHOG: Grid = [
    "................",
    "....t.t.t.t.....",
    "...ssssssssss...",
    "..tssssssssssst.",
    "..sssffffffsss..",
    ".tssfkffffkfsst.",
    "..ssffffffffss..",
    "..ssfffnnfffss..",
    "...sssffffsss...",
    "..tsaaaaaaaast..",
    "..ssaaaaaaaass..",
    "..p.aaaaaaaa.p..",
    "....aaaaaaaa....",
    "....ssssssss....",
    ".....pp..pp.....",
    "................",
];

const PORCUPINE_LEGEND: Legend = &[
    ('q', rgb(0x3f3a36)), // quills
    ('w', rgb(0xf5f0e6)), // quill tips
    ('b', rgb(0x5c4a3a)), // body
    ('f', rgb(0x8a7560)), // face, paws and feet
    ('k', rgb(0x111111)), // eye
    ('n', rgb(0x2b1d14)), // nose
    ('h', rgb(0x9ca3af)), // helmet
    ('p', rgb(0x8b6b3f)), // spear shaft
    ('e', rgb(0xd1d5db)), // spearhead
];

#[rustfmt::skip]
const PORCUPINE: Grid = [
    "..............e.",
    ".....hhhhh....e.",
    "..w.hhhhhhh.w.p.",
    ".wqqqffffffqqwp.",
    "wqqfkffffkfqqqp.",
    "wqqqffnnffqqqqp.",
    ".wqqqffffqqqqwp.",
    "wqqqbbbbbbqqqfp.",
    ".wqqbbbbbbbqqwp.",
    "wqqqbbbbbbbqqqp.",
    ".wqqbbbbbbbqqwp.",
    "..wqbbbbbbbqw.p.",
    "....bbbbbbb...p.",
    "....bb...bb...p.",
    "...fff..fff...p.",
    "................",
];

const ERMINE_LEGEND: Legend = &[
    ('w', rgb(0xf5f7fa)), // white winter coat
    ('g', rgb(0xcbd5e1)), // shading and feet
    ('k', rgb(0x111111)), // eyes and tail tip
    ('n', rgb(0xf4a6b6)), // nose
    ('s', rgb(0x2563eb)), // scarf
];

#[rustfmt::skip]
const ERMINE: Grid = [
    "................",
    "................",
    "....ww....ww....",
    "....wwwwwwww....",
    "...wwkwwwwkww...",
    "...wwwwnnwwww...",
    "....wwwwwwww....",
    "....ssssssss....",
    ".....wwwwwws....",
    ".....wwggwww....",
    ".....wwggwww....",
    "....wwwwwwww....",
    "....wwwwwwww.ww.",
    "....ww....ww.wk.",
    "...ggg....ggg.kk",
    "................",
];

const REEFCLAW_LEGEND: Legend = &[
    ('r', rgb(0xc2410c)), // shell
    ('R', rgb(0xf97316)), // lit shell
    ('d', rgb(0x7c2d12)), // legs and shadow
    ('b', rgb(0xd6d3d1)), // barnacles
    ('w', rgb(0xf5f5f4)), // eyestalk
    ('k', rgb(0x111111)), // eye
];

#[rustfmt::skip]
const REEFCLAW: Grid = [
    "................",
    "................",
    ".RR..........RR.",
    "RrrR........RrrR",
    "Rr.r..w..w..r.rR",
    ".Rrr..k..k..rrR.",
    "..dr..d..d..rd..",
    "...drRRRRRRrd...",
    "...rRRbRRbRRr...",
    "..rrRRRRRRRRrr..",
    ".d.rrrrrrrrrr.d.",
    "d..drrrrrrrrd..d",
    "..d..dddddd..d..",
    ".d..d......d..d.",
    "................",
    "................",
];

const SIREN_LEGEND: Legend = &[
    ('h', rgb(0x0f766e)), // hair
    ('H', rgb(0x14b8a6)), // lit hair
    ('s', rgb(0xbfe3ea)), // pale skin
    ('k', rgb(0x1e3a8a)), // eyes
    ('m', rgb(0x7dd3fc)), // singing mouth
    ('t', rgb(0x0e7490)), // tail
    ('T', rgb(0x22d3ee)), // tail scales
    ('f', rgb(0x67e8f9)), // fins
];

#[rustfmt::skip]
const SIREN: Grid = [
    "......HHHH......",
    ".....HhhhhH.....",
    "....Hhsssshh....",
    "....hsksskshh...",
    "...hhssmmsshh...",
    "...hh.ssss.hh...",
    "..hh.ssssss.hh..",
    "..h.ss.ss.ss.h..",
    "....s.tTTt.s....",
    ".......tTTt.....",
    "......tTTt......",
    ".....tTTt.......",
    ".....tTt........",
    "......tTt.......",
    ".......ftf......",
    "......ff.ff.....",
];

const OTTER_LEGEND: Legend = &[
    ('b', rgb(0x7a5233)), // fur
    ('l', rgb(0xd9b991)), // pale face and belly
    ('k', rgb(0x111111)), // eye
    ('n', rgb(0x2b1d14)), // nose
    ('w', rgb(0xf5f5f4)), // whiskers
    ('a', rgb(0x3b82f6)), // apron
    ('p', rgb(0x5c3d24)), // paws
];

#[rustfmt::skip]
const OTTER: Grid = [
    "................",
    "....bb....bb....",
    "...bbbbbbbbbb...",
    "...bbllllllbb...",
    "...blkllllklb...",
    "..wblllnnlllbw..",
    "...bllllllllb...",
    "....bbllllbb....",
    "...bbaaaaaabb...",
    "..bbaaaaaaaabb..",
    "..p.aaaaaaaa.p..",
    "....aaaaaaaa....",
    "....bbbbbbbb....",
    "....bb....bb....",
    "...ppp....ppp...",
    "................",
];

const GULL_LEGEND: Legend = &[
    ('w', rgb(0xf5f5f4)), // white feathers
    ('g', rgb(0x9ca3af)), // grey wings
    ('G', rgb(0x6b7280)), // wingtips
    ('y', rgb(0xfacc15)), // beak
    ('o', rgb(0xf97316)), // beak tip
    ('k', rgb(0x111111)), // eye
    ('h', rgb(0x1e3a5f)), // captain's hat
    ('e', rgb(0xfacc15)), // hat badge
    ('f', rgb(0xf59e0b)), // feet
];

#[rustfmt::skip]
const GULL: Grid = [
    "....hhhhhh......",
    "...hhhehhhh.....",
    "..hhhhhhhhhh....",
    "....wwwwww......",
    "...wwkwwwwyy....",
    "...wwwwwwwyyo...",
    "....wwwwww......",
    "...gwwwwwwg.....",
    "..ggwwwwwwgg....",
    ".Gggwwwwwwgg....",
    ".G.gwwwwwwgG....",
    "...gwwwwwwg.G...",
    "....wwwwww......",
    ".....f..f.......",
    "....ff..ff......",
    "................",
];

const PELICAN_LEGEND: Legend = &[
    ('w', rgb(0xf1f5f9)), // white feathers
    ('g', rgb(0xcbd5e1)), // grey wings
    ('G', rgb(0x64748b)), // wingtips
    ('k', rgb(0x111111)), // eye
    ('y', rgb(0xfbbf24)), // beak
    ('o', rgb(0xf59e0b)), // full pouch
    ('f', rgb(0xea580c)), // feet
];

#[rustfmt::skip]
const PELICAN: Grid = [
    "................",
    ".....www........",
    "....wwwww.......",
    "....wkwwyyyyyy..",
    "....wwwwyyyyyyy.",
    ".....wwooooooy..",
    ".....wwoooooo...",
    "....wwwoooo.....",
    "...gwwwwww......",
    "..ggwwwwwwg.....",
    ".Gggwwwwwwgg....",
    ".G.gwwwwwwg.....",
    "....wwwwww......",
    ".....f..f.......",
    "....ff..ff......",
    "................",
];

const SCORPION_LEGEND: Legend = &[
    ('b', rgb(0xc28a3e)), // carapace
    ('B', rgb(0xe0a95a)), // lit carapace
    ('d', rgb(0x7a4f1e)), // joints and legs
    ('s', rgb(0x84cc16)), // venomous stinger
    ('k', rgb(0x111111)), // eyes
];

#[rustfmt::skip]
const DUNE_SCORPION: Grid = [
    ".........sBd....",
    "........dB..d...",
    "........dB......",
    ".......dBd......",
    "......dBd.......",
    ".BB..dBBd....BB.",
    "BbbB.dbbd...BbbB",
    "B.bdbbbbbbbbdb.B",
    ".Bbbkbbbbbbkbbb.",
    "...dbBBBBBBbd...",
    "..d.bbbbbbbb.d..",
    ".d..d.d..d.d..d.",
    "................",
    "................",
    "................",
    "................",
];

const SANDWORM_LEGEND: Legend = &[
    ('w', rgb(0xc9a66b)), // hide
    ('W', rgb(0xe3c48d)), // lit hide
    ('d', rgb(0x8a6a3a)), // segment rings
    ('m', rgb(0x3b1d14)), // maw
    ('t', rgb(0xf5f5f4)), // teeth
    ('s', rgb(0xe0b872)), // churned sand
];

#[rustfmt::skip]
const SANDWORM: Grid = [
    "....dWWWWd......",
    "...dWttttWd.....",
    "..dWtmmmmtWd....",
    "..dWmmmmmmWd....",
    "..dWtmmmmtWd....",
    "...dWttttWd.....",
    "...dwwwwwwd.....",
    "....dddddd......",
    "...dwwWwwwd.....",
    "...dwwWwwwd.....",
    "....dddddd......",
    "...dwwWwwwd.....",
    "..dwwwWwwwwd....",
    ".sssdddddddss...",
    "ssssssssssssss..",
    "................",
];

const CHAMELEON_LEGEND: Legend = &[
    ('g', rgb(0x65a30d)), // scales
    ('G', rgb(0x84cc16)), // lit scales
    ('d', rgb(0x3f6212)), // mouth and feet
    ('e', rgb(0xfacc15)), // eye turret
    ('k', rgb(0x111111)), // pupil
    ('c', rgb(0xea580c)), // crest
    ('a', rgb(0xb45309)), // apron
];

#[rustfmt::skip]
const CHAMELEON: Grid = [
    "................",
    "......cccc......",
    ".....cggggc.....",
    "....gggggggg....",
    "...geekggkeeg...",
    "...geeeggeeeg...",
    "....gGddddGg....",
    ".....gggggg.....",
    "....gaaaaaag....",
    "...ggaaaaaagg...",
    "...d.aaaaaa.d...",
    ".....aaaaaa.....",
    ".....gg..gg..gg.",
    ".....gg..gg.g..g",
    "....ddd..ddd.gg.",
    "................",
];

const GECKO_LEGEND: Legend = &[
    ('o', rgb(0xf59e0b)), // skin
    ('O', rgb(0xfbbf24)), // toe pads
    ('d', rgb(0xb45309)), // spots and mouth
    ('e', rgb(0xfef3c7)), // eye
    ('k', rgb(0x111111)), // pupil
    ('s', rgb(0x78350f)), // satchel
];

#[rustfmt::skip]
const GECKO: Grid = [
    "................",
    "................",
    ".....oooooo.....",
    "....oekooeko....",
    "....oooooooo....",
    ".....oddddo.....",
    "......oooo......",
    "....OoodooOs....",
    "...O.ooooo.ss...",
    "...O.odooo.ss...",
    ".....ooooo......",
    ".....oo.oo.oo...",
    "....OO...OO.....",
    "................",
    "................",
    "................",
];

const FENNEC_LEGEND: Legend = &[
    ('f', rgb(0xe8c48a)), // fur
    ('F', rgb(0xf5deb3)), // pale fur
    ('p', rgb(0xf4a6b6)), // inner ear
    ('k', rgb(0x111111)), // eye
    ('n', rgb(0x2b1d14)), // nose
    ('s', rgb(0xdc2626)), // scarf
    ('g', rgb(0x60a5fa)), // goggles
];

#[rustfmt::skip]
const FENNEC: Grid = [
    ".ff..........ff.",
    ".fpf........fpf.",
    ".fppf......fppf.",
    "..fppf....fppf..",
    "...ffffffffff...",
    "...fggffffggf...",
    "...fkFffffFkf...",
    "....fFFnnFFf....",
    ".....fFFFFf.....",
    "....ssssssss....",
    "....fFFFFFFf....",
    "...ff.FFFF.ff...",
    "......FFFF......",
    ".....ff..ff.....",
    "....fff..fff.ff.",
    "...........fff..",
];

const MOLE_LEGEND: Legend = &[
    ('b', rgb(0x4b3b36)), // velvet fur
    ('B', rgb(0x6b5650)), // lit fur
    ('p', rgb(0xf4a6b6)), // nose and digging claws
    ('k', rgb(0x111111)), // tiny eyes
    ('h', rgb(0xd4a017)), // miner's helmet
    ('l', rgb(0xfef08a)), // helmet lamp
];

#[rustfmt::skip]
const MOLE: Grid = [
    ".......ll.......",
    ".....hhllhh.....",
    "....hhhhhhhh....",
    "...bbbbbbbbbb...",
    "...bBkbbbbkBb...",
    "...bBBbppbBBb...",
    "....bbbppbbb....",
    ".....bbbbbb.....",
    "...bbbbbbbbbb...",
    "..pbbBBBBBBbbp..",
    "..ppbBBBBBBbpp..",
    "....bBBBBBBb....",
    "....bbbbbbbb....",
    "....bb....bb....",
    "...ppp....ppp...",
    "................",
];

const BAT_LEGEND: Legend = &[
    ('d', rgb(0x3b2f4a)), // fur
    ('D', rgb(0x5b4a72)), // lit fur
    ('w', rgb(0x7c6a96)), // wing membrane
    ('k', rgb(0xfacc15)), // bright eyes
    ('t', rgb(0xf5f5f4)), // fangs
    ('r', rgb(0xdc2626)), // bow tie
];

#[rustfmt::skip]
const BAT: Grid = [
    "...d........d...",
    "...dd......dd...",
    "...dDd....dDd...",
    "....dddddddd....",
    "....dkDDDDkd....",
    "....dDDttDDd....",
    "d....drrrrd....d",
    "dw..dDDDDDDd..wd",
    "dww.dDDDDDDd.wwd",
    "dwwwdDDDDDDdwwwd",
    ".dwwwdDDDDdwwwd.",
    "..dwwdDDDDdwwd..",
    "...ddd.dd.ddd...",
    ".......dd.......",
    "................",
    "................",
];

const SHREW_LEGEND: Legend = &[
    ('b', rgb(0x8b6b4a)), // fur
    ('l', rgb(0xd6bfa0)), // pale belly
    ('k', rgb(0x111111)), // eyes
    ('n', rgb(0xf4a6b6)), // long nose and feet
    ('s', rgb(0x78350f)), // satchel
    ('e', rgb(0xf5f5f4)), // a letter
];

#[rustfmt::skip]
const SHREW: Grid = [
    "................",
    "................",
    ".....bb..bb.....",
    ".....bbbbbb.....",
    "....bbkbbkbb....",
    "....bbbbbbbb....",
    ".....bbnnbb.....",
    "......bnnb......",
    ".......nn.......",
    "....sbbbbbbs....",
    "...ssllllllbs...",
    "...esllllllb....",
    "....bllllllb....",
    "....bb....bb....",
    "...nnn....nnn...",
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
            ("female hero body", &HERO_FEMALE_BODY, HERO_FEMALE_LEGEND),
            ("female hero front", &HERO_FEMALE_FRONT, HERO_FEMALE_LEGEND),
            ("female hero back", &HERO_FEMALE_BACK, HERO_FEMALE_LEGEND),
            ("female hero back hair", &HERO_FEMALE_BACK_HAIR, HERO_FEMALE_LEGEND),
            ("cloak side", &CLOAK_SIDE, CLOAK_LEGEND),
            ("cloak front", &CLOAK_FRONT, CLOAK_LEGEND),
            ("cloak back", &CLOAK_BACK, CLOAK_LEGEND),
            ("medium helmet front", &HELMET_MEDIUM_FRONT, CHAIN),
            ("medium helmet back", &HELMET_MEDIUM_BACK, CHAIN),
            ("heavy helmet front", &HELMET_HEAVY_FRONT, PLATE),
            ("heavy helmet back", &HELMET_HEAVY_BACK, PLATE),
            ("light armor", &ARMOR_LIGHT, LEATHER),
            ("light armor female", &ARMOR_LIGHT_FEMALE, LEATHER),
            ("medium armor", &ARMOR_MEDIUM, CHAIN),
            ("medium armor female", &ARMOR_MEDIUM_FEMALE, CHAIN),
            ("heavy armor", &ARMOR_HEAVY, PLATE),
            ("heavy armor female", &ARMOR_HEAVY_FEMALE, PLATE),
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
            ("marsh leech", &MARSH_LEECH, LEECH_LEGEND),
            ("bog wraith", &BOG_WRAITH, WRAITH_LEGEND),
            ("yeti", &YETI, YETI_LEGEND),
            ("ice wyrm", &ICE_WYRM, WYRM_LEGEND),
            ("fire imp", &FIRE_IMP, IMP_LEGEND),
            ("salamander", &SALAMANDER, SALAMANDER_LEGEND),
            ("badger", &BADGER, BADGER_LEGEND),
            ("hare", &HARE, HARE_LEGEND),
            ("owl", &OWL, OWL_LEGEND),
            ("toad", &TOAD, TOAD_LEGEND),
            ("frog", &FROG, FROG_LEGEND),
            ("turtle", &TURTLE, TURTLE_LEGEND),
            ("hedgehog", &HEDGEHOG, HEDGEHOG_LEGEND),
            ("porcupine", &PORCUPINE, PORCUPINE_LEGEND),
            ("ermine", &ERMINE, ERMINE_LEGEND),
            ("reefclaw", &REEFCLAW, REEFCLAW_LEGEND),
            ("siren", &SIREN, SIREN_LEGEND),
            ("otter", &OTTER, OTTER_LEGEND),
            ("gull", &GULL, GULL_LEGEND),
            ("pelican", &PELICAN, PELICAN_LEGEND),
            ("dune scorpion", &DUNE_SCORPION, SCORPION_LEGEND),
            ("sandworm", &SANDWORM, SANDWORM_LEGEND),
            ("chameleon", &CHAMELEON, CHAMELEON_LEGEND),
            ("gecko", &GECKO, GECKO_LEGEND),
            ("fennec", &FENNEC, FENNEC_LEGEND),
            ("mole", &MOLE, MOLE_LEGEND),
            ("bat", &BAT, BAT_LEGEND),
            ("shrew", &SHREW, SHREW_LEGEND),
            ("eagle", &EAGLE, EAGLE_LEGEND),
            ("falcon", &FALCON, FALCON_LEGEND),
            ("snowy owl", &OWL, SNOWY_OWL_LEGEND),
            ("crown", &CROWN, CROWN_LEGEND),
            ("starspawn", &STARSPAWN, STARSPAWN_LEGEND),
            ("sporeling", &SPORELING, SPORELING_LEGEND),
            ("harpy", &HARPY, HARPY_LEGEND),
            ("brass sentinel", &SENTINEL, SENTINEL_LEGEND),
            ("gearwasp", &GEARWASP, GEARWASP_LEGEND),
            ("wisp", &WISP, WISP_LEGEND),
            ("doppelganger", &DOPPELGANGER, DOPPELGANGER_LEGEND),
            ("thunderbird", &THUNDERBIRD, THUNDERBIRD_LEGEND),
            ("mycelid shaman", &MYCELID, MYCELID_LEGEND),
            ("crater golem", &CRATER_GOLEM, GOLEM_LEGEND),
            ("heart", &HEART, HEART_LEGEND),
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
        for gender in Gender::ALL {
            let hero = Hero::with_gender(gender, &mut rand::rng());
            let sprites = Dir::ALL.map(|dir| hero_facing(&hero, dir));
            for (i, a) in sprites.iter().enumerate() {
                for b in &sprites[i + 1..] {
                    assert_ne!(a, b);
                }
            }
            assert_eq!(hero_facing(&hero, Dir::Left), hero_facing(&hero, Dir::Right).flipped());
            assert_eq!(hero_facing(&hero, Dir::Right), self::hero(&hero));
        }
        for dir in Dir::ALL {
            assert_ne!(hero_preview(Gender::Male, dir), hero_preview(Gender::Female, dir));
        }
    }

    #[test]
    fn mini_bosses_wear_crowns() {
        let wolf = monster("Dire Wolf").unwrap();
        let alpha = boss("Dire Wolf").unwrap();
        assert_ne!(wolf, alpha);
        assert_eq!(boss(crate::monster::HEART), monster(crate::monster::HEART), "the Heart needs no crown");
    }

    #[test]
    fn every_monster_has_a_sprite() {
        for name in crate::monster::names() {
            assert!(monster(name).is_some(), "no sprite for {name}");
        }
    }

    #[test]
    fn outlines_hug_cardinal_edges_only() {
        let mut sprite = Sprite::blank();
        sprite.pixels[0][0] = Some(Color::WHITE);
        // All four cardinal neighbors (including -1 outside the 16x16 grid) get an outline.
        for (x, y) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            assert!(sprite.is_outline(x, y), "expected outline at ({x}, {y})");
        }
        // The pixel itself and diagonal corners do not.
        for (x, y) in [(0, 0), (-1, -1), (1, 1), (-1, 1), (1, -1)] {
            assert!(!sprite.is_outline(x, y), "unexpected outline at ({x}, {y})");
        }
    }

    #[test]
    fn rare_armor_adds_a_flowing_cloak_and_walk_poses_alternate() {
        let mut rng = rand::rng();
        let mut hero = Hero::new(&mut rng);
        let common_sprite = hero_facing(&hero, Dir::Right);
        if let Some(armor) = hero.armor.as_mut() {
            armor.rarity = Rarity::Rare;
        }
        let rare_sprite = hero_facing(&hero, Dir::Right);
        assert_ne!(common_sprite, rare_sprite, "Rare armor should add a cloak layer");

        let left_step = rare_sprite.walk_pose(true);
        let right_step = rare_sprite.walk_pose(false);
        assert_ne!(left_step, right_step);
        assert_ne!(left_step, rare_sprite);
        assert_ne!(rare_sprite.attack_pose(true), rare_sprite);
    }
}
