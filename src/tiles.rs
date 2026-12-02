//! Overworld tile art, the map widget, the minimap and the world map.
//!
//! Ground tiles are a base color plus scattered details (grass blades, pebbles, waves) placed by
//! hashing the tile's map position, so every tile looks a little different but never changes.
//! Trees, mountains, the well, the Waking Door and waystones are hand-drawn grids, like the battle sprites.

use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

use crate::png;
use crate::sprites::{self, rgb, Grid, Legend, Sprite, Surface, SIZE, TRANSPARENT};
use crate::world::{Pos, Tile, World, Zone, ZoneMap, VIEW_COLS, VIEW_ROWS};
/// Screen pixels per tile pixel.
pub const TILE_SCALE: f32 = 3.0;

/// A snapshot of the part of the world around the hero, ready to draw.
pub struct MapView {
    map: &'static ZoneMap,
    /// Map position of the top-left tile shown.
    corner: Pos,
    hero: (Pos, Sprite),
    /// Monsters and villagers.
    others: Vec<(Pos, Sprite)>,
}

impl MapView {
    pub fn new(world: &World, hero: Sprite) -> Self {
        let corner = world.map().view_corner(world.hero);
        let monsters = world.roamers.iter().filter_map(|m| Some((m.pos, sprites::monster(&m.monster.name)?)));
        let villagers = world.npcs.iter().filter(|npc| npc.zone == world.zone).map(|npc| (npc.pos, sprites::villager(npc.villager)));
        MapView { map: world.map(), corner, hero: (world.hero, hero), others: monsters.chain(villagers).collect() }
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
                draw_tile(&mut frame, self.map, pos, self.screen(pos), TILE_SCALE);
            }
        }
        for (pos, sprite) in self.others.iter().chain([&self.hero]) {
            sprite.draw(&mut frame, self.screen(*pos), TILE_SCALE);
        }
        vec![frame.into_geometry()]
    }
}

// ============================================================================
// Minimap and world map
// ============================================================================

/// Screen pixels per tile on the minimap.
const MINIMAP_TILE: f32 = 4.0;
/// Screen pixels per tile on the world map.
const WORLD_MAP_TILE: f32 = 7.0;
/// Room around the world map, and above each zone for its name.
const WORLD_MAP_MARGIN: f32 = 12.0;
const WORLD_MAP_LABEL: f32 = 16.0;
const UNEXPLORED: Color = rgb(0x0b0a09);
const WORLD_MAP_BACKGROUND: Color = rgb(0x1b1814);
const GLOW: Color = rgb(0x67e8f9);

/// The hero's zone in miniature, showing only the tiles they've seen, with a box around what's on screen.
pub struct Minimap {
    map: &'static ZoneMap,
    explored: Vec<bool>,
    corner: Pos,
    hero: Pos,
}

impl Minimap {
    pub fn new(world: &World) -> Self {
        let map = world.map();
        Minimap { map, explored: world.explored(world.zone).to_vec(), corner: map.view_corner(world.hero), hero: world.hero }
    }

    pub fn view<'a, Message: 'a>(self) -> Element<'a, Message> {
        let (width, height) = (self.map.width as f32 * MINIMAP_TILE, self.map.height as f32 * MINIMAP_TILE);
        Canvas::new(self).width(Length::Fixed(width)).height(Length::Fixed(height)).into()
    }
}

impl<Message> canvas::Program<Message> for Minimap {
    type State = ();

    fn draw(&self, _state: &(), renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let t = MINIMAP_TILE;
        let at = |pos: Pos| Point::new(pos.x as f32 * t, pos.y as f32 * t);
        for pos in self.map.positions() {
            let color = if self.explored[self.map.index(pos)] { map_color(self.map.tile(pos)) } else { UNEXPLORED };
            frame.fill_rectangle(at(pos), Size::new(t, t), color);
        }
        let view = Size::new(VIEW_COLS as f32 * t, VIEW_ROWS as f32 * t);
        let corner = at(self.corner);
        frame.stroke_rectangle(Point::new(corner.x + 0.5, corner.y + 0.5), Size::new(view.width - 1.0, view.height - 1.0), canvas::Stroke::default().with_color(Color { a: 0.6, ..Color::WHITE }).with_width(1.0));
        hero_marker(&mut frame, at(self.hero), t);
        vec![frame.into_geometry()]
    }
}

/// All of Eldmere that the hero knows about: the tiles they've seen in every zone they've been to,
/// an outline with a "?" for zones they've only seen the road into, the roads between zones, lit
/// waystones, and where the hero is.
pub struct WorldMap {
    /// By [`Zone::index`].
    explored: Vec<Vec<bool>>,
    lit: Vec<bool>,
    zone: Zone,
    hero: Pos,
}

impl WorldMap {
    pub fn new(world: &World) -> Self {
        WorldMap {
            explored: Zone::ALL.iter().map(|&zone| world.explored(zone).to_vec()).collect(),
            lit: Zone::ALL.iter().map(|&zone| world.is_lit(zone)).collect(),
            zone: world.zone,
            hero: world.hero,
        }
    }

    pub fn view<'a, Message: 'a>(self) -> Element<'a, Message> {
        let (cols, rows) = Zone::world_size();
        let width = cols as f32 * WORLD_MAP_TILE + 2.0 * WORLD_MAP_MARGIN;
        let height = rows as f32 * WORLD_MAP_TILE + 2.0 * WORLD_MAP_MARGIN + WORLD_MAP_LABEL;
        Canvas::new(self).width(Length::Fixed(width)).height(Length::Fixed(height)).into()
    }

    fn seen(&self, zone: Zone, pos: Pos) -> bool {
        self.explored[zone.index()][zone.map().index(pos)]
    }

    fn visited(&self, zone: Zone) -> bool {
        self.explored[zone.index()].contains(&true)
    }

    /// Whether the hero has been to `zone`, or seen a road leading into it.
    fn known(&self, zone: Zone) -> bool {
        self.visited(zone) || Zone::ALL.iter().any(|&from| from.exits().iter().any(|exit| exit.to == zone && self.seen(from, exit.from)))
    }

    /// Top-left corner of a zone's tile on screen.
    fn at(zone: Zone, pos: Pos) -> Point {
        let origin = zone.origin();
        Point::new(
            WORLD_MAP_MARGIN + (origin.x + pos.x) as f32 * WORLD_MAP_TILE,
            WORLD_MAP_MARGIN + WORLD_MAP_LABEL + (origin.y + pos.y) as f32 * WORLD_MAP_TILE,
        )
    }

    fn center(zone: Zone, pos: Pos) -> Point {
        let corner = WorldMap::at(zone, pos);
        Point::new(corner.x + WORLD_MAP_TILE / 2.0, corner.y + WORLD_MAP_TILE / 2.0)
    }
}

impl<Message> canvas::Program<Message> for WorldMap {
    type State = ();

    fn draw(&self, _state: &(), renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let t = WORLD_MAP_TILE;
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), WORLD_MAP_BACKGROUND);

        // Roads between zones, once the hero has seen where they leave.
        let road = canvas::Stroke { line_dash: canvas::LineDash { segments: &[5.0, 4.0], offset: 0 }, ..canvas::Stroke::default().with_color(map_color(Tile::Road)).with_width(2.0) };
        for zone in Zone::ALL {
            for exit in zone.exits().iter().filter(|exit| self.seen(zone, exit.from)) {
                frame.stroke(&canvas::Path::line(WorldMap::center(zone, exit.from), WorldMap::center(exit.to, exit.arrive)), road);
            }
        }

        let label = |content: &str, position: Point, color: Color| canvas::Text {
            content: content.to_string(),
            position,
            color,
            size: 13.0.into(),
            align_y: iced::alignment::Vertical::Bottom,
            ..canvas::Text::default()
        };
        for zone in Zone::ALL {
            let map = zone.map();
            let corner = WorldMap::at(zone, Pos { x: 0, y: 0 });
            let size = Size::new(map.width as f32 * t, map.height as f32 * t);
            let name_at = Point::new(corner.x, corner.y - 3.0);
            if self.visited(zone) {
                for pos in map.positions().filter(|&pos| self.seen(zone, pos)) {
                    frame.fill_rectangle(WorldMap::at(zone, pos), Size::new(t, t), map_color(map.tile(pos)));
                }
                frame.fill_text(label(zone.name(), name_at, rgb(0xfde68a)));
            } else if self.known(zone) {
                let outline = canvas::Stroke { line_dash: canvas::LineDash { segments: &[6.0, 5.0], offset: 0 }, ..canvas::Stroke::default().with_color(rgb(0x6b665e)).with_width(2.0) };
                frame.stroke_rectangle(Point::new(corner.x + 1.0, corner.y + 1.0), Size::new(size.width - 2.0, size.height - 2.0), outline);
                frame.fill_text(label("???", name_at, rgb(0x8a847a)));
                frame.fill_text(canvas::Text {
                    content: "?".to_string(),
                    position: Point::new(corner.x + size.width / 2.0, corner.y + size.height / 2.0),
                    color: rgb(0x6b665e),
                    size: 40.0.into(),
                    align_x: iced::widget::text::Alignment::Center,
                    align_y: iced::alignment::Vertical::Center,
                    ..canvas::Text::default()
                });
            }
            if self.lit[zone.index()] {
                let stone = WorldMap::center(zone, zone.waystone());
                frame.fill(&canvas::Path::circle(stone, t * 1.4), Color { a: 0.3, ..GLOW });
                frame.fill(&canvas::Path::circle(stone, t * 0.7), GLOW);
            }
        }

        hero_marker(&mut frame, WorldMap::at(self.zone, self.hero), t);
        vec![frame.into_geometry()]
    }
}

/// A red square with a white border, one tile big.
fn hero_marker(frame: &mut Frame, at: Point, tile: f32) {
    frame.fill_rectangle(Point::new(at.x - 1.5, at.y - 1.5), Size::new(tile + 3.0, tile + 3.0), Color::WHITE);
    frame.fill_rectangle(at, Size::new(tile, tile), rgb(0xef4444));
}

/// One tile's color on the minimap and world map.
fn map_color(tile: Tile) -> Color {
    rgb(match tile {
        Tile::Grass | Tile::Lawn => 0x5b9a35,
        Tile::Flowers | Tile::FlowerBed => 0x6aa83f,
        Tile::Forest => 0x2f5d22,
        Tile::Tree => 0x24521a,
        Tile::Ruins => 0x8a8580,
        Tile::Cave => 0x3a2e28,
        Tile::Road => 0xb89462,
        Tile::Bridge => 0x9a6a3a,
        Tile::Cobbles | Tile::Well => 0x8f877b,
        Tile::InnDoor | Tile::ShopDoor | Tile::CottageDoor | Tile::HouseWall => 0xe8dcc0,
        Tile::Roof => 0xa0402e,
        Tile::Fence => 0x8b5a2b,
        Tile::WakingDoor => 0xa78bfa,
        Tile::Waystone => 0x67e8f9,
        Tile::Water => 0x2d6cc0,
        Tile::Mountain => 0x6f6a64,
        Tile::Wall => 0x4a4641,
    })
}

// ============================================================================
// Exporting the whole map
// ============================================================================

/// Pixels in memory, for saving to a file.
struct Image {
    width: usize,
    height: usize,
    rgb: Vec<u8>,
}

impl Surface for Image {
    fn fill(&mut self, at: Point, size: Size, color: Color) {
        let [r, g, b, _] = color.into_rgba8();
        let (x0, y0) = (at.x.round().max(0.0) as usize, at.y.round().max(0.0) as usize);
        let x1 = ((at.x + size.width).round() as usize).min(self.width);
        let y1 = ((at.y + size.height).round() as usize).min(self.height);
        for y in y0..y1 {
            for x in x0..x1 {
                let i = (y * self.width + x) * 3;
                self.rgb[i..i + 3].copy_from_slice(&[r, g, b]);
            }
        }
    }
}

/// Saves a picture of the entire world as a PNG: every zone, laid out as on the world map, with
/// the hero and everyone in their zone. `scale` is image pixels per tile pixel.
pub fn export_png(world: &World, hero: Sprite, path: &std::path::Path, scale: usize) -> std::io::Result<()> {
    let tile = SIZE * scale;
    let (cols, rows) = Zone::world_size();
    let (width, height) = (cols as usize * tile, rows as usize * tile);
    let mut image = Image { width, height, rgb: [0x1b, 0x18, 0x14].repeat(width * height) };
    let px = scale as f32;
    let at = |zone: Zone, pos: Pos| {
        let origin = zone.origin();
        Point::new(((origin.x + pos.x) as usize * tile) as f32, ((origin.y + pos.y) as usize * tile) as f32)
    };
    for zone in Zone::ALL {
        let map = zone.map();
        for pos in map.positions() {
            draw_tile(&mut image, map, pos, at(zone, pos), px);
        }
    }
    let view = MapView::new(world, hero);
    for (pos, sprite) in view.others.iter().chain([&view.hero]) {
        sprite.draw(&mut image, at(world.zone, *pos), px);
    }
    std::fs::write(path, png::encode_rgb(width, height, &image.rgb))
}

// ============================================================================
// Painting
// ============================================================================

/// Draws into one tile's 16x16 square.
struct Painter<'a> {
    surface: &'a mut dyn Surface,
    map: &'static ZoneMap,
    origin: Point,
    px: f32,
    pos: Pos,
}

impl Painter<'_> {
    fn rect(&mut self, x: u32, y: u32, w: u32, h: u32, color: Color) {
        let at = Point::new(self.origin.x + x as f32 * self.px, self.origin.y + y as f32 * self.px);
        self.surface.fill(at, Size::new(w as f32 * self.px, h as f32 * self.px), color);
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

fn draw_tile(surface: &mut dyn Surface, map: &'static ZoneMap, pos: Pos, origin: Point, px: f32) {
    let mut p = Painter { surface, map, origin, px, pos };
    match map.tile(pos) {
        Tile::Grass | Tile::Lawn => grass(&mut p),
        Tile::Flowers | Tile::FlowerBed => {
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
        Tile::Cobbles => cobbles(&mut p),
        Tile::Fence => {
            grass(&mut p);
            let (rail, post) = (rgb(0x8b5a2b), rgb(0x6b4423));
            let fence = |dx, dy| neighbor(map, pos, dx, dy) == Tile::Fence;
            if fence(-1, 0) || fence(1, 0) {
                p.rect(0, 6, 16, 1, rail);
                p.rect(0, 10, 16, 1, rail);
            }
            if fence(0, -1) || fence(0, 1) {
                p.rect(6, 0, 1, 16, rail);
                p.rect(10, 0, 1, 16, rail);
            }
            p.rect(6, 5, 5, 7, post);
        }
        Tile::Roof => {
            let (tile, shade, edge) = (rgb(0xa0402e), rgb(0x7f3022), rgb(0x5e2318));
            p.fill(tile);
            for (i, y) in (0..16).step_by(3).enumerate() {
                p.rect(0, y + 2, 16, 1, shade);
                for x in ((if i % 2 == 0 { 2 } else { 6 })..16).step_by(8) {
                    p.rect(x, y, 1, 2, shade);
                }
            }
            if neighbor(map, pos, 0, -1) != Tile::Roof {
                p.rect(0, 0, 16, 2, rgb(0xc0583f));
            }
            if neighbor(map, pos, -1, 0) != Tile::Roof {
                p.rect(0, 0, 1, 16, edge);
            }
            if neighbor(map, pos, 1, 0) != Tile::Roof {
                p.rect(15, 0, 1, 16, edge);
            }
            p.rect(0, 15, 16, 1, edge);
        }
        Tile::HouseWall => {
            house_wall(&mut p);
            // A warmly lit window.
            let beam = rgb(0x5c3a1e);
            p.rect(4, 4, 8, 7, beam);
            p.rect(5, 5, 6, 5, rgb(0xfde68a));
            p.rect(5, 7, 6, 1, beam);
            p.rect(7, 5, 1, 5, beam);
        }
        Tile::InnDoor | Tile::ShopDoor | Tile::CottageDoor => {
            house_wall(&mut p);
            p.rect(5, 3, 6, 1, rgb(0x5c3a1e));
            p.rect(4, 4, 8, 12, rgb(0x6b4423));
            p.rect(6, 4, 1, 12, rgb(0x5c3a1e));
            p.rect(9, 4, 1, 12, rgb(0x5c3a1e));
            p.rect(10, 10, 1, 1, rgb(0xfacc15));
            match map.tile(pos) {
                // A lantern by the inn door.
                Tile::InnDoor => {
                    p.rect(1, 4, 2, 1, rgb(0x3f3b37));
                    p.rect(1, 5, 2, 3, rgb(0xfacc15));
                }
                // A hanging sign with a coin on it.
                Tile::ShopDoor => {
                    p.rect(12, 1, 4, 4, rgb(0xb45309));
                    p.rect(13, 2, 2, 2, rgb(0xfacc15));
                }
                _ => {}
            }
        }
        Tile::Well => {
            cobbles(&mut p);
            p.grid(&WELL, WELL_LEGEND);
        }
        Tile::Waystone => {
            cobbles(&mut p);
            p.grid(&WAYSTONE, WAYSTONE_LEGEND);
        }
        Tile::WakingDoor => {
            cobbles(&mut p);
            p.grid(&WAKING_DOOR, WAKING_DOOR_LEGEND);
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
            if [(0, -1), (0, 1), (-1, 0), (1, 0)].into_iter().any(|(dx, dy)| neighbor(map, pos, dx, dy) == Tile::Forest) {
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
    }
}

fn neighbor(map: &ZoneMap, pos: Pos, dx: i32, dy: i32) -> Tile {
    map.tile(Pos { x: pos.x + dx, y: pos.y + dy })
}

fn cobbles(p: &mut Painter) {
    p.fill(rgb(0x8f877b));
    p.scatter(30, 7, 3, 2, rgb(0xa39b8f));
    p.scatter(31, 4, 1, 1, rgb(0x716a5f));
}

/// Timber-framed plaster, with beams along the edges of the building.
fn house_wall(p: &mut Painter) {
    let beam = rgb(0x5c3a1e);
    p.fill(rgb(0xe8dcc0));
    p.rect(0, 0, 16, 1, beam);
    p.rect(0, 14, 16, 2, rgb(0x78716c));
    let is_wall = |t: Tile| matches!(t, Tile::HouseWall | Tile::InnDoor | Tile::ShopDoor | Tile::CottageDoor);
    if !is_wall(neighbor(p.map, p.pos, -1, 0)) {
        p.rect(0, 0, 2, 14, beam);
    }
    if !is_wall(neighbor(p.map, p.pos, 1, 0)) {
        p.rect(14, 0, 2, 14, beam);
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

const WELL_LEGEND: Legend = &[
    ('r', rgb(0xa0402e)), // little roof
    ('t', rgb(0x6b4423)), // posts
    ('y', rgb(0xd6c7a1)), // rope
    ('k', rgb(0x5c3a1e)), // bucket
    ('s', rgb(0x9ca3af)), // stone
    ('S', rgb(0x6b7280)), // dark stone
    ('b', rgb(0x1e3a8a)), // water
];

#[rustfmt::skip]
const WELL: Grid = [
    "................",
    "...rrrrrrrrrr...",
    "..rrrrrrrrrrrr..",
    "...t...y....t...",
    "...t...y....t...",
    "...t...k....t...",
    "...t...k....t...",
    "...t........t...",
    "..SsSsSsSsSsSS..",
    "..sSsSsSsSsSss..",
    "..Sbbbbbbbbbbs..",
    "..sSsSsSsSsSsS..",
    "..SsSsSsSsSsSs..",
    "..sSsSsSsSsSsS..",
    "................",
    "................",
];

const WAKING_DOOR_LEGEND: Legend = &[
    ('s', rgb(0x9ca3af)), // stone
    ('S', rgb(0x6b7280)), // dark stone
    ('m', rgb(0x6b7f45)), // moss
    ('r', rgb(0x67e8f9)), // glowing rune
    ('v', rgb(0xc4b5fd)), // shimmer
    ('V', rgb(0xa78bfa)), // brighter shimmer
];

#[rustfmt::skip]
const WAKING_DOOR: Grid = [
    "....SSSSSSSS....",
    "...SssssssssS...",
    "..SssSSSSSSssS..",
    "..SsSvvvvvvSsS..",
    "..SsSvVvvvvSsS..",
    "..SrSvvvVvvSrS..",
    "..SsSvvvvvvSsS..",
    "..SsSvVvvvvSsS..",
    "..SsSvvvvVvSsS..",
    "..SmSvvvvvvSsS..",
    "..SsSvvVvvvSmS..",
    "..SsSvvvvvvSsS..",
    "..SsSvvvvvvSsS..",
    ".SSsSvvvvvvSsSS.",
    ".SSSS......SSSS.",
    "................",
];

const WAYSTONE_LEGEND: Legend = &[
    ('S', rgb(0x4b5563)), // dark stone
    ('s', rgb(0x9ca3af)), // stone
    ('l', rgb(0xc7ccd3)), // lit stone
    ('r', rgb(0x67e8f9)), // glowing rune
    ('v', rgb(0xa5f3fc)), // glow
    ('m', rgb(0x6b7f45)), // moss
    ('k', rgb(0x57524c)), // shadow
];

#[rustfmt::skip]
const WAYSTONE: Grid = [
    "......v..v......",
    ".......SS.......",
    "......SlsS......",
    ".....SlssSS.....",
    ".....SlrrsS.....",
    ".....SsrssS.....",
    ".....SlrrsS.....",
    ".....SssrsS.....",
    ".....SlrrsS.....",
    ".....SlsssS.....",
    ".....SlsmsS.....",
    ".....SlssmS.....",
    "....SSlsssSS....",
    "...kSSSSSSSSk...",
    "...kkkkkkkkkk...",
    "................",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_grids_are_16_by_16_and_fully_colored() {
        for (grid, legend) in [(&OAK, TREE_LEGEND), (&PINE, TREE_LEGEND), (&MOUNTAIN, MOUNTAIN_LEGEND), (&WELL, WELL_LEGEND), (&WAKING_DOOR, WAKING_DOOR_LEGEND), (&WAYSTONE, WAYSTONE_LEGEND)] {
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
        for zone in Zone::ALL {
            let map = zone.map();
            for hero in [Pos { x: 1, y: 1 }, Pos { x: map.width - 2, y: map.height - 2 }] {
                let corner = map.view_corner(hero);
                assert!(corner.x >= 0 && corner.x + VIEW_COLS <= map.width, "{}", zone.name());
                assert!(corner.y >= 0 && corner.y + VIEW_ROWS <= map.height, "{}", zone.name());
            }
        }
    }
}
