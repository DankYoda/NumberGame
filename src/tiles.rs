//! Overworld tile art, the map widget, the minimap and the world map.
//!
//! Ground tiles are a base color plus scattered details (grass blades, pebbles, waves) placed by
//! hashing the tile's map position, so every tile looks a little different but never changes.
//! Trees, mountains, the well, the Waking Door and waystones are hand-drawn grids, like the battle sprites.

use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Path};
use iced::widget::container;
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

use crate::hero::Blessing;
use crate::monster::Quirk;
use crate::png;
use crate::sprites::{self, rgb, Grid, Legend, Sprite, Surface, SIZE, TRANSPARENT};
use crate::walk::Glide;
use crate::world::{light_level, Dir, Pos, RoamerMood, Tile, World, Zone, ZoneMap, SEEN_LIGHT};
/// Minimum screen pixels per tile pixel. Larger windows step up in whole pixels so the camera
/// stays cozy and never reveals an entire zone at once.
pub const TILE_SCALE: f32 = 3.0;
/// Maximum tiles the camera will show across and down before stepping up the integer tile scale.
/// Chosen so the default 960×860 window stays at [`TILE_SCALE`] (3×) while larger/maximized
/// windows step up gently instead of zooming out over an entire zone.
const MAX_VIEW_COLS: f32 = 24.0;
const MAX_VIEW_ROWS: f32 = 18.0;

/// The prevailing look of a zone, used so borders, trees, mountains and waystones blend in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Biome {
    Meadow,
    Forest,
    Ruins,
    Cavern,
    Marsh,
    Snow,
    Ash,
    Coast,
    Desert,
    Crater,
    Fungal,
    Mesa,
    Fey,
    Machine,
}

impl Biome {
    fn of(map: &ZoneMap) -> Self {
        let mut forest = false;
        let mut ruins = false;
        for pos in map.positions() {
            match map.tile(pos) {
                Tile::Cave => return Biome::Cavern,
                Tile::Marsh | Tile::Bog => return Biome::Marsh,
                Tile::Snow | Tile::Ice => return Biome::Snow,
                Tile::Ash | Tile::Lava => return Biome::Ash,
                Tile::Sand | Tile::Shallows => return Biome::Coast,
                Tile::Dune | Tile::Quicksand | Tile::Mirage => return Biome::Desert,
                Tile::Starstone => return Biome::Crater,
                Tile::Mycelium | Tile::Glowcap => return Biome::Fungal,
                Tile::Redrock => return Biome::Mesa,
                Tile::Feygrass | Tile::Mirror => return Biome::Fey,
                Tile::Metal | Tile::Plate => return Biome::Machine,
                Tile::Forest => forest = true,
                Tile::Ruins => ruins = true,
                _ => {}
            }
        }
        if forest {
            Biome::Forest
        } else if ruins {
            Biome::Ruins
        } else {
            Biome::Meadow
        }
    }
}

/// One animated actor (monster, boss, or villager) ready to draw on the overworld.
struct MapActor {
    at: Glide,
    sprite: Sprite,
    mood: RoamerMood,
    elite: bool,
    ethereal: bool,
    footed: bool,
    phase: f32,
}

/// A snapshot of the part of the world around the hero, ready to draw.
pub struct MapView {
    map: &'static ZoneMap,
    biome: Biome,
    /// The tide is in, so tide flats are drawn as sea.
    high_tide: bool,
    /// A pressure plate has swapped the gates, open for shut.
    gates_swapped: bool,
    /// Whether this zone's waystone is lit (for animated runes and light halo).
    waystone_lit: bool,
    /// Mirages the hero has seen through, drawn as plain sand.
    vanished: Vec<Pos>,
    hero: (Glide, Sprite),
    hero_facing: Dir,
    hero_sprinting: bool,
    /// Continuous animation clock (seconds) driving water, lava, weather, glows, and breathing.
    elapsed: f32,
    /// Interactive world props (treasure chests and shrines) with their sprites and optional glow color.
    props: Vec<(Pos, Sprite, Option<Color>)>,
    /// Monsters, zone boss, and villagers.
    others: Vec<MapActor>,
    /// In a dark zone, where the glowcaps are; `None` everywhere that's lit.
    darkness: Option<Vec<Pos>>,
}

impl MapView {
    /// Everyone standing on their tiles (used for static PNG map exports).
    pub fn new(world: &World, hero: Sprite) -> Self {
        let roamers = world.roamers.iter().map(|r| Glide::at(r.pos)).collect();
        MapView::gliding(world, hero, Glide::at(world.hero), false, roamers, 0.0)
    }

    /// Everyone partway through a step: `hero` for the hero, and `roamers` for each of [`World::roamers`] in order.
    /// The camera follows the hero, and `elapsed` drives ambient animations and biome weather.
    pub fn gliding(world: &World, hero_sprite: Sprite, hero: Glide, hero_sprinting: bool, roamers: Vec<Glide>, elapsed: f32) -> Self {
        let map = world.map();
        let chests = world.zone.chests().iter().map(|&pos| {
            let opened = world.chest_opened(pos);
            let glow = (!opened).then_some(rgb(0xfacc15));
            (pos, Sprite::chest(opened), glow)
        });
        let shrines = world.zone.shrines().iter().map(|shrine| {
            let used = world.shrine_used(shrine.pos);
            let glow = (!used).then(|| match shrine.blessing {
                Blessing::Mending => rgb(0x34d399),
                Blessing::Keenness => rgb(0xf97316),
                Blessing::Ward => rgb(0x60a5fa),
                Blessing::Wind => rgb(0x38bdf8),
            });
            (shrine.pos, Sprite::shrine(shrine.blessing, used), glow)
        });
        let monsters = world.roamers.iter().zip(roamers).filter_map(|(m, at)| {
            let mut sprite = sprites::monster(m.monster.species)?;
            if m.facing_left {
                sprite = sprite.flipped();
            }
            Some(MapActor {
                at,
                sprite,
                mood: m.mood,
                elite: m.monster.elite,
                ethereal: m.monster.has(Quirk::Ethereal),
                footed: !matches!(m.monster.species, "Bog Wraith" | "Marsh Leech" | "Ice Wyrm" | "Siren" | "Sandworm" | "Starspawn")
                    && m.monster.species != crate::monster::HEART,
                phase: (m.id as f32 * 1.37) % std::f32::consts::TAU,
            })
        });
        let boss = world.boss_here().and_then(|boss| {
            Some(MapActor {
                at: Glide::at(boss.pos),
                sprite: sprites::boss(boss.species)?,
                mood: RoamerMood::Idle,
                elite: false,
                ethereal: false,
                footed: false,
                phase: 0.7,
            })
        });
        let villagers = world.npcs.iter().filter(|npc| npc.zone == world.zone).map(|npc| MapActor {
            at: Glide::at(npc.pos),
            sprite: sprites::villager(npc.villager),
            mood: RoamerMood::Idle,
            elite: false,
            ethereal: false,
            footed: false,
            phase: ((npc.pos.x * 3 + npc.pos.y * 5) as f32 * 0.7) % std::f32::consts::TAU,
        });
        MapView {
            map,
            biome: Biome::of(map),
            high_tide: world.high_tide(),
            gates_swapped: world.gates_swapped(),
            waystone_lit: world.is_lit(world.zone),
            vanished: world.vanished().to_vec(),
            hero: (hero, hero_sprite),
            hero_facing: world.facing,
            hero_sprinting,
            elapsed,
            props: chests.chain(shrines).collect(),
            others: monsters.chain(boss).chain(villagers).collect(),
            darkness: world.zone.dark().then(|| map.glowcaps()),
        }
    }

    /// Fills the space it's given, scaling tiles in whole pixels so the camera stays cozy on big windows.
    pub fn view<'a, Message: 'a>(self) -> Element<'a, Message> {
        // While the camera glides, the tiles along the edges hang partly outside the view.
        container(Canvas::new(self).width(Length::Fill).height(Length::Fill)).clip(true).into()
    }
}

/// Whole-pixel tile scale for a map view `size` screen pixels across.
///
/// Always at least [`TILE_SCALE`], stepping up in whole pixels (`3, 4, 5, ...`) whenever the
/// window would otherwise show more than [`MAX_VIEW_COLS`] × [`MAX_VIEW_ROWS`] tiles. Staying on
/// whole pixels keeps the 16×16 pixel art razor-sharp with no subpixel seams.
pub fn tile_scale(size: Size) -> f32 {
    let tile = SIZE as f32;
    let need_x = (size.width / (tile * MAX_VIEW_COLS)).ceil();
    let need_y = (size.height / (tile * MAX_VIEW_ROWS)).ceil();
    TILE_SCALE.max(need_x).max(need_y)
}

/// How many tiles fit across and down a map view `size` screen pixels across.
pub fn tiles_in_view(size: Size) -> (f32, f32) {
    let tile = SIZE as f32 * tile_scale(size);
    (size.width / tile, size.height / tile)
}

/// The part of `map` on screen, in fractional tiles, when a view `size` screen pixels across follows the hero at `hero`.
/// See [`ZoneMap::view_corner`].
pub fn visible_tiles(map: &ZoneMap, hero: Glide, size: Size) -> Rectangle {
    let (cols, rows) = tiles_in_view(size);
    let (x, y) = map.view_corner((hero.x, hero.y), (cols, rows));
    Rectangle { x, y, width: cols, height: rows }
}

/// Screen position of a (possibly fractional) map position's top-left corner, snapped to whole
/// screen pixels so tiles never leave hairline gaps between them.
fn screen(camera: (f32, f32), scale: f32, x: f32, y: f32) -> Point {
    let tile = SIZE as f32 * scale;
    Point::new(((x - camera.0) * tile).round(), ((y - camera.1) * tile).round())
}

impl<Message> canvas::Program<Message> for MapView {
    type State = ();

    fn draw(&self, _state: &(), renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), UNEXPLORED);
        let scale = tile_scale(bounds.size());
        let visible = visible_tiles(self.map, self.hero.0, bounds.size());
        let camera = (visible.x, visible.y);
        let tile = SIZE as f32 * scale;
        let (left, top) = (camera.0.floor() as i32, camera.1.floor() as i32);
        let (right, bottom) = ((camera.0 + bounds.width / tile).ceil() as i32, (camera.1 + bounds.height / tile).ceil() as i32);

        // 1. Ground tiles, soft terrain edge blending, and live tile animations.
        for y in top..=bottom {
            for x in left..=right {
                let pos = Pos { x, y };
                if self.map.contains(pos) {
                    let vanished = self.vanished.contains(&pos);
                    let origin = screen(camera, scale, x as f32, y as f32);
                    draw_tile(&mut frame, self.map, self.biome, (self.high_tide, vanished, self.gates_swapped), pos, origin, scale);
                    draw_terrain_blending(&mut frame, self.map, self.high_tide, pos, origin, scale);
                    draw_tile_animation(
                        &mut frame,
                        self.map.tile(pos),
                        pos,
                        origin,
                        scale,
                        self.high_tide,
                        vanished,
                        self.waystone_lit,
                        self.elapsed,
                    );
                }
            }
        }

        // 2. Soft radial light halos cast by lava, lit waystones, lanterns, the Waking Door, chests, and shrines.
        draw_tile_light_halos(&mut frame, self.map, (left, top, right, bottom), camera, scale, self.waystone_lit, self.elapsed);
        for &(pos, _, glow) in &self.props {
            if let Some(color) = glow {
                let origin = screen(camera, scale, pos.x as f32, pos.y as f32);
                let center = Point::new(origin.x + 8.0 * scale, origin.y + 8.0 * scale);
                let pulse = 0.14 + 0.05 * (self.elapsed * 2.6 + (pos.x + pos.y) as f32).sin();
                frame.fill(&Path::circle(center, 11.0 * scale), Color { a: pulse, ..color });
                frame.fill(&Path::circle(center, 6.5 * scale), Color { a: pulse * 1.1, ..color });
            }
        }

        // 3. Y-sorted props, monsters, villagers, and hero so entities layer naturally back-to-front.
        #[derive(Clone, Copy)]
        enum DrawEntry {
            Prop(usize),
            Actor(usize),
            Hero,
        }
        let mut draw_order: Vec<(f32, DrawEntry)> = Vec::with_capacity(self.props.len() + self.others.len() + 1);
        for (i, &(pos, _, _)) in self.props.iter().enumerate() {
            draw_order.push((pos.y as f32, DrawEntry::Prop(i)));
        }
        for (i, actor) in self.others.iter().enumerate() {
            draw_order.push((actor.at.y, DrawEntry::Actor(i)));
        }
        draw_order.push((self.hero.0.y, DrawEntry::Hero));
        draw_order.sort_by(|a, b| a.0.total_cmp(&b.0));

        for (_, entry) in draw_order {
            match entry {
                DrawEntry::Prop(i) => {
                    let (pos, sprite, glow) = self.props[i];
                    let origin = screen(camera, scale, pos.x as f32, pos.y as f32);
                    draw_entity_shadow(&mut frame, origin, scale);
                    if let Some(color) = glow {
                        sprite.draw_outlined(&mut frame, origin, scale, rgb(0x3b2f1e));
                        let twinkle = 0.45 + 0.55 * (self.elapsed * 3.8 + (pos.x * 3 + pos.y) as f32).sin().abs();
                        frame.fill_rectangle(
                            Point::new(origin.x + 12.0 * scale, origin.y + 1.0 * scale),
                            Size::new(2.0 * scale, 2.0 * scale),
                            Color { a: twinkle, ..rgb(0xfef08a) },
                        );
                        frame.fill_rectangle(
                            Point::new(origin.x + 12.5 * scale, origin.y),
                            Size::new(1.0 * scale, 4.0 * scale),
                            Color { a: twinkle * 0.5, ..color },
                        );
                    } else {
                        sprite.draw(&mut frame, origin, scale);
                    }
                }
                DrawEntry::Actor(i) => {
                    let actor = &self.others[i];
                    let origin = screen(camera, scale, actor.at.x, actor.at.y);
                    let lift = entity_lift(actor.at.stride, self.elapsed, actor.phase, actor.ethereal);
                    let draw_at = Point::new(origin.x, (origin.y - lift * scale).round());
                    let stepping = actor.footed && actor.at.stride.is_some_and(|t| (0.12..0.88).contains(&t));
                    let sprite = if stepping { actor.sprite.walk_pose(actor.at.left_foot) } else { actor.sprite };
                    if actor.elite {
                        let center = Point::new(origin.x + 8.0 * scale, origin.y + 9.0 * scale);
                        let pulse = 0.22 + 0.08 * (self.elapsed * 4.0 + actor.phase).sin();
                        frame.fill(&Path::circle(center, 10.5 * scale), Color { a: pulse, ..rgb(0xd946ef) });
                    }
                    draw_entity_shadow(&mut frame, origin, scale);
                    if actor.elite {
                        sprite.draw_outlined(&mut frame, draw_at, scale, rgb(0xe879f9));
                        let orbit = self.elapsed * 3.2 + actor.phase;
                        let sx1 = 8.0 + orbit.cos() * 7.0;
                        let sy1 = 5.0 + orbit.sin() * 3.0;
                        let sx2 = 8.0 - orbit.cos() * 6.5;
                        let sy2 = 9.0 - orbit.sin() * 2.5;
                        let sparkle = rgb(0xfef08a);
                        frame.fill_rectangle(
                            Point::new(draw_at.x + sx1 * scale, draw_at.y + sy1 * scale),
                            Size::new(1.8 * scale, 1.8 * scale),
                            sparkle,
                        );
                        frame.fill_rectangle(
                            Point::new(draw_at.x + sx2 * scale, draw_at.y + sy2 * scale),
                            Size::new(1.4 * scale, 1.4 * scale),
                            rgb(0xf5d0fe),
                        );
                    } else {
                        sprite.draw(&mut frame, draw_at, scale);
                    }
                }
                DrawEntry::Hero => {
                    let (at, sprite) = &self.hero;
                    let origin = screen(camera, scale, at.x, at.y);
                    if self.hero_sprinting {
                        if let Some(t) = at.stride {
                            draw_sprint_dust(&mut frame, origin, self.hero_facing, t, scale);
                        }
                    }
                    let lift = entity_lift(at.stride, self.elapsed, 0.0, false);
                    let stepping = at.stride.is_some_and(|t| (0.12..0.88).contains(&t));
                    let sprite = if stepping { sprite.walk_pose(at.left_foot) } else { *sprite };
                    draw_entity_shadow(&mut frame, origin, scale);
                    sprite.draw(&mut frame, Point::new(origin.x, (origin.y - lift * scale).round()), scale);
                }
            }
        }

        // 3b. In the dark, everything beyond the hero's light and the glowcaps' sinks into black,
        // creatures included.
        let hero_at = (self.hero.0.x, self.hero.0.y);
        if let Some(glowcaps) = &self.darkness {
            for y in top..=bottom {
                for x in left..=right {
                    let pos = Pos { x, y };
                    let light = if self.map.contains(pos) { light_level(glowcaps, pos, hero_at) } else { 0.0 };
                    if light < 1.0 {
                        let origin = screen(camera, scale, x as f32, y as f32);
                        frame.fill_rectangle(origin, Size::new(tile + 1.0, tile + 1.0), Color { a: (1.0 - light) * 0.94, ..rgb(0x05040a) });
                    }
                }
            }
        }
        let in_light = |at: &Glide| match &self.darkness {
            Some(glowcaps) => light_level(glowcaps, Pos { x: at.x.round() as i32, y: at.y.round() as i32 }, hero_at) >= SEEN_LIGHT,
            None => true,
        };

        // 4. Overworld awareness badges (`!` spotted/chasing, `?` searching, cyan `!!` fleeing), but not
        // for creatures hidden in the dark.
        for actor in self.others.iter().filter(|a| a.mood != RoamerMood::Idle && in_light(&a.at)) {
            let origin = screen(camera, scale, actor.at.x, actor.at.y);
            let lift = entity_lift(actor.at.stride, self.elapsed, actor.phase, actor.ethereal);
            draw_mood_badge(&mut frame, Point::new(origin.x, (origin.y - lift * scale).round()), actor.mood, scale);
        }

        // 5. Biome weather particles and subtle atmospheric edge vignette.
        draw_biome_weather(&mut frame, self.biome, camera, bounds.size(), scale, self.elapsed);
        draw_biome_vignette(&mut frame, self.biome, bounds.size());

        vec![frame.into_geometry()]
    }
}

/// Vertical lift in sprite pixels: stride hop while stepping, gentle idle breathing while standing.
fn entity_lift(stride: Option<f32>, elapsed: f32, phase: f32, ethereal: bool) -> f32 {
    if stride.is_some() {
        hop(stride) + if ethereal { 1.0 } else { 0.0 }
    } else if ethereal {
        1.2 + (elapsed * 2.6 + phase).sin() * 0.9
    } else if (elapsed * 2.4 + phase).sin() > 0.35 {
        0.4
    } else {
        0.0
    }
}

/// Soft feathered borders where contrasting natural terrains meet, eliminating hard grid seams.
fn draw_terrain_blending(frame: &mut Frame, map: &'static ZoneMap, high_tide: bool, pos: Pos, origin: Point, px: f32) {
    let eff = |p: Pos| match map.tile(p) {
        Tile::Shallows if high_tide => Tile::Water,
        t => t,
    };
    let tile = eff(pos);
    let mut rect = |x: u32, y: u32, w: u32, h: u32, color: Color| {
        frame.fill_rectangle(
            Point::new(origin.x + x as f32 * px, origin.y + y as f32 * px),
            Size::new(w as f32 * px, h as f32 * px),
            color,
        );
    };
    let check_edges = |pred: &dyn Fn(Tile) -> bool| {
        (
            pos.y > 0 && pred(eff(Pos { x: pos.x, y: pos.y - 1 })),
            pos.y + 1 < map.height && pred(eff(Pos { x: pos.x, y: pos.y + 1 })),
            pos.x > 0 && pred(eff(Pos { x: pos.x - 1, y: pos.y })),
            pos.x + 1 < map.width && pred(eff(Pos { x: pos.x + 1, y: pos.y })),
        )
    };
    match tile {
        Tile::Water => {
            // Soft shoreline foam where water meets land.
            let (n, s, w, e) = check_edges(&|t| !matches!(t, Tile::Water | Tile::Bridge | Tile::StillPool));
            let foam = rgba(0xe0f2fe, 0.42);
            let shallow = rgba(0x60a5fa, 0.25);
            if n {
                rect(0, 0, 16, 1, foam);
                rect(0, 1, 16, 1, shallow);
            }
            if s {
                rect(0, 15, 16, 1, foam);
                rect(0, 14, 16, 1, shallow);
            }
            if w {
                rect(0, 0, 1, 16, foam);
                rect(1, 0, 1, 16, shallow);
            }
            if e {
                rect(15, 0, 1, 16, foam);
                rect(14, 0, 1, 16, shallow);
            }
        }
        Tile::Lava => {
            // Dark cooled basalt crust along lava edges.
            let (n, s, w, e) = check_edges(&|t| t != Tile::Lava);
            let crust = rgba(0x451a03, 0.65);
            let rim = rgba(0x7c2d12, 0.45);
            if n {
                rect(0, 0, 16, 1, crust);
                rect(0, 1, 16, 1, rim);
            }
            if s {
                rect(0, 15, 16, 1, crust);
                rect(0, 14, 16, 1, rim);
            }
            if w {
                rect(0, 0, 1, 16, crust);
                rect(1, 0, 1, 16, rim);
            }
            if e {
                rect(15, 0, 1, 16, crust);
                rect(14, 0, 1, 16, rim);
            }
        }
        Tile::Bog => {
            // Marsh grass fringe softening bog edges.
            let (n, s, w, e) = check_edges(&|t| t == Tile::Marsh);
            let fringe = rgba(0x4f6b3a, 0.55);
            if n {
                rect(0, 0, 16, 2, fringe);
            }
            if s {
                rect(0, 14, 16, 2, fringe);
            }
            if w {
                rect(0, 0, 2, 16, fringe);
            }
            if e {
                rect(14, 0, 2, 16, fringe);
            }
        }
        Tile::Ice => {
            // Frosty snow rim around frozen lakes.
            let (n, s, w, e) = check_edges(&|t| t == Tile::Snow);
            let frost = rgba(0xf1f5f9, 0.58);
            if n {
                rect(0, 0, 16, 2, frost);
            }
            if s {
                rect(0, 14, 16, 2, frost);
            }
            if w {
                rect(0, 0, 2, 16, frost);
            }
            if e {
                rect(14, 0, 2, 16, frost);
            }
        }
        Tile::Quicksand => {
            // Soft desert sand blending into quicksand pits.
            let (n, s, w, e) = check_edges(&|t| t == Tile::Dune);
            let rim = rgba(0xe0b872, 0.52);
            if n {
                rect(0, 0, 16, 2, rim);
            }
            if s {
                rect(0, 14, 16, 2, rim);
            }
            if w {
                rect(0, 0, 2, 16, rim);
            }
            if e {
                rect(14, 0, 2, 16, rim);
            }
        }
        Tile::Forest => {
            // Soft sunlit grass overhang where forest meets meadow.
            let (n, s, w, e) = check_edges(&|t| matches!(t, Tile::Grass | Tile::Flowers));
            let rim = rgba(0x4a8229, 0.45);
            if n {
                rect(0, 0, 16, 2, rim);
            }
            if s {
                rect(0, 14, 16, 2, rim);
            }
            if w {
                rect(0, 0, 2, 16, rim);
            }
            if e {
                rect(14, 0, 2, 16, rim);
            }
        }
        _ => {}
    }
}

/// Live animated accents drawn over water, lava, waystones, mirages, quicksand, starstone, and doors.
#[allow(clippy::too_many_arguments)]
fn draw_tile_animation(
    frame: &mut Frame,
    tile: Tile,
    pos: Pos,
    origin: Point,
    px: f32,
    high_tide: bool,
    vanished: bool,
    waystone_lit: bool,
    t: f32,
) {
    let phase = (hash(pos, 711) % 628) as f32 * 0.01;
    let mut rect = |x: f32, y: f32, w: f32, h: f32, color: Color| {
        frame.fill_rectangle(Point::new(origin.x + x * px, origin.y + y * px), Size::new(w * px, h * px), color);
    };
    match tile {
        Tile::Water | Tile::Shallows if tile == Tile::Water || high_tide => {
            let drift = ((t * 2.2 + phase).sin() * 2.5).round();
            let glint = 0.25 + 0.35 * (t * 2.8 + phase * 1.7).sin().max(0.0);
            rect((3.0 + drift).clamp(1.0, 11.0), 4.0, 4.0, 1.0, rgba(0xbae6fd, glint));
            rect((8.0 - drift).clamp(1.0, 11.0), 11.0, 3.0, 1.0, rgba(0xe0f2fe, glint * 0.9));
        }
        Tile::Lava => {
            let pulse = 0.35 + 0.45 * (t * 2.4 + phase).sin().abs();
            let bx = 3.0 + ((hash(pos, 720) % 9) as f32);
            let by = 3.0 + ((hash(pos, 721) % 9) as f32);
            rect(bx, by, 3.0, 2.0, rgba(0xfef08a, pulse));
            let pop = (t * 1.6 + phase) % 1.0;
            if pop < 0.35 {
                let px2 = 2.0 + ((hash(pos, 722) % 11) as f32);
                let py2 = 2.0 + ((hash(pos, 723) % 11) as f32);
                rect(px2, py2, 2.0, 2.0, rgba(0xffffff, 0.7 * (1.0 - pop / 0.35)));
            }
        }
        Tile::Waystone if waystone_lit => {
            let pulse = 0.45 + 0.5 * (t * 3.0).sin().abs();
            rect(6.0, 5.0, 4.0, 1.0, rgba(0xcffafe, pulse));
            rect(7.0, 7.0, 2.0, 3.0, rgba(0x67e8f9, pulse));
            let rise = (t * 4.0) % 6.0;
            rect(5.0 + (t * 2.0).sin() * 2.0, (9.0 - rise).max(1.0), 1.5, 1.5, rgba(0xa5f3fc, 0.8 * (1.0 - rise / 6.0)));
        }
        Tile::Mirage if !vanished => {
            // Subtle heat-haze shimmer distinguishes a mirage for observant players.
            let shimmer = (t * 5.5 + phase).sin();
            if shimmer > 0.25 {
                rect(4.0 + shimmer * 1.5, 6.0, 8.0, 1.0, rgba(0xfef3c7, 0.35));
                rect(3.0 - shimmer * 1.5, 10.0, 9.0, 1.0, rgba(0x67e8f9, 0.25));
            }
        }
        Tile::Quicksand => {
            let angle = t * 1.4 + phase;
            let sx = 7.5 + angle.cos() * 4.0;
            let sy = 7.5 + angle.sin() * 3.0;
            rect(sx, sy, 2.0, 1.0, rgba(0x6b4c24, 0.45));
        }
        Tile::Starstone => {
            let twinkle = (t * 2.2 + phase * 2.3).sin();
            if twinkle > 0.6 {
                let sx = (hash(pos, 730) % 14) as f32 + 1.0;
                let sy = (hash(pos, 731) % 14) as f32 + 1.0;
                rect(sx, sy, 1.2, 1.2, rgba(0xe9d5ff, (twinkle - 0.6) * 2.0));
            }
        }
        Tile::WakingDoor => {
            let pulse = 0.25 + 0.25 * (t * 2.5).sin().abs();
            rect(5.0, 5.0, 6.0, 8.0, rgba(0xc4b5fd, pulse));
        }
        Tile::InnDoor => {
            let flicker = 0.14 + 0.08 * (t * 6.5 + phase).sin();
            rect(0.0, 3.0, 5.0, 7.0, rgba(0xfde047, flicker));
        }
        Tile::ForgeDoor => {
            let flicker = 0.22 + 0.14 * (t * 7.2 + phase).sin().abs();
            rect(4.0, 11.0, 8.0, 5.0, rgba(0xf97316, flicker));
        }
        _ => {}
    }
}

/// Soft radial light pools cast onto nearby ground by lava, lit waystones, lanterns, and the Waking Door.
fn draw_tile_light_halos(
    frame: &mut Frame,
    map: &'static ZoneMap,
    (left, top, right, bottom): (i32, i32, i32, i32),
    camera: (f32, f32),
    scale: f32,
    waystone_lit: bool,
    t: f32,
) {
    let glow = |frame: &mut Frame, pos: Pos, radius: f32, color: Color, alpha: f32| {
        let origin = screen(camera, scale, pos.x as f32, pos.y as f32);
        let center = Point::new(origin.x + 8.0 * scale, origin.y + 8.0 * scale);
        frame.fill(&Path::circle(center, radius * scale), Color { a: alpha, ..color });
    };
    for y in (top - 1).max(0)..=(bottom + 1).min(map.height - 1) {
        for x in (left - 1).max(0)..=(right + 1).min(map.width - 1) {
            let pos = Pos { x, y };
            match map.tile(pos) {
                Tile::Lava => {
                    let pulse = 0.11 + 0.03 * (t * 2.5 + (x + y) as f32).sin();
                    glow(frame, pos, 16.0, rgb(0xf97316), pulse);
                }
                Tile::Waystone if waystone_lit => {
                    let pulse = 0.16 + 0.05 * (t * 2.8).sin();
                    glow(frame, pos, 20.0, rgb(0x38bdf8), pulse);
                    glow(frame, pos, 11.0, rgb(0xa5f3fc), pulse * 0.9);
                }
                Tile::Glowcap => {
                    let pulse = 0.18 + 0.06 * (t * 1.8 + (x * 3 + y) as f32).sin();
                    glow(frame, pos, 22.0, rgb(0x2dd4bf), pulse);
                    glow(frame, pos, 12.0, rgb(0x99f6e4), pulse * 0.9);
                }
                Tile::WakingDoor => {
                    let pulse = 0.16 + 0.06 * (t * 2.2).sin();
                    glow(frame, pos, 22.0, rgb(0xa78bfa), pulse);
                }
                Tile::InnDoor => {
                    let flicker = 0.12 + 0.04 * (t * 6.0).sin();
                    glow(frame, pos, 16.0, rgb(0xfde047), flicker);
                }
                Tile::ForgeDoor => {
                    let flicker = 0.16 + 0.06 * (t * 7.0).sin().abs();
                    glow(frame, pos, 18.0, rgb(0xf97316), flicker);
                }
                _ => {}
            }
        }
    }
}

/// Drifting biome-specific weather and ambient particles across the visible viewport.
fn draw_biome_weather(frame: &mut Frame, biome: Biome, camera: (f32, f32), bounds: Size, scale: f32, t: f32) {
    let w = bounds.width.max(1.0);
    let h = bounds.height.max(1.0);
    let tile = SIZE as f32 * scale;
    let cam_x = camera.0 * tile;
    let cam_y = camera.1 * tile;
    let wrap = |v: f32, span: f32| ((v % span) + span) % span;

    match biome {
        Biome::Meadow => {
            // Sunlit drifting pollen & occasional fluttering golden butterflies.
            for i in 0..16 {
                let seed = i as f32;
                let wx = seed * 137.0 + t * (9.0 + (i % 3) as f32 * 4.0) + (t * 1.4 + seed).sin() * 14.0;
                let wy = seed * 91.0 + (t * 1.1 + seed * 1.7).cos() * 18.0;
                let x = wrap(wx - cam_x, w);
                let y = wrap(wy - cam_y, h);
                if i < 3 {
                    let wing = if ((t * 9.0 + seed).sin()) > 0.0 { 2.0 } else { 1.0 };
                    frame.fill_rectangle(Point::new(x, y), Size::new(wing * scale, 1.2 * scale), rgba(0xfef08a, 0.85));
                } else {
                    let alpha = 0.25 + 0.25 * (t * 2.0 + seed).sin().abs();
                    frame.fill_rectangle(Point::new(x, y), Size::new(1.2 * scale, 1.2 * scale), rgba(0xfef9c3, alpha));
                }
            }
        }
        Biome::Forest => {
            // Glowing emerald-gold fireflies weaving through Darkwood.
            for i in 0..18 {
                let seed = i as f32;
                let wx = seed * 151.0 + (t * (0.6 + (i % 4) as f32 * 0.2) + seed).sin() * 34.0;
                let wy = seed * 113.0 + (t * 0.8 + seed * 1.3).cos() * 26.0;
                let x = wrap(wx - cam_x, w);
                let y = wrap(wy - cam_y, h);
                let glow = 0.25 + 0.65 * (t * 2.6 + seed * 1.9).sin().max(0.0);
                frame.fill(&Path::circle(Point::new(x, y), 3.0 * scale), rgba(0xd9f99d, glow * 0.25));
                frame.fill_rectangle(Point::new(x, y), Size::new(1.5 * scale, 1.5 * scale), rgba(0xecfccb, glow));
            }
        }
        Biome::Marsh => {
            // Rolling pale marsh mist bands + glowing bog fireflies.
            for band in 0..3 {
                let drift = ((t * (10.0 + band as f32 * 4.0) + band as f32 * 220.0) % (w + 260.0)) - 130.0;
                let y = h * (0.22 + band as f32 * 0.28) + (t * 0.5 + band as f32).sin() * 10.0;
                frame.fill_rectangle(Point::new(drift, y), Size::new(220.0, 28.0), rgba(0xd1fae5, 0.06));
            }
            for i in 0..14 {
                let seed = i as f32;
                let wx = seed * 163.0 + (t * 0.7 + seed).sin() * 28.0;
                let wy = seed * 97.0 + (t * 0.9 + seed * 1.5).cos() * 20.0;
                let x = wrap(wx - cam_x, w);
                let y = wrap(wy - cam_y, h);
                let glow = 0.2 + 0.6 * (t * 2.4 + seed * 2.1).sin().max(0.0);
                frame.fill_rectangle(Point::new(x, y), Size::new(1.5 * scale, 1.5 * scale), rgba(0xbef264, glow));
            }
        }
        Biome::Snow => {
            // Two layers of gently slanted falling snowflakes.
            for i in 0..34 {
                let seed = i as f32;
                let fast = i % 3 == 0;
                let speed_y = if fast { 48.0 } else { 28.0 };
                let speed_x = if fast { -22.0 } else { -12.0 };
                let x = wrap(seed * 97.0 + t * speed_x + (t * 1.8 + seed).sin() * 8.0 - cam_x * 0.35, w);
                let y = wrap(seed * 73.0 + t * speed_y - cam_y * 0.35, h);
                let sz = if fast { 1.6 * scale } else { 1.1 * scale };
                let alpha = if fast { 0.75 } else { 0.45 };
                frame.fill_rectangle(Point::new(x, y), Size::new(sz, sz), rgba(0xf8fafc, alpha));
            }
        }
        Biome::Ash => {
            // Rising glowing embers and drifting grey ash flakes.
            for i in 0..26 {
                let seed = i as f32;
                let ember = i % 2 == 0;
                let x = wrap(seed * 109.0 + t * 14.0 + (t * 2.1 + seed).sin() * 14.0 - cam_x * 0.5, w);
                let y = wrap(seed * 89.0 - t * (if ember { 34.0 } else { 16.0 }) - cam_y * 0.5, h);
                if ember {
                    let flicker = 0.5 + 0.5 * (t * 6.0 + seed).sin().abs();
                    frame.fill_rectangle(Point::new(x, y), Size::new(1.5 * scale, 1.5 * scale), rgba(0xfb923c, flicker));
                } else {
                    frame.fill_rectangle(Point::new(x, y), Size::new(1.3 * scale, 1.0 * scale), rgba(0xd6d3d1, 0.38));
                }
            }
        }
        Biome::Coast => {
            // Breezy coastal sea-spray motes drifting inland.
            for i in 0..14 {
                let seed = i as f32;
                let x = wrap(seed * 131.0 - t * 24.0 - cam_x * 0.4, w);
                let y = wrap(seed * 83.0 + (t * 1.4 + seed).sin() * 10.0 - cam_y * 0.4, h);
                frame.fill_rectangle(Point::new(x, y), Size::new(2.0 * scale, 1.0 * scale), rgba(0xe0f2fe, 0.32));
            }
        }
        Biome::Desert => {
            // Wind-blown golden sand streaks sweeping across the dunes.
            for i in 0..18 {
                let seed = i as f32;
                let x = wrap(seed * 149.0 + t * (65.0 + (i % 4) as f32 * 18.0) - cam_x * 0.4, w);
                let y = wrap(seed * 79.0 + t * 8.0 - cam_y * 0.4, h);
                frame.fill_rectangle(Point::new(x, y), Size::new(4.5 * scale, 0.9 * scale), rgba(0xfde68a, 0.28));
            }
        }
        Biome::Cavern => {
            // Slowly drifting faint crystal dust in the caverns.
            for i in 0..14 {
                let seed = i as f32;
                let x = wrap(seed * 141.0 + (t * 0.5 + seed).sin() * 18.0 - cam_x, w);
                let y = wrap(seed * 101.0 - t * 6.0 - cam_y, h);
                let alpha = 0.2 + 0.35 * (t * 2.0 + seed).sin().abs();
                frame.fill_rectangle(Point::new(x, y), Size::new(1.3 * scale, 1.3 * scale), rgba(0x67e8f9, alpha));
            }
        }
        Biome::Ruins => {
            // Ancient drifting dust motes.
            for i in 0..14 {
                let seed = i as f32;
                let x = wrap(seed * 127.0 + t * 7.0 - cam_x, w);
                let y = wrap(seed * 93.0 + (t * 0.8 + seed).sin() * 12.0 - cam_y, h);
                frame.fill_rectangle(Point::new(x, y), Size::new(1.3 * scale, 1.3 * scale), rgba(0xe7e5e4, 0.30));
            }
        }
        Biome::Crater => {
            // Rising violet and gold starlight motes in low gravity.
            for i in 0..24 {
                let seed = i as f32;
                let x = wrap(seed * 117.0 + (t * 1.1 + seed).sin() * 16.0 - cam_x * 0.6, w);
                let y = wrap(seed * 89.0 - t * (14.0 + (i % 3) as f32 * 6.0) - cam_y * 0.6, h);
                let alpha = 0.35 + 0.55 * (t * 3.0 + seed).sin().abs();
                let color = if i % 3 == 0 { rgb(0xfef08a) } else { rgb(0xc4b5fd) };
                frame.fill_rectangle(Point::new(x, y), Size::new(1.5 * scale, 1.5 * scale), Color { a: alpha, ..color });
            }
        }
        Biome::Fungal => {
            // Glowing spores drifting slowly upward through the dark.
            for i in 0..20 {
                let seed = i as f32;
                let x = wrap(seed * 131.0 + (t * 0.8 + seed).sin() * 18.0 - cam_x * 0.7, w);
                let y = wrap(seed * 97.0 - t * (6.0 + (i % 4) as f32 * 3.0) - cam_y * 0.7, h);
                let alpha = 0.25 + 0.45 * (t * 1.6 + seed * 0.7).sin().abs();
                let color = if i % 4 == 0 { rgb(0xc4b5fd) } else { rgb(0x99f6e4) };
                frame.fill_rectangle(Point::new(x, y), Size::new(1.5 * scale, 1.5 * scale), Color { a: alpha, ..color });
            }
        }
        Biome::Mesa => {
            // Wind streaks racing east, with red dust caught in them.
            for i in 0..14 {
                let seed = i as f32;
                let x = wrap(seed * 173.0 + t * (160.0 + (i % 3) as f32 * 50.0) - cam_x * 0.9, w + 120.0) - 60.0;
                let y = wrap(seed * 61.0 + (t * 0.7 + seed).sin() * 10.0 - cam_y * 0.9, h);
                let alpha = 0.10 + 0.12 * (t * 1.3 + seed).sin().abs();
                frame.fill_rectangle(
                    Point::new(x, y),
                    Size::new((18.0 + (i % 4) as f32 * 8.0) * scale, 0.8 * scale),
                    Color { a: alpha, ..rgb(0xfef3c7) },
                );
            }
            for i in 0..18 {
                let seed = i as f32;
                let x = wrap(seed * 97.0 + t * (110.0 + (i % 4) as f32 * 30.0) - cam_x * 0.8, w);
                let y = wrap(seed * 83.0 + (t * 2.0 + seed).sin() * 6.0 - cam_y * 0.8, h);
                frame.fill_rectangle(Point::new(x, y), Size::new(1.2 * scale, 1.2 * scale), Color { a: 0.5, ..rgb(0xd97745) });
            }
        }
        Biome::Fey => {
            // Silver motes drifting lazily in the moonlight.
            for i in 0..18 {
                let seed = i as f32;
                let x = wrap(seed * 149.0 + (t * 0.6 + seed).sin() * 22.0 - cam_x * 0.7, w);
                let y = wrap(seed * 101.0 + (t * 0.5 + seed * 1.3).cos() * 16.0 - cam_y * 0.7, h);
                let alpha = 0.2 + 0.6 * (t * 1.4 + seed * 0.9).sin().abs();
                let color = if i % 3 == 0 { rgb(0xe0e7ff) } else { rgb(0xc4b5fd) };
                frame.fill_rectangle(Point::new(x, y), Size::new(1.5 * scale, 1.5 * scale), Color { a: alpha, ..color });
            }
        }
        Biome::Machine => {
            // Sparks spitting from old machinery, and drifting wisps of steam.
            for i in 0..12 {
                let seed = i as f32;
                let life = (t * 1.3 + seed * 0.37).fract();
                let x = wrap(seed * 157.0 + life * 30.0 * (seed % 3.0 - 1.0) - cam_x * 0.9, w);
                let y = wrap(seed * 89.0 + life * 40.0 - cam_y * 0.9, h);
                frame.fill_rectangle(Point::new(x, y), Size::new(1.4 * scale, 1.4 * scale), Color { a: 1.0 - life, ..rgb(0xfbbf24) });
            }
            for i in 0..8 {
                let seed = i as f32;
                let x = wrap(seed * 211.0 + (t * 0.5 + seed).sin() * 20.0 - cam_x * 0.6, w);
                let y = wrap(seed * 131.0 - t * 12.0 - cam_y * 0.6, h);
                frame.fill_rectangle(Point::new(x, y), Size::new(10.0 * scale, 3.0 * scale), Color { a: 0.07, ..rgb(0xe7e5e4) });
            }
        }
    }
}

/// Subtle per-biome atmospheric screen framing and color mood around viewport edges.
fn draw_biome_vignette(frame: &mut Frame, biome: Biome, bounds: Size) {
    let (tint, strength) = match biome {
        Biome::Meadow | Biome::Coast => (rgb(0x0c141c), 0.10),
        Biome::Forest => (rgb(0x071a12), 0.24),
        Biome::Marsh => (rgb(0x0a1c17), 0.22),
        Biome::Cavern => (rgb(0x09070b), 0.32),
        Biome::Ruins => (rgb(0x141218), 0.20),
        Biome::Snow => (rgb(0x0f1f33), 0.14),
        Biome::Ash => (rgb(0x240b06), 0.22),
        Biome::Desert => (rgb(0x291808), 0.14),
        Biome::Crater => (rgb(0x120824), 0.28),
        Biome::Fungal => (rgb(0x05040a), 0.30),
        Biome::Mesa => (rgb(0x2a1008), 0.14),
        Biome::Fey => (rgb(0x0b0b24), 0.26),
        Biome::Machine => (rgb(0x120c08), 0.24),
    };
    let edge = bounds.width.min(bounds.height) * 0.08;
    for step in 0..3 {
        let inset = step as f32 * (edge / 3.0);
        let thick = edge / 3.0 + 1.0;
        let alpha = strength * (1.0 - step as f32 / 3.0);
        let color = Color { a: alpha, ..tint };
        // Top, bottom, left, right bands.
        frame.fill_rectangle(Point::new(0.0, inset), Size::new(bounds.width, thick), color);
        frame.fill_rectangle(Point::new(0.0, bounds.height - inset - thick), Size::new(bounds.width, thick), color);
        frame.fill_rectangle(Point::new(inset, inset + thick), Size::new(thick, (bounds.height - 2.0 * (inset + thick)).max(0.0)), color);
        frame.fill_rectangle(
            Point::new(bounds.width - inset - thick, inset + thick),
            Size::new(thick, (bounds.height - 2.0 * (inset + thick)).max(0.0)),
            color,
        );
    }
}

/// Draws crisp pixel-art dust puffs trailing behind the hero's heels while sprinting.
fn draw_sprint_dust(frame: &mut Frame, origin: Point, facing: Dir, stride: f32, scale: f32) {
    let alpha = (1.0 - stride).clamp(0.0, 1.0) * 0.65;
    let dust = Color { a: alpha, ..rgb(0xe7e5e4) };
    let (ox, oy) = match facing {
        Dir::Right => (-3.0 - stride * 3.0, 12.0),
        Dir::Left => (15.0 + stride * 3.0, 12.0),
        Dir::Down => (6.0, 1.0 - stride * 3.0),
        Dir::Up => (6.0, 14.0 + stride * 2.0),
    };
    frame.fill_rectangle(Point::new(origin.x + ox * scale, origin.y + oy * scale), Size::new(3.0 * scale, 2.0 * scale), dust);
    frame.fill_rectangle(
        Point::new(origin.x + (ox + 1.0) * scale, origin.y + (oy - 1.0) * scale),
        Size::new(2.0 * scale, 2.0 * scale),
        Color { a: alpha * 0.7, ..dust },
    );
}

/// Draws a pixel-art awareness badge above a monster:
/// - `Spotted`: bright gold/red `!` popped higher as it reacts
/// - `Chasing`: crisp red `!`
/// - `Searching`: amber `?` while checking the hero's last known spot
/// - `Fleeing`: cyan `!` when an outmatched goblin bolts
fn draw_mood_badge(frame: &mut Frame, origin: Point, mood: RoamerMood, scale: f32) {
    let outline = rgb(0x181412);
    let px = |frame: &mut Frame, gx: f32, gy: f32, w: f32, h: f32, color: Color| {
        frame.fill_rectangle(Point::new(origin.x + gx * scale, origin.y + gy * scale), Size::new(w * scale, h * scale), color);
    };
    match mood {
        RoamerMood::Spotted | RoamerMood::Chasing => {
            let lift = if mood == RoamerMood::Spotted { -2.0 } else { 0.0 };
            let fill = if mood == RoamerMood::Spotted { rgb(0xfacc15) } else { rgb(0xef4444) };
            let highlight = if mood == RoamerMood::Spotted { rgb(0xffffff) } else { rgb(0xfef08a) };
            px(frame, 6.0, -7.0 + lift, 4.0, 5.0, outline);
            px(frame, 6.0, -2.0 + lift, 4.0, 3.0, outline);
            px(frame, 7.0, -6.0 + lift, 2.0, 3.0, fill);
            px(frame, 7.0, -6.0 + lift, 1.0, 1.0, highlight);
            px(frame, 7.0, -1.0 + lift, 2.0, 1.0, fill);
        }
        RoamerMood::Searching => {
            let fill = rgb(0xf59e0b);
            let highlight = rgb(0xfef08a);
            // Dark backing for `?`.
            px(frame, 5.0, -8.0, 6.0, 6.0, outline);
            px(frame, 6.0, -2.0, 4.0, 3.0, outline);
            // Top curve & stem of `?`.
            px(frame, 6.0, -7.0, 4.0, 1.0, fill);
            px(frame, 6.0, -7.0, 2.0, 1.0, highlight);
            px(frame, 9.0, -6.0, 1.0, 2.0, fill);
            px(frame, 7.0, -4.0, 2.0, 1.0, fill);
            // Dot of `?`.
            px(frame, 7.0, -1.0, 2.0, 1.0, fill);
        }
        RoamerMood::Fleeing => {
            let fill = rgb(0x38bdf8);
            let highlight = rgb(0xe0f2fe);
            // Twin sweat/panic ticks (`!!`) in bright cyan.
            px(frame, 4.0, -7.0, 8.0, 8.0, outline);
            px(frame, 5.0, -6.0, 2.0, 3.0, fill);
            px(frame, 5.0, -6.0, 1.0, 1.0, highlight);
            px(frame, 5.0, -1.0, 2.0, 1.0, fill);
            px(frame, 9.0, -6.0, 2.0, 3.0, fill);
            px(frame, 9.0, -6.0, 1.0, 1.0, highlight);
            px(frame, 9.0, -1.0, 2.0, 1.0, fill);
        }
        RoamerMood::Idle => {}
    }
}

/// How many sprite pixels to lift a walker off the ground partway through a step, so walking has a
/// little bounce to it. The shadow stays put.
fn hop(stride: Option<f32>) -> f32 {
    match stride {
        Some(t) if (0.2..0.8).contains(&t) => 1.0,
        _ => 0.0,
    }
}

// ============================================================================
// Minimap and world map
// ============================================================================

/// Screen pixels per tile on the minimap.
const MINIMAP_TILE: f32 = 4.0;
/// Most screen pixels per tile on the world map. It shrinks to fit the window.
const WORLD_MAP_MAX_TILE: f32 = 9.0;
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
    /// The part of the zone on screen, in fractional tiles, from [`visible_tiles`].
    visible: Rectangle,
    hero: Pos,
    /// Unopened chests and active shrines in this zone, shown on the minimap once explored.
    chests: Vec<Pos>,
    shrines: Vec<Pos>,
}

impl Minimap {
    pub fn new(world: &World, visible: Rectangle) -> Self {
        let chests = world.zone.chests().iter().copied().filter(|&p| !world.chest_opened(p)).collect();
        let shrines = world.zone.shrines().iter().filter(|s| !world.shrine_used(s.pos)).map(|s| s.pos).collect();
        Minimap { map: world.map(), explored: world.explored(world.zone).to_vec(), visible, hero: world.hero, chests, shrines }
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
        for &pos in &self.chests {
            if self.explored[self.map.index(pos)] {
                frame.fill_rectangle(at(pos), Size::new(t, t), rgb(0xfacc15));
            }
        }
        for &pos in &self.shrines {
            if self.explored[self.map.index(pos)] {
                frame.fill_rectangle(at(pos), Size::new(t, t), rgb(0x38bdf8));
            }
        }
        // Outline what's on screen, trimmed to the zone (and snapped to whole pixels so the line stays crisp).
        let v = self.visible;
        let (left, top) = ((v.x.max(0.0) * t).round(), (v.y.max(0.0) * t).round());
        let right = ((v.x + v.width).min(self.map.width as f32) * t).round();
        let bottom = ((v.y + v.height).min(self.map.height as f32) * t).round();
        frame.stroke_rectangle(
            Point::new(left + 0.5, top + 0.5),
            Size::new(right - left - 1.0, bottom - top - 1.0),
            canvas::Stroke::default().with_color(Color { a: 0.6, ..Color::WHITE }).with_width(1.0),
        );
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

    /// Fills the space it's given; the map scales to fit.
    pub fn view<'a, Message: 'a>(self) -> Element<'a, Message> {
        Canvas::new(self).width(Length::Fill).height(Length::Fill).into()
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
}

/// Where the world map's tiles go on screen.
#[derive(Debug, Clone, Copy)]
struct MapLayout {
    /// Screen pixels per tile.
    tile: f32,
    /// Where the world's top-left tile goes.
    corner: Point,
}

impl MapLayout {
    /// As big as fits in `size` (up to [`WORLD_MAP_MAX_TILE`] pixels per tile), centered across.
    fn fit(size: Size) -> Self {
        let (cols, rows) = Zone::world_size();
        let room = Size::new(size.width - 2.0 * WORLD_MAP_MARGIN, size.height - 2.0 * WORLD_MAP_MARGIN - WORLD_MAP_LABEL);
        let tile = (room.width / cols as f32).min(room.height / rows as f32).clamp(1.0, WORLD_MAP_MAX_TILE);
        let corner = Point::new(((size.width - cols as f32 * tile) / 2.0).max(0.0), WORLD_MAP_MARGIN + WORLD_MAP_LABEL);
        MapLayout { tile, corner }
    }

    /// Top-left corner of a zone's tile on screen.
    fn at(self, zone: Zone, pos: Pos) -> Point {
        let origin = zone.origin();
        Point::new(self.corner.x + (origin.x + pos.x) as f32 * self.tile, self.corner.y + (origin.y + pos.y) as f32 * self.tile)
    }

    fn center(self, zone: Zone, pos: Pos) -> Point {
        let corner = self.at(zone, pos);
        Point::new(corner.x + self.tile / 2.0, corner.y + self.tile / 2.0)
    }
}

impl<Message> canvas::Program<Message> for WorldMap {
    type State = ();

    fn draw(&self, _state: &(), renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let layout = MapLayout::fit(bounds.size());
        let t = layout.tile;
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), WORLD_MAP_BACKGROUND);

        // Roads between zones, once the hero has seen where they leave.
        let road = canvas::Stroke {
            line_dash: canvas::LineDash { segments: &[5.0, 4.0], offset: 0 },
            ..canvas::Stroke::default().with_color(map_color(Tile::Road)).with_width(2.0)
        };
        for zone in Zone::ALL {
            for exit in zone.exits().iter().filter(|exit| self.seen(zone, exit.from)) {
                frame.stroke(&canvas::Path::line(layout.center(zone, exit.from), layout.center(exit.to, exit.arrive)), road);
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
            let corner = layout.at(zone, Pos { x: 0, y: 0 });
            let size = Size::new(map.width as f32 * t, map.height as f32 * t);
            let name_at = Point::new(corner.x, corner.y - 3.0);
            if self.visited(zone) {
                for pos in map.positions().filter(|&pos| self.seen(zone, pos)) {
                    frame.fill_rectangle(layout.at(zone, pos), Size::new(t, t), map_color(map.tile(pos)));
                }
                frame.fill_text(label(zone.name(), name_at, rgb(0xfde68a)));
            } else if self.known(zone) {
                let outline = canvas::Stroke {
                    line_dash: canvas::LineDash { segments: &[6.0, 5.0], offset: 0 },
                    ..canvas::Stroke::default().with_color(rgb(0x6b665e)).with_width(2.0)
                };
                frame.stroke_rectangle(Point::new(corner.x + 1.0, corner.y + 1.0), Size::new(size.width - 2.0, size.height - 2.0), outline);
                frame.fill_text(label("???", name_at, rgb(0x8a847a)));
                frame.fill_text(canvas::Text {
                    content: "?".to_string(),
                    position: Point::new(corner.x + size.width / 2.0, corner.y + size.height / 2.0),
                    color: rgb(0x6b665e),
                    size: (t * 5.0).clamp(16.0, 40.0).into(),
                    align_x: iced::widget::text::Alignment::Center,
                    align_y: iced::alignment::Vertical::Center,
                    ..canvas::Text::default()
                });
            }
            if self.lit[zone.index()] {
                let stone = layout.center(zone, zone.waystone());
                frame.fill(&canvas::Path::circle(stone, t * 1.4), Color { a: 0.3, ..GLOW });
                frame.fill(&canvas::Path::circle(stone, t * 0.7), GLOW);
            }
        }

        hero_marker(&mut frame, layout.at(self.zone, self.hero), t);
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
        Tile::Marsh => 0x4f6b3a,
        Tile::Bog => 0x4a3f2a,
        Tile::Boardwalk => 0x8a6a42,
        Tile::Snow => 0xe2e8f0,
        Tile::Ice => 0x93c5e8,
        Tile::Ash => 0x5f5955,
        Tile::Sand => 0xe6d3a3,
        Tile::Shallows => 0xb9a47a,
        Tile::Dune => 0xe0b872,
        Tile::Quicksand => 0xb8925a,
        Tile::Starstone => 0x2e2440,
        Tile::Mycelium => 0x3a3448,
        Tile::Glowcap => 0x2dd4bf,
        Tile::Hollow => 0x4a2e17,
        Tile::Redrock => 0xb4532a,
        Tile::Feygrass => 0x2f5a5a,
        Tile::Mirror => 0xc7d2fe,
        Tile::StillPool => 0x2d6cc0,
        Tile::Metal => 0x5b5049,
        Tile::Plate => 0xd4a017,
        Tile::GateOpen | Tile::GateShut | Tile::ShutBars => 0x3a3532,
        // From afar, a mirage looks just like a waystone, on the maps too.
        Tile::Mirage => 0x67e8f9,
        Tile::Lava => 0xea580c,
        Tile::Road => 0xb89462,
        Tile::Bridge => 0x9a6a3a,
        Tile::Cobbles | Tile::Well => 0x8f877b,
        Tile::InnDoor
        | Tile::ShopDoor
        | Tile::ForgeDoor
        | Tile::ArenaDoor
        | Tile::BankDoor
        | Tile::LibraryDoor
        | Tile::CottageDoor
        | Tile::HouseWall => 0xe8dcc0,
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
        let [sr, sg, sb, sa] = color.into_rgba8();
        if sa == 0 {
            return;
        }
        let (x0, y0) = (at.x.round().max(0.0) as usize, at.y.round().max(0.0) as usize);
        let x1 = ((at.x + size.width).round().max(0.0) as usize).min(self.width);
        let y1 = ((at.y + size.height).round().max(0.0) as usize).min(self.height);
        let a = sa as u16;
        let inv = 255 - a;
        for y in y0..y1 {
            for x in x0..x1 {
                let i = (y * self.width + x) * 3;
                if sa == 255 {
                    self.rgb[i..i + 3].copy_from_slice(&[sr, sg, sb]);
                } else {
                    self.rgb[i] = ((sr as u16 * a + self.rgb[i] as u16 * inv + 127) / 255) as u8;
                    self.rgb[i + 1] = ((sg as u16 * a + self.rgb[i + 1] as u16 * inv + 127) / 255) as u8;
                    self.rgb[i + 2] = ((sb as u16 * a + self.rgb[i + 2] as u16 * inv + 127) / 255) as u8;
                }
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
        let biome = Biome::of(map);
        for pos in map.positions() {
            // The whole-world picture shows every beach at low tide.
            draw_tile(&mut image, map, biome, (false, false, false), pos, at(zone, pos), px);
        }
    }
    let view = MapView::new(world, hero);
    for (pos, sprite, _) in &view.props {
        let origin = at(world.zone, *pos);
        draw_entity_shadow(&mut image, origin, px);
        sprite.draw(&mut image, origin, px);
    }
    for (glide, sprite) in view.others.iter().map(|a| (&a.at, &a.sprite)).chain([(&view.hero.0, &view.hero.1)]) {
        let origin = at(world.zone, Pos { x: glide.x as i32, y: glide.y as i32 });
        draw_entity_shadow(&mut image, origin, px);
        sprite.draw(&mut image, origin, px);
    }
    // Every town's villagers, not just those where the hero is (they're drawn above with the rest).
    for npc in world.npcs.iter().filter(|npc| npc.zone != world.zone) {
        let origin = at(npc.zone, npc.pos);
        draw_entity_shadow(&mut image, origin, px);
        sprites::villager(npc.villager).draw(&mut image, origin, px);
    }
    // Every area's name across its top, so the picture works as a map.
    for zone in Zone::ALL {
        let map = zone.map();
        let top_left = at(zone, Pos { x: 0, y: 0 });
        let zone_width = (map.width as usize * tile) as f32;
        draw_label(&mut image, zone.name(), Point::new(top_left.x + zone_width / 2.0, top_left.y + tile as f32 * 0.35), px * 2.0);
    }
    std::fs::write(path, png::encode_rgb(width, height, &image.rgb))
}

/// Writes `text` in capitals in a chunky pixel font, centered on `top_center`, on a dark
/// see-through box. `dot` is the size of one font pixel.
fn draw_label(surface: &mut dyn Surface, text: &str, top_center: Point, dot: f32) {
    let glyphs: Vec<&[&str; 7]> = text.chars().map(glyph).collect();
    let advance = 6.0 * dot;
    let width = glyphs.len() as f32 * advance - dot;
    let left = (top_center.x - width / 2.0).round();
    let pad = 2.0 * dot;
    surface.fill(Point::new(left - pad, top_center.y - pad), Size::new(width + 2.0 * pad, 7.0 * dot + 2.0 * pad), rgba(0x0d0a14, 0.72));
    for (i, rows) in glyphs.iter().enumerate() {
        let x0 = left + i as f32 * advance;
        for (y, row) in rows.iter().enumerate() {
            for (x, ch) in row.chars().enumerate() {
                if ch == '#' {
                    let at = Point::new(x0 + x as f32 * dot, top_center.y + y as f32 * dot);
                    surface.fill(Point::new(at.x + dot * 0.5, at.y + dot * 0.5), Size::new(dot, dot), rgb(0x0d0a14));
                    surface.fill(at, Size::new(dot, dot), rgb(0xfde68a));
                }
            }
        }
    }
}

/// A 5 x 7 pixel-font glyph for `ch`, in capitals. Anything without one prints as a blank.
fn glyph(ch: char) -> &'static [&'static str; 7] {
    match ch.to_ascii_uppercase() {
        'A' => &[".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"],
        'B' => &["####.", "#...#", "#...#", "####.", "#...#", "#...#", "####."],
        'C' => &[".###.", "#...#", "#....", "#....", "#....", "#...#", ".###."],
        'D' => &["####.", "#...#", "#...#", "#...#", "#...#", "#...#", "####."],
        'E' => &["#####", "#....", "#....", "####.", "#....", "#....", "#####"],
        'F' => &["#####", "#....", "#....", "####.", "#....", "#....", "#...."],
        'G' => &[".###.", "#...#", "#....", "#.###", "#...#", "#...#", ".####"],
        'H' => &["#...#", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"],
        'I' => &[".###.", "..#..", "..#..", "..#..", "..#..", "..#..", ".###."],
        'J' => &["..###", "...#.", "...#.", "...#.", "...#.", "#..#.", ".##.."],
        'K' => &["#...#", "#..#.", "#.#..", "##...", "#.#..", "#..#.", "#...#"],
        'L' => &["#....", "#....", "#....", "#....", "#....", "#....", "#####"],
        'M' => &["#...#", "##.##", "#.#.#", "#.#.#", "#...#", "#...#", "#...#"],
        'N' => &["#...#", "#...#", "##..#", "#.#.#", "#..##", "#...#", "#...#"],
        'O' => &[".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."],
        'P' => &["####.", "#...#", "#...#", "####.", "#....", "#....", "#...."],
        'Q' => &[".###.", "#...#", "#...#", "#...#", "#.#.#", "#..#.", ".##.#"],
        'R' => &["####.", "#...#", "#...#", "####.", "#.#..", "#..#.", "#...#"],
        'S' => &[".####", "#....", "#....", ".###.", "....#", "....#", "####."],
        'T' => &["#####", "..#..", "..#..", "..#..", "..#..", "..#..", "..#.."],
        'U' => &["#...#", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."],
        'V' => &["#...#", "#...#", "#...#", "#...#", "#...#", ".#.#.", "..#.."],
        'W' => &["#...#", "#...#", "#...#", "#.#.#", "#.#.#", "#.#.#", ".#.#."],
        'X' => &["#...#", "#...#", ".#.#.", "..#..", ".#.#.", "#...#", "#...#"],
        'Y' => &["#...#", "#...#", ".#.#.", "..#..", "..#..", "..#..", "..#.."],
        'Z' => &["#####", "....#", "...#.", "..#..", ".#...", "#....", "#####"],
        '-' => &[".....", ".....", ".....", "#####", ".....", ".....", "....."],
        '\'' => &["..#..", "..#..", ".#...", ".....", ".....", ".....", "....."],
        _ => &[".....", ".....", ".....", ".....", ".....", ".....", "....."],
    }
}

// ============================================================================
// Painting
// ============================================================================

const fn rgba(hex: u32, a: f32) -> Color {
    Color { a, ..rgb(hex) }
}

/// Soft pixelated oval beneath an entity's feet so sprites feel grounded on the map.
fn draw_entity_shadow(surface: &mut dyn Surface, origin: Point, px: f32) {
    let mut fill = |x: u32, y: u32, w: u32, h: u32, alpha: f32| {
        let at = Point::new(origin.x + x as f32 * px, origin.y + y as f32 * px);
        surface.fill(at, Size::new(w as f32 * px, h as f32 * px), Color { a: alpha, ..Color::BLACK });
    };
    fill(5, 13, 6, 1, 0.14);
    fill(3, 14, 10, 1, 0.24);
    fill(4, 15, 8, 1, 0.26);
}

/// Draws into one tile's 16x16 square.
struct Painter<'a> {
    surface: &'a mut dyn Surface,
    map: &'static ZoneMap,
    biome: Biome,
    high_tide: bool,
    /// This tile is a mirage the hero has seen through.
    vanished: bool,
    /// The gates are swapped from how they're built.
    gates_swapped: bool,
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

    /// Neighbor tile, clamped at zone borders so rivers, roads and walls continue off-map.
    fn neighbor(&self, dx: i32, dy: i32) -> Tile {
        let x = (self.pos.x + dx).clamp(0, self.map.width - 1);
        let y = (self.pos.y + dy).clamp(0, self.map.height - 1);
        match self.map.tile(Pos { x, y }) {
            Tile::Shallows if self.high_tide => Tile::Water,
            tile => tile,
        }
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
        self.grid_flipped(grid, legend, false);
    }

    fn grid_flipped(&mut self, grid: &Grid, legend: Legend, flipped: bool) {
        for (y, line) in grid.iter().enumerate() {
            for (x, ch) in line.chars().enumerate() {
                if ch == TRANSPARENT {
                    continue;
                }
                if let Some((_, color)) = legend.iter().find(|(c, _)| *c == ch) {
                    let draw_x = if flipped { SIZE - 1 - x } else { x };
                    self.rect(draw_x as u32, y as u32, 1, 1, *color);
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

/// Draws one tile. `(high_tide, vanished)`: whether the tide is in, and whether this tile is a
/// mirage the hero has seen through.
fn draw_tile(
    surface: &mut dyn Surface,
    map: &'static ZoneMap,
    biome: Biome,
    (high_tide, vanished, gates_swapped): (bool, bool, bool),
    pos: Pos,
    origin: Point,
    px: f32,
) {
    let mut p = Painter { surface, map, biome, high_tide, vanished, gates_swapped, origin, px, pos };
    let tile = map.tile(pos);
    match tile {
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
        Tile::Cobbles => draw_cobbles(&mut p),
        Tile::Fence => draw_fence(&mut p),
        Tile::Roof => draw_roof(&mut p),
        Tile::HouseWall => {
            house_wall(&mut p);
            // A warmly lit window with sill.
            let beam = rgb(0x5c3a1e);
            p.rect(4, 4, 8, 7, beam);
            p.rect(5, 5, 6, 5, rgb(0xfde68a));
            p.rect(5, 5, 2, 2, rgb(0xfef9c3));
            p.rect(5, 7, 6, 1, beam);
            p.rect(7, 5, 1, 5, beam);
            p.rect(3, 11, 10, 1, rgb(0x7c502b));
        }
        Tile::InnDoor | Tile::ShopDoor | Tile::ForgeDoor | Tile::ArenaDoor | Tile::BankDoor | Tile::LibraryDoor | Tile::CottageDoor => {
            house_wall(&mut p);
            p.rect(5, 3, 6, 1, rgb(0x5c3a1e));
            p.rect(4, 4, 8, 12, rgb(0x6b4423));
            p.rect(6, 4, 1, 12, rgb(0x5c3a1e));
            p.rect(9, 4, 1, 12, rgb(0x5c3a1e));
            p.rect(10, 10, 1, 1, rgb(0xfacc15));
            match tile {
                // A warm glowing lantern by the inn door.
                Tile::InnDoor => {
                    p.rect(0, 3, 5, 7, rgba(0xfde047, 0.16));
                    p.rect(1, 4, 3, 5, rgba(0xfde047, 0.24));
                    p.rect(1, 4, 2, 1, rgb(0x3f3b37));
                    p.rect(1, 5, 2, 3, rgb(0xfacc15));
                    p.rect(1, 5, 1, 2, rgb(0xfef9c3));
                }
                // A hanging sign with a coin on it.
                Tile::ShopDoor => {
                    p.rect(12, 1, 4, 4, rgb(0xb45309));
                    p.rect(13, 2, 2, 2, rgb(0xfacc15));
                }
                // Crossed swords over the arena's doors.
                Tile::ArenaDoor => {
                    let (steel, hilt) = (rgb(0xd6d3d1), rgb(0x92400e));
                    for i in 0..5u32 {
                        p.rect(4 + i, i.min(3), 1, 1, steel);
                        p.rect(11 - i, i.min(3), 1, 1, steel);
                    }
                    p.rect(3, 4, 3, 1, hilt);
                    p.rect(10, 4, 3, 1, hilt);
                }
                // A hanging sign with an open book on it.
                Tile::LibraryDoor => {
                    p.rect(11, 1, 5, 4, rgb(0x7c2d12));
                    p.rect(12, 2, 1, 2, rgb(0xfef3c7));
                    p.rect(14, 2, 1, 2, rgb(0xfef3c7));
                    p.rect(13, 2, 1, 2, rgb(0x57534e));
                }
                // An iron-banded vault door, with a hanging sign showing a stack of coins.
                Tile::BankDoor => {
                    p.rect(4, 6, 8, 1, rgb(0x57534e));
                    p.rect(4, 11, 8, 1, rgb(0x57534e));
                    p.rect(12, 1, 4, 4, rgb(0x57534e));
                    p.rect(13, 2, 2, 1, rgb(0xfacc15));
                    p.rect(13, 3, 2, 1, rgb(0xeab308));
                }
                // Forge-light spilling from the doorway, and a hanging sign with an anvil on it.
                Tile::ForgeDoor => {
                    p.rect(5, 12, 6, 4, rgba(0xf97316, 0.45));
                    p.rect(6, 14, 4, 2, rgba(0xfde047, 0.5));
                    p.rect(11, 1, 5, 4, rgb(0x57534e));
                    p.rect(12, 2, 3, 1, rgb(0xd6d3d1));
                    p.rect(13, 3, 1, 1, rgb(0xd6d3d1));
                }
                _ => {}
            }
        }
        Tile::Well => {
            draw_cobbles(&mut p);
            p.rect(2, 13, 12, 2, rgba(0x0d0a14, 0.22));
            p.grid(&WELL, WELL_LEGEND);
        }
        Tile::Waystone => draw_waystone(&mut p),
        Tile::WakingDoor => {
            draw_cobbles(&mut p);
            p.rect(1, 14, 14, 2, rgba(0x0d0a14, 0.22));
            p.grid(&WAKING_DOOR, WAKING_DOOR_LEGEND);
        }
        Tile::Forest => forest_floor(&mut p),
        Tile::Marsh => marsh(&mut p),
        Tile::Bog => draw_bog(&mut p),
        Tile::Boardwalk => draw_boardwalk(&mut p),
        Tile::Snow => snow(&mut p),
        Tile::Ice => draw_ice(&mut p),
        Tile::Ash => ash(&mut p),
        Tile::Sand => sand(&mut p),
        Tile::Shallows if p.high_tide => draw_water(&mut p),
        Tile::Shallows => draw_shallows(&mut p),
        Tile::Dune => dune(&mut p),
        Tile::Quicksand => draw_quicksand(&mut p),
        Tile::Mirage if p.vanished => dune(&mut p),
        Tile::Mirage => draw_mirage(&mut p),
        Tile::Starstone => starstone(&mut p),
        Tile::Mycelium => mycelium(&mut p),
        Tile::Glowcap => {
            mycelium(&mut p);
            p.grid(&GLOWCAP, GLOWCAP_LEGEND);
        }
        Tile::Hollow => {
            if p.biome == Biome::Forest {
                forest_floor(&mut p)
            } else {
                mycelium(&mut p)
            }
            p.grid(&HOLLOW, HOLLOW_LEGEND);
        }
        Tile::Redrock => redrock(&mut p),
        Tile::Feygrass => feygrass(&mut p),
        Tile::Mirror => draw_mirror(&mut p),
        Tile::Metal => metal(&mut p),
        Tile::Plate => {
            metal(&mut p);
            p.rect(3, 3, 10, 10, rgb(0x8a6a1c));
            p.rect(4, 4, 8, 8, rgb(0xd4a017));
            p.rect(4, 4, 8, 1, rgb(0xfde68a));
            p.rect(7, 7, 2, 2, rgb(0x8a6a1c));
        }
        Tile::GateOpen if !p.gates_swapped => draw_open_gate(&mut p),
        Tile::GateShut if p.gates_swapped => draw_open_gate(&mut p),
        Tile::GateOpen | Tile::GateShut | Tile::ShutBars => draw_shut_gate(&mut p),
        Tile::StillPool => {
            draw_water(&mut p);
            // A few points of starlight in the reflection, though it's day overhead.
            for (x, y) in [(4u32, 5u32), (10, 4), (7, 9), (11, 11)] {
                p.rect(x, y, 1, 1, rgb(0xe0e7ff));
            }
        }
        Tile::Lava => draw_lava(&mut p),
        Tile::Road => draw_road(&mut p),
        Tile::Bridge => draw_bridge(&mut p),
        Tile::Water => draw_water(&mut p),
        Tile::Ruins => draw_ruins(&mut p),
        Tile::Wall => draw_wall(&mut p),
        Tile::Cave => draw_cave(&mut p),
        Tile::Tree => draw_tree(&mut p),
        Tile::Mountain => draw_mountain(&mut p),
    }

    if receives_shadow(tile) {
        draw_cast_shadows(&mut p);
    }
}

/// Tall structures and cliffs cast a drop shadow south and east (light comes from top-left).
fn casts_shadow(tile: Tile) -> bool {
    matches!(
        tile,
        Tile::HouseWall
            | Tile::InnDoor
            | Tile::ShopDoor
            | Tile::ForgeDoor
            | Tile::ArenaDoor
            | Tile::BankDoor
            | Tile::LibraryDoor
            | Tile::CottageDoor
            | Tile::Roof
            | Tile::Wall
            | Tile::Mountain
    )
}

/// Low terrain tiles receive cast shadows from adjacent tall structures.
fn receives_shadow(tile: Tile) -> bool {
    !casts_shadow(tile) && tile != Tile::Bridge
}

fn draw_cast_shadows(p: &mut Painter) {
    let n = casts_shadow(p.neighbor(0, -1));
    let w = casts_shadow(p.neighbor(-1, 0));
    let nw = casts_shadow(p.neighbor(-1, -1));
    if n {
        p.rect(0, 0, 16, 2, rgba(0x0d0a14, 0.30));
        p.rect(0, 2, 16, 2, rgba(0x0d0a14, 0.15));
    }
    if w {
        let top = if n { 2 } else { 0 };
        p.rect(0, top, 2, 16 - top, rgba(0x0d0a14, 0.18));
        p.rect(2, top, 1, 16 - top, rgba(0x0d0a14, 0.09));
    }
    if !n && !w && nw {
        p.rect(0, 0, 2, 2, rgba(0x0d0a14, 0.16));
    }
}

fn draw_fence(p: &mut Painter) {
    // A palisade in the snow stands in snow, one by the sea in sand; everywhere else, in grass.
    match p.biome {
        Biome::Snow => snow(p),
        Biome::Coast => sand(p),
        Biome::Desert => dune(p),
        Biome::Ash => ash(p),
        _ => grass(p),
    }
    let (rail, rail_hi, post, post_hi) = (rgb(0x8b5a2b), rgb(0xa36e3b), rgb(0x6b4423), rgb(0x85552d));
    let shadow = rgba(0x0d0a14, 0.22);
    let fence = |dx, dy| p.neighbor(dx, dy) == Tile::Fence;
    let horiz = fence(-1, 0) || fence(1, 0);
    let vert = fence(0, -1) || fence(0, 1);
    if horiz {
        p.rect(0, 12, 16, 1, shadow);
        p.rect(0, 6, 16, 1, rail_hi);
        p.rect(0, 7, 16, 1, rail);
        p.rect(0, 10, 16, 2, rail);
    }
    if vert {
        p.rect(11, 0, 1, 16, shadow);
        p.rect(6, 0, 1, 16, rail_hi);
        p.rect(7, 0, 1, 16, rail);
        p.rect(10, 0, 1, 16, rail);
    }
    p.rect(6, 12, 6, 2, shadow);
    p.rect(6, 5, 5, 7, post);
    p.rect(6, 5, 5, 1, post_hi);
    p.rect(6, 5, 1, 7, post_hi);
}

fn draw_roof(p: &mut Painter) {
    let (tile, shade, edge, lit) = (rgb(0xa0402e), rgb(0x7f3022), rgb(0x5e2318), rgb(0xc0583f));
    p.fill(tile);
    for (i, y) in (0..16).step_by(3).enumerate() {
        p.rect(0, y + 2, 16, 1, shade);
        let offset = if i % 2 == 0 { 2 } else { 6 };
        for x in (offset..16).step_by(8) {
            p.rect(x, y, 1, 2, shade);
            if hash(p.pos, y * 19 + x + 5).is_multiple_of(3) {
                p.rect(x + 1, y, 2, 1, rgb(0xb34b36));
            }
        }
    }
    if p.neighbor(0, -1) != Tile::Roof {
        p.rect(0, 0, 16, 2, lit);
        p.rect(0, 2, 16, 1, shade);
    }
    if p.neighbor(-1, 0) != Tile::Roof {
        p.rect(0, 0, 1, 16, edge);
    }
    if p.neighbor(1, 0) != Tile::Roof {
        p.rect(15, 0, 1, 16, edge);
    }
    p.rect(0, 14, 16, 1, shade);
    p.rect(0, 15, 16, 1, edge);
}

/// Timber-framed plaster, with beams along the edges of the building and a roof overhang shadow.
fn house_wall(p: &mut Painter) {
    let beam = rgb(0x5c3a1e);
    p.fill(rgb(0xe8dcc0));
    p.scatter(40, 6, 2, 1, rgb(0xdfd1b2));
    p.rect(0, 0, 16, 1, beam);
    p.rect(0, 1, 16, 2, rgba(0x1f140d, 0.24));
    p.rect(0, 14, 16, 2, rgb(0x78716c));
    p.rect(0, 14, 16, 1, rgb(0x918983));
    let is_wall = |t: Tile| {
        matches!(
            t,
            Tile::HouseWall
                | Tile::InnDoor
                | Tile::ShopDoor
                | Tile::ForgeDoor
                | Tile::ArenaDoor
                | Tile::BankDoor
                | Tile::LibraryDoor
                | Tile::CottageDoor
        )
    };
    if !is_wall(p.neighbor(-1, 0)) {
        p.rect(0, 0, 2, 14, beam);
    }
    if !is_wall(p.neighbor(1, 0)) {
        p.rect(14, 0, 2, 14, beam);
    }
}

fn draw_cobbles(p: &mut Painter) {
    let mortar = rgb(0x70695e);
    let shades = [rgb(0x8a8276), rgb(0x948c80), rgb(0x9d9589)];
    let hi = rgb(0xaba396);
    p.fill(mortar);
    for row in 0..4u32 {
        let y = row * 4;
        let offset = if row % 2 == 0 { 0 } else { 2 };
        for col in 0..4u32 {
            let x = (col * 4 + offset) % 16;
            let r = hash(p.pos, 300 + row * 7 + col * 13);
            let stone = shades[(r as usize) % shades.len()];
            let w = (16 - x).min(3);
            p.rect(x, y, w, 3, stone);
            if r.is_multiple_of(3) && w >= 2 {
                p.rect(x, y, w - 1, 1, hi);
            }
            if x + 3 > 16 {
                let wrap = (x + 3) - 16;
                p.rect(0, y, wrap, 3, stone);
            }
        }
    }

    // Soft curb fringe where cobbles meet lawn/grass, or snow up in the peaks.
    let (ground, (g_main, g_dark)) = match p.biome {
        Biome::Snow => (Some(Tile::Snow), (rgb(0xe8eef5), rgb(0xc9d6e4))),
        Biome::Coast => (Some(Tile::Sand), (rgb(0xe6d3a3), rgb(0xcdb787))),
        Biome::Desert => (Some(Tile::Dune), (rgb(0xe0b872), rgb(0xc99d58))),
        _ => (None, (rgb(0x5b9a35), rgb(0x4a8229))),
    };
    let is_grassy = |t: Tile| Some(t) == ground || matches!(t, Tile::Grass | Tile::Lawn | Tile::Flowers | Tile::FlowerBed | Tile::Fence);
    let (gn, gs, gw, ge) =
        (is_grassy(p.neighbor(0, -1)), is_grassy(p.neighbor(0, 1)), is_grassy(p.neighbor(-1, 0)), is_grassy(p.neighbor(1, 0)));
    for i in 0..16u32 {
        let r = hash(p.pos, 360 + i);
        let depth = if r.is_multiple_of(3) { 2 } else { 1 };
        let c = if (r >> 4).is_multiple_of(3) { g_dark } else { g_main };
        if gn && !(r >> 2).is_multiple_of(4) {
            p.rect(i, 0, 1, depth, c);
        }
        if gs && !(r >> 3).is_multiple_of(4) {
            p.rect(i, 16 - depth, 1, depth, c);
        }
        if gw && !(r >> 5).is_multiple_of(4) {
            p.rect(0, i, depth, 1, c);
        }
        if ge && !(r >> 6).is_multiple_of(4) {
            p.rect(16 - depth, i, depth, 1, c);
        }
    }
    if gn && gw {
        p.rect(0, 0, 2, 2, g_main);
    }
    if gn && ge {
        p.rect(14, 0, 2, 2, g_main);
    }
    if gs && gw {
        p.rect(0, 14, 2, 2, g_main);
    }
    if gs && ge {
        p.rect(14, 14, 2, 2, g_main);
    }
}

/// Ground colors used to softly blend a road's edges into whatever terrain borders it.
fn edge_ground_colors(neighbor: Tile, biome: Biome) -> (Color, Color) {
    match neighbor {
        Tile::Fence if biome == Biome::Snow => (rgb(0xe8eef5), rgb(0xc9d6e4)),
        Tile::Fence if biome == Biome::Coast => (rgb(0xe6d3a3), rgb(0xcdb787)),
        Tile::Sand => (rgb(0xe6d3a3), rgb(0xcdb787)),
        Tile::Shallows => (rgb(0xb9a47a), rgb(0x9c8a63)),
        Tile::Dune | Tile::Mirage => (rgb(0xe0b872), rgb(0xc99d58)),
        Tile::Quicksand => (rgb(0xb8925a), rgb(0x9a7746)),
        Tile::Starstone => (rgb(0x2e2440), rgb(0x221a31)),
        Tile::Mycelium | Tile::Glowcap => (rgb(0x3a3448), rgb(0x2c2738)),
        Tile::Redrock => (rgb(0xb4532a), rgb(0x8f3f1f)),
        Tile::Feygrass => (rgb(0x2f5a5a), rgb(0x234646)),
        Tile::Mirror => (rgb(0xc7d2fe), rgb(0xa5b4fc)),
        Tile::Metal | Tile::Plate => (rgb(0x5b5049), rgb(0x463d37)),
        Tile::Grass | Tile::Lawn | Tile::Flowers | Tile::FlowerBed | Tile::Fence => (rgb(0x5b9a35), rgb(0x4a8229)),
        Tile::Forest => (rgb(0x2f5d22), rgb(0x244a1a)),
        Tile::Ruins | Tile::Wall => (rgb(0x8a8580), rgb(0x6e6a65)),
        Tile::Cave => (rgb(0x3a2e28), rgb(0x2b211c)),
        Tile::Marsh => (rgb(0x4f6b3a), rgb(0x3d5530)),
        Tile::Bog => (rgb(0x4a3f2a), rgb(0x3b3222)),
        Tile::Snow | Tile::Ice => (rgb(0xe8eef5), rgb(0xc9d6e4)),
        Tile::Ash => (rgb(0x5f5955), rgb(0x47423f)),
        Tile::Lava => (rgb(0x7f1d1d), rgb(0xea580c)),
        Tile::Water => (rgb(0x93734a), rgb(0x755e3b)),
        Tile::Tree => match biome {
            Biome::Forest => (rgb(0x2f5d22), rgb(0x244a1a)),
            Biome::Ruins => (rgb(0x8a8580), rgb(0x6e6a65)),
            Biome::Marsh => (rgb(0x4f6b3a), rgb(0x3d5530)),
            Biome::Snow => (rgb(0xe8eef5), rgb(0xc9d6e4)),
            Biome::Ash => (rgb(0x5f5955), rgb(0x47423f)),
            Biome::Coast => (rgb(0xe6d3a3), rgb(0xcdb787)),
            Biome::Desert => (rgb(0xe0b872), rgb(0xc99d58)),
            Biome::Crater => (rgb(0x2e2440), rgb(0x221a31)),
            Biome::Fungal => (rgb(0x3a3448), rgb(0x2c2738)),
            Biome::Mesa => (rgb(0xb4532a), rgb(0x8f3f1f)),
            Biome::Fey => (rgb(0x2f5a5a), rgb(0x234646)),
            Biome::Machine => (rgb(0x5b5049), rgb(0x463d37)),
            _ => (rgb(0x5b9a35), rgb(0x4a8229)),
        },
        Tile::Mountain => match biome {
            Biome::Cavern => (rgb(0x3a2e28), rgb(0x2b211c)),
            Biome::Snow => (rgb(0xe8eef5), rgb(0xc9d6e4)),
            Biome::Ash => (rgb(0x5f5955), rgb(0x47423f)),
            Biome::Coast => (rgb(0xe6d3a3), rgb(0xcdb787)),
            Biome::Desert => (rgb(0xe0b872), rgb(0xc99d58)),
            Biome::Crater => (rgb(0x2e2440), rgb(0x221a31)),
            Biome::Fungal => (rgb(0x3a3448), rgb(0x2c2738)),
            Biome::Mesa => (rgb(0xb4532a), rgb(0x8f3f1f)),
            Biome::Fey => (rgb(0x2f5a5a), rgb(0x234646)),
            Biome::Machine => (rgb(0x5b5049), rgb(0x463d37)),
            _ => (rgb(0x6c6660), rgb(0x4e4944)),
        },
        _ => (rgb(0x93734a), rgb(0x7d613c)),
    }
}

fn draw_road(p: &mut Painter) {
    let is_path = |t: Tile| {
        matches!(
            t,
            Tile::Road
                | Tile::Bridge
                | Tile::Cobbles
                | Tile::Waystone
                | Tile::InnDoor
                | Tile::ShopDoor
                | Tile::ForgeDoor
                | Tile::ArenaDoor
                | Tile::BankDoor
                | Tile::LibraryDoor
                | Tile::CottageDoor
        )
    };
    let (tn, ts, tw, te) = (p.neighbor(0, -1), p.neighbor(0, 1), p.neighbor(-1, 0), p.neighbor(1, 0));
    let (n, s, w, e) = (is_path(tn), is_path(ts), is_path(tw), is_path(te));
    let (tnw, tne, tsw, tse) = (p.neighbor(-1, -1), p.neighbor(1, -1), p.neighbor(-1, 1), p.neighbor(1, 1));
    let (nw, ne, sw, se) = (is_path(tnw), is_path(tne), is_path(tsw), is_path(tse));

    let base = rgb(0xb89462);
    let shoulder = rgb(0x9a794d);
    p.fill(base);
    p.rect(3, 3, 10, 10, rgb(0xc09d6b));
    p.scatter(1, 8, 1, 1, rgb(0x93734a));
    p.scatter(2, 5, 2, 1, rgb(0xcfae7f));

    // Dirt shoulder + organic neighboring ground fringe on exposed cardinal edges.
    if !n {
        let (outer, accent) = edge_ground_colors(tn, p.biome);
        p.rect(0, 2, 16, 1, shoulder);
        for x in 0..16u32 {
            let r = hash(p.pos, 410 + x);
            let depth = 1 + (r % 2);
            p.rect(x, 0, 1, depth, if (r >> 3).is_multiple_of(3) { accent } else { outer });
        }
    }
    if !s {
        let (outer, accent) = edge_ground_colors(ts, p.biome);
        p.rect(0, 13, 16, 1, shoulder);
        for x in 0..16u32 {
            let r = hash(p.pos, 430 + x);
            let depth = 1 + (r % 2);
            p.rect(x, 16 - depth, 1, depth, if (r >> 3).is_multiple_of(3) { accent } else { outer });
        }
    }
    if !w {
        let (outer, accent) = edge_ground_colors(tw, p.biome);
        p.rect(2, 0, 1, 16, shoulder);
        for y in 0..16u32 {
            let r = hash(p.pos, 450 + y);
            let depth = 1 + (r % 2);
            p.rect(0, y, depth, 1, if (r >> 3).is_multiple_of(3) { accent } else { outer });
        }
    }
    if !e {
        let (outer, accent) = edge_ground_colors(te, p.biome);
        p.rect(13, 0, 1, 16, shoulder);
        for y in 0..16u32 {
            let r = hash(p.pos, 470 + y);
            let depth = 1 + (r % 2);
            p.rect(16 - depth, y, depth, 1, if (r >> 3).is_multiple_of(3) { accent } else { outer });
        }
    }

    // Rounded convex outer corners.
    if !n && !w {
        let (outer, _) = edge_ground_colors(tn, p.biome);
        p.rect(0, 0, 3, 2, outer);
        p.rect(0, 2, 2, 1, outer);
        p.rect(2, 2, 1, 1, shoulder);
    }
    if !n && !e {
        let (outer, _) = edge_ground_colors(tn, p.biome);
        p.rect(13, 0, 3, 2, outer);
        p.rect(14, 2, 2, 1, outer);
        p.rect(13, 2, 1, 1, shoulder);
    }
    if !s && !w {
        let (outer, _) = edge_ground_colors(ts, p.biome);
        p.rect(0, 14, 3, 2, outer);
        p.rect(0, 13, 2, 1, outer);
        p.rect(2, 13, 1, 1, shoulder);
    }
    if !s && !e {
        let (outer, _) = edge_ground_colors(ts, p.biome);
        p.rect(13, 14, 3, 2, outer);
        p.rect(14, 13, 2, 1, outer);
        p.rect(13, 13, 1, 1, shoulder);
    }

    // Concave inner corner tufts at road bends and plazas.
    if n && w && !nw {
        let (outer, _) = edge_ground_colors(tnw, p.biome);
        p.rect(0, 0, 2, 2, outer);
        p.rect(2, 0, 1, 1, shoulder);
        p.rect(0, 2, 1, 1, shoulder);
    }
    if n && e && !ne {
        let (outer, _) = edge_ground_colors(tne, p.biome);
        p.rect(14, 0, 2, 2, outer);
        p.rect(13, 0, 1, 1, shoulder);
        p.rect(15, 2, 1, 1, shoulder);
    }
    if s && w && !sw {
        let (outer, _) = edge_ground_colors(tsw, p.biome);
        p.rect(0, 14, 2, 2, outer);
        p.rect(2, 15, 1, 1, shoulder);
        p.rect(0, 13, 1, 1, shoulder);
    }
    if s && e && !se {
        let (outer, _) = edge_ground_colors(tse, p.biome);
        p.rect(14, 14, 2, 2, outer);
        p.rect(13, 15, 1, 1, shoulder);
        p.rect(15, 13, 1, 1, shoulder);
    }
}

fn draw_bridge(p: &mut Painter) {
    // Water peeks above and below the bridge deck.
    p.fill(rgb(0x2a66b8));
    p.rect(0, 14, 16, 2, rgba(0x0d0a14, 0.35));

    // Wooden planks.
    p.rect(0, 2, 16, 12, rgb(0x9a6a3a));
    for x in (3..SIZE as u32).step_by(4) {
        p.rect(x, 2, 1, 12, rgb(0x6b4423));
        if x >= 2 {
            p.rect(x - 2, 4, 1, 8, rgb(0xaa7745));
        }
    }

    // Top and bottom railings with posts.
    p.rect(0, 1, 16, 1, rgb(0xb37e47));
    p.rect(0, 2, 16, 1, rgb(0x5c3a1e));
    p.rect(0, 13, 16, 1, rgb(0x7c4e27));
    p.rect(0, 14, 16, 1, rgb(0x4a2e17));
    for x in [1, 7, 13] {
        p.rect(x, 1, 2, 2, rgb(0x4a2e17));
        p.rect(x, 12, 2, 3, rgb(0x4a2e17));
    }
}

fn draw_water(p: &mut Painter) {
    let is_water = |t: Tile| matches!(t, Tile::Water | Tile::Bridge | Tile::StillPool);
    let (n, s, w, e) = (is_water(p.neighbor(0, -1)), is_water(p.neighbor(0, 1)), is_water(p.neighbor(-1, 0)), is_water(p.neighbor(1, 0)));
    let (nw, ne, sw, se) =
        (is_water(p.neighbor(-1, -1)), is_water(p.neighbor(1, -1)), is_water(p.neighbor(-1, 1)), is_water(p.neighbor(1, 1)));

    let ruins_basin = p.biome == Biome::Ruins;
    let (deep, shallow, ripple, sparkle) = if ruins_basin {
        (rgb(0x235aa6), rgb(0x316ec2), rgb(0x4c86cf), rgb(0x8ab9eb))
    } else {
        (rgb(0x2a66b8), rgb(0x4282d6), rgb(0x568ed8), rgb(0x9cc3f0))
    };

    p.fill(deep);
    p.scatter(1, 4, 3, 1, ripple);
    p.scatter(2, 2, 1, 1, sparkle);

    // Shallow water band along exposed banks.
    if !n {
        p.rect(0, 2, 16, 3, shallow);
    }
    if !s {
        p.rect(0, 12, 16, 2, shallow);
    }
    if !w {
        p.rect(2, 0, 2, 16, shallow);
    }
    if !e {
        p.rect(12, 0, 2, 16, shallow);
    }

    let (land, bank, rim) = if ruins_basin {
        (rgb(0x8a8580), rgb(0x6e6a65), rgb(0x4b4743))
    } else {
        let land = match p.biome {
            Biome::Forest => rgb(0x2f5d22),
            Biome::Cavern => rgb(0x3a2e28),
            Biome::Marsh => rgb(0x4f6b3a),
            Biome::Snow => rgb(0xe8eef5),
            Biome::Ash => rgb(0x5f5955),
            Biome::Coast => rgb(0xe6d3a3),
            Biome::Desert => rgb(0xe0b872),
            Biome::Crater => rgb(0x2e2440),
            Biome::Fungal => rgb(0x3a3448),
            Biome::Mesa => rgb(0xb4532a),
            Biome::Fey => rgb(0x2f5a5a),
            Biome::Machine => rgb(0x5b5049),
            _ => rgb(0x5b9a35),
        };
        (land, rgb(0xa68b5b), rgb(0x755e3b))
    };

    // Cardinal banks / carved basin edges.
    if !n {
        p.rect(0, 0, 16, 1, land);
        p.rect(0, 1, 16, 1, if ruins_basin { rgb(0xa39d96) } else { bank });
        p.rect(0, 2, 16, 1, rim);
        if ruins_basin {
            p.rect(0, 3, 16, 1, rgba(0x0d0a14, 0.25));
        } else {
            for x in 0..16u32 {
                if hash(p.pos, 510 + x).is_multiple_of(4) {
                    p.rect(x, 3, 2.min(16 - x), 1, rgb(0x8abdf2));
                }
            }
        }
    }
    if !s {
        p.rect(0, 15, 16, 1, land);
        p.rect(0, 14, 16, 1, bank);
        p.rect(0, 13, 16, 1, rim);
    }
    if !w {
        p.rect(0, 0, 1, 16, land);
        p.rect(1, 0, 1, 16, if ruins_basin { rgb(0x9b958e) } else { bank });
        p.rect(2, 0, 1, 16, rim);
    }
    if !e {
        p.rect(15, 0, 1, 16, land);
        p.rect(14, 0, 1, 16, bank);
        p.rect(13, 0, 1, 16, rim);
    }

    // Rounded convex outer corners (e.g., pond corners).
    if !n && !w {
        p.rect(0, 0, 4, 2, land);
        p.rect(0, 2, 2, 2, land);
        p.rect(2, 2, 2, 1, bank);
        p.rect(2, 3, 1, 1, bank);
        p.rect(3, 3, 1, 1, rim);
    }
    if !n && !e {
        p.rect(12, 0, 4, 2, land);
        p.rect(14, 2, 2, 2, land);
        p.rect(12, 2, 2, 1, bank);
        p.rect(13, 3, 1, 1, bank);
        p.rect(12, 3, 1, 1, rim);
    }
    if !s && !w {
        p.rect(0, 14, 4, 2, land);
        p.rect(0, 12, 2, 2, land);
        p.rect(2, 13, 2, 1, bank);
        p.rect(2, 12, 1, 1, bank);
        p.rect(3, 12, 1, 1, rim);
    }
    if !s && !e {
        p.rect(12, 14, 4, 2, land);
        p.rect(14, 12, 2, 2, land);
        p.rect(12, 13, 2, 1, bank);
        p.rect(13, 12, 1, 1, bank);
        p.rect(12, 12, 1, 1, rim);
    }

    // Rounded concave inner corner notches.
    if n && w && !nw {
        p.rect(0, 0, 1, 1, land);
        p.rect(1, 0, 1, 1, bank);
        p.rect(0, 1, 1, 1, bank);
        p.rect(2, 0, 1, 1, rim);
        p.rect(1, 1, 1, 1, rim);
        p.rect(0, 2, 1, 1, rim);
        p.rect(2, 1, 1, 1, shallow);
        p.rect(1, 2, 1, 1, shallow);
    }
    if n && e && !ne {
        p.rect(15, 0, 1, 1, land);
        p.rect(14, 0, 1, 1, bank);
        p.rect(15, 1, 1, 1, bank);
        p.rect(13, 0, 1, 1, rim);
        p.rect(14, 1, 1, 1, rim);
        p.rect(15, 2, 1, 1, rim);
        p.rect(13, 1, 1, 1, shallow);
        p.rect(14, 2, 1, 1, shallow);
    }
    if s && w && !sw {
        p.rect(0, 15, 1, 1, land);
        p.rect(1, 15, 1, 1, bank);
        p.rect(0, 14, 1, 1, bank);
        p.rect(2, 15, 1, 1, rim);
        p.rect(1, 14, 1, 1, rim);
        p.rect(0, 13, 1, 1, rim);
        p.rect(2, 14, 1, 1, shallow);
        p.rect(1, 13, 1, 1, shallow);
    }
    if s && e && !se {
        p.rect(15, 15, 1, 1, land);
        p.rect(14, 15, 1, 1, bank);
        p.rect(15, 14, 1, 1, bank);
        p.rect(13, 15, 1, 1, rim);
        p.rect(14, 14, 1, 1, rim);
        p.rect(15, 13, 1, 1, rim);
        p.rect(13, 14, 1, 1, shallow);
        p.rect(14, 13, 1, 1, shallow);
    }

    // Shadow cast onto the river beneath a bridge.
    if p.neighbor(0, -1) == Tile::Bridge {
        p.rect(0, 0, 16, 2, rgba(0x0d0a14, 0.32));
        p.rect(0, 2, 16, 1, rgba(0x0d0a14, 0.16));
    }
}

fn draw_ruins(p: &mut Painter) {
    let base = match hash(p.pos, 600) % 3 {
        0 => rgb(0x8a8580),
        1 => rgb(0x847f7a),
        _ => rgb(0x908b85),
    };
    p.fill(base);
    let seam = rgb(0x6e6a65);
    p.rect(0, 7, 16, 1, seam);
    p.rect(0, 15, 16, 1, seam);
    p.rect(4, 0, 1, 7, seam);
    p.rect(12, 8, 1, 7, seam);
    p.scatter(1, 2, 1, 1, rgb(0x5f5a55));
    p.scatter(2, 2, 1, 1, rgb(0x6b7f45));

    // Extra moss creeping along adjacent ruin walls and water basins.
    let damp = |t: Tile| matches!(t, Tile::Wall | Tile::Water);
    let moss = rgb(0x5c723b);
    if damp(p.neighbor(0, -1)) {
        for x in 0..16u32 {
            if hash(p.pos, 620 + x).is_multiple_of(5) {
                p.rect(x, 0, 1, 2, moss);
            }
        }
    }
    if damp(p.neighbor(0, 1)) {
        for x in 0..16u32 {
            if hash(p.pos, 640 + x).is_multiple_of(5) {
                p.rect(x, 14, 1, 2, moss);
            }
        }
    }
}

fn draw_wall(p: &mut Painter) {
    // In the Rustworks, walls are riveted iron.
    if p.biome == Biome::Machine {
        p.fill(rgb(0x3a3532));
        p.rect(0, 0, 16, 2, rgb(0x57504a));
        p.rect(0, 14, 16, 2, rgb(0x2a2624));
        for x in [2u32, 7, 12] {
            p.rect(x, 4, 2, 2, rgb(0x8a8079));
            p.rect(x, 10, 2, 2, rgb(0x8a8079));
        }
        p.scatter(106, 2, 3, 2, rgb(0x9a4a22));
        return;
    }
    let (n, s, w, e) =
        (p.neighbor(0, -1) == Tile::Wall, p.neighbor(0, 1) == Tile::Wall, p.neighbor(-1, 0) == Tile::Wall, p.neighbor(1, 0) == Tile::Wall);
    p.fill(rgb(0x58534d));
    let mortar = rgb(0x3e3a36);
    for band in 0..4u32 {
        p.rect(0, band * 4 + 3, 16, 1, mortar);
        let offsets = if band % 2 == 0 { [4, 12] } else { [0, 8] };
        for x in offsets {
            p.rect(x, band * 4, 1, 3, mortar);
            if hash(p.pos, 700 + band * 11 + x).is_multiple_of(3) {
                let bx = (x + 1).min(13);
                p.rect(bx, band * 4, 3.min(16 - bx), 3, rgb(0x635d56));
            }
        }
    }
    if !n {
        p.rect(0, 0, 16, 1, rgb(0x8e8880));
        p.rect(0, 1, 16, 1, rgb(0x736d66));
        p.rect(0, 2, 16, 1, rgb(0x47433e));
    }
    if !s {
        p.rect(0, 14, 16, 1, rgb(0x44403b));
        p.rect(0, 15, 16, 1, rgb(0x322f2b));
        p.scatter(75, 2, 2, 1, rgb(0x5c723b));
    }
    if !w {
        p.rect(0, 0, 1, 16, rgb(0x3b3733));
        if n {
            p.rect(1, 0, 1, 16, rgb(0x6d6760));
        }
    }
    if !e {
        p.rect(15, 0, 1, 16, rgb(0x3b3733));
    }
}

fn draw_cave(p: &mut Painter) {
    p.fill(rgb(0x3a2e28));
    p.scatter(1, 10, 1, 1, rgb(0x2b211c));
    p.scatter(2, 6, 1, 1, rgb(0x4d3e35));
    p.scatter(5, 2, 2, 1, rgb(0x453830));

    // Soft ambient darkening where the cavern floor meets rock walls.
    let (wall_s, wall_e) = (p.neighbor(0, 1) == Tile::Mountain, p.neighbor(1, 0) == Tile::Mountain);
    if wall_s {
        p.rect(0, 15, 16, 1, rgba(0x0d0a14, 0.25));
    }
    if wall_e {
        p.rect(15, 0, 1, 16, rgba(0x0d0a14, 0.20));
    }

    // Occasional glowing cyan crystal with a soft light halo.
    if hash(p.pos, 3).is_multiple_of(4) {
        let r = hash(p.pos, 4 * 64);
        let x = 2 + r % 12;
        let y = 2 + (r >> 8) % 11;
        p.rect(
            x.saturating_sub(2),
            y.saturating_sub(1),
            5.min(16 - x.saturating_sub(2)),
            4.min(16 - y.saturating_sub(1)),
            rgba(0x67e8f9, 0.14),
        );
        p.rect(x.saturating_sub(1), y, 3.min(16 - x.saturating_sub(1)), 2.min(16 - y), rgba(0x67e8f9, 0.24));
        p.rect(x, y, 1, 2, rgb(0x67e8f9));
        p.rect(x, y, 1, 1, rgb(0xcffafe));
    }
}

fn draw_tree(p: &mut Painter) {
    let flipped = hash(p.pos, 77).is_multiple_of(2);
    match p.biome {
        Biome::Forest => {
            forest_floor(p);
            p.grid_flipped(&PINE, TREE_LEGEND, flipped);
        }
        Biome::Ruins => {
            draw_ruins(p);
            p.grid_flipped(&OAK, TREE_LEGEND, flipped);
        }
        // Dead, moss-hung snags rise out of the marsh.
        Biome::Marsh => {
            marsh(p);
            p.grid_flipped(&SNAG, SNAG_LEGEND, flipped);
        }
        // Snow-laden pines up in the peaks.
        Biome::Snow => {
            snow(p);
            p.grid_flipped(&PINE, SNOWY_TREE_LEGEND, flipped);
        }
        // Burnt-out snags, still smouldering.
        Biome::Ash => {
            ash(p);
            p.grid_flipped(&SNAG, CHARRED_LEGEND, flipped);
        }
        // Palms lean over the beach.
        Biome::Coast => {
            sand(p);
            p.grid_flipped(&PALM, PALM_LEGEND, flipped);
        }
        // Cacti stand in the dunes.
        Biome::Desert => {
            dune(p);
            p.grid_flipped(&CACTUS, CACTUS_LEGEND, flipped);
        }
        // Silver birches around the fey lake.
        Biome::Fey => {
            feygrass(p);
            p.grid_flipped(&OAK, BIRCH_LEGEND, flipped);
        }
        // Dead, wind-bleached scrub on the mesa.
        Biome::Mesa => {
            redrock(p);
            p.grid_flipped(&SNAG, DRY_SNAG_LEGEND, flipped);
        }
        // Giant mushrooms tower over the cave floor.
        Biome::Fungal => {
            mycelium(p);
            p.grid_flipped(&MUSHROOM, MUSHROOM_LEGEND, flipped);
        }
        // Glowing crystal spires grow out of the crater floor.
        Biome::Crater => {
            starstone(p);
            p.grid_flipped(&SPIRE, SPIRE_LEGEND, flipped);
        }
        _ => {
            grass(p);
            p.grid_flipped(&OAK, TREE_LEGEND, flipped);
        }
    }
}

fn draw_mountain(p: &mut Painter) {
    if matches!(p.biome, Biome::Cavern | Biome::Fungal) {
        draw_cavern_wall(p);
        return;
    }

    // Outdoor peaks rise over the biome's ground when exposed on the north side,
    // or merge into solid ridge rock when stacked behind another mountain row.
    if p.neighbor(0, -1) == Tile::Mountain {
        // Solid rock behind the ridge line: red sandstone on the mesa, grey stone everywhere else.
        p.fill(if p.biome == Biome::Mesa { rgb(0x7a3318) } else { rgb(0x5e5954) });
    } else {
        match p.biome {
            Biome::Forest => forest_floor(p),
            Biome::Ruins => draw_ruins(p),
            Biome::Marsh => marsh(p),
            Biome::Snow => snow(p),
            Biome::Ash => ash(p),
            Biome::Coast => sand(p),
            Biome::Desert => dune(p),
            Biome::Crater => starstone(p),
            Biome::Mesa => redrock(p),
            Biome::Machine => metal(p),
            _ => grass(p),
        }
    }
    let flipped = hash(p.pos, 83).is_multiple_of(2);
    // Basalt with glowing embers in the wastes, sandstone by the sea, snow-capped rock everywhere else.
    let legend = match p.biome {
        Biome::Ash => BASALT_LEGEND,
        Biome::Coast | Biome::Desert => SANDSTONE_LEGEND,
        Biome::Mesa => MESA_LEGEND,
        Biome::Machine => SCRAP_LEGEND,
        Biome::Crater => OBSIDIAN_LEGEND,
        _ => MOUNTAIN_LEGEND,
    };
    p.grid_flipped(&MOUNTAIN, legend, flipped);
    if p.neighbor(0, 1) != Tile::Mountain {
        p.scatter(88, 4, 2, 1, rgb(0x57524c));
    }
}

/// Craggy underground cliff walls for Troll Caverns.
fn draw_cavern_wall(p: &mut Painter) {
    let is_rock = |t: Tile| t == Tile::Mountain;
    let (n, s, w, e) = (is_rock(p.neighbor(0, -1)), is_rock(p.neighbor(0, 1)), is_rock(p.neighbor(-1, 0)), is_rock(p.neighbor(1, 0)));

    let (top, crevice, hi) = (rgb(0x4b423c), rgb(0x362f2a), rgb(0x635850));
    let floor = rgb(0x3a2e28);
    p.fill(top);
    p.scatter(81, 8, 2, 1, crevice);
    p.scatter(82, 5, 2, 1, hi);

    // Southern exposed face shows a layered rocky cliff dropping down to the cavern floor.
    if !s {
        p.rect(0, 6, 16, 1, rgb(0x6e625a));
        p.rect(0, 7, 16, 7, rgb(0x3b332e));
        for x in 0..16u32 {
            let r = hash(p.pos, 840 + x);
            if r.is_multiple_of(3) {
                p.rect(x, 7, 1, 7, rgb(0x2d2622));
            } else if r.is_multiple_of(5) {
                p.rect(x, 8, 1, 4, rgb(0x4e443d));
            }
        }
        p.rect(0, 14, 16, 2, rgb(0x26201c));
    }
    if !n {
        p.rect(0, 0, 16, 1, rgb(0x2c2521));
        p.rect(0, 1, 16, 1, hi);
    }
    if !w {
        p.rect(0, 0, 1, 16, rgb(0x2c2521));
        p.rect(1, 1, 1, 14, hi);
    }
    if !e {
        p.rect(15, 0, 1, 16, rgb(0x26201c));
        p.rect(14, 1, 1, 14, crevice);
    }

    // Round off convex rock pillar corners so chambers feel organically carved.
    if !n && !w {
        p.rect(0, 0, 2, 2, floor);
        p.rect(2, 0, 1, 1, floor);
        p.rect(0, 2, 1, 1, floor);
    }
    if !n && !e {
        p.rect(14, 0, 2, 2, floor);
        p.rect(13, 0, 1, 1, floor);
        p.rect(15, 2, 1, 1, floor);
    }
    if !s && !w {
        p.rect(0, 14, 2, 2, floor);
    }
    if !s && !e {
        p.rect(14, 14, 2, 2, floor);
    }
}

fn draw_waystone(p: &mut Painter) {
    let cardinals = [p.neighbor(0, -1), p.neighbor(0, 1), p.neighbor(-1, 0), p.neighbor(1, 0)];
    let cobble_count = cardinals.iter().filter(|&&t| t == Tile::Cobbles).count();
    let road_count = cardinals.iter().filter(|&&t| t == Tile::Road).count();
    let boardwalk_count = cardinals.iter().filter(|&&t| t == Tile::Boardwalk).count();

    if cobble_count >= 2 {
        draw_cobbles(p);
    } else if road_count >= 2 {
        draw_road(p);
    } else if boardwalk_count >= 2 {
        draw_boardwalk(p);
    } else {
        match p.biome {
            Biome::Forest => forest_floor(p),
            Biome::Ruins => draw_ruins(p),
            Biome::Cavern => draw_cave(p),
            Biome::Meadow => grass(p),
            Biome::Marsh => marsh(p),
            Biome::Snow => snow(p),
            Biome::Ash => ash(p),
            Biome::Coast => sand(p),
            Biome::Desert => dune(p),
            Biome::Crater => starstone(p),
            Biome::Fungal => mycelium(p),
            Biome::Mesa => redrock(p),
            Biome::Fey => feygrass(p),
            Biome::Machine => metal(p),
        }
    }
    // Small oval stone dais beneath the waystone.
    p.rect(3, 12, 10, 3, rgb(0x6e6a65));
    p.rect(4, 11, 8, 4, rgb(0x8a8580));
    p.grid(&WAYSTONE, WAYSTONE_LEGEND);
}

fn grass(p: &mut Painter) {
    p.fill(rgb(0x5b9a35));
    p.scatter(10, 10, 1, 2, rgb(0x4a8229));
    p.scatter(11, 5, 1, 1, rgb(0x74b84a));
}

/// Pale beach sand, with ripples, pebbles and the odd shell.
fn sand(p: &mut Painter) {
    p.fill(rgb(0xe6d3a3));
    p.scatter(70, 6, 3, 1, rgb(0xd6c08f));
    p.scatter(71, 4, 1, 1, rgb(0xf4e7c3));
    p.scatter(72, 2, 1, 1, rgb(0xa8916a));
    if hash(p.pos, 73).is_multiple_of(5) {
        p.scatter(74, 1, 2, 1, rgb(0xf9d5c9));
    }
}

/// Tide flats at low tide: dark wet sand, rippled by the water, with pools left behind.
fn draw_shallows(p: &mut Painter) {
    p.fill(rgb(0xb9a47a));
    p.scatter(75, 5, 4, 1, rgb(0xa8936b));
    p.scatter(76, 2, 3, 2, rgb(0x6f9fc4));
    p.scatter(77, 3, 1, 1, rgb(0xd7e8f5));
    if hash(p.pos, 78).is_multiple_of(4) {
        p.scatter(79, 1, 2, 1, rgb(0xe07b5f));
    }
}

/// The crater floor: dark violet rock, flecked with specks of fallen starlight.
fn starstone(p: &mut Painter) {
    p.fill(rgb(0x2e2440));
    p.scatter(90, 6, 2, 1, rgb(0x241c33));
    p.scatter(91, 3, 1, 1, rgb(0x433660));
    p.scatter(92, 2, 1, 1, rgb(0xc4b5fd));
    if hash(p.pos, 93).is_multiple_of(4) {
        p.scatter(94, 1, 1, 1, rgb(0xfef3c7));
    }
}

/// The Rustworks' iron floor: riveted plates, streaked with rust.
fn metal(p: &mut Painter) {
    p.fill(rgb(0x5b5049));
    p.rect(0, 0, 16, 1, rgb(0x463d37));
    p.rect(0, 0, 1, 16, rgb(0x463d37));
    for (x, y) in [(2u32, 2u32), (13, 2), (2, 13), (13, 13)] {
        p.rect(x, y, 1, 1, rgb(0x8a8079));
    }
    p.scatter(107, 3, 3, 2, rgb(0x9a4a22));
    p.scatter(108, 3, 1, 1, rgb(0xb8622f));
}

/// An open gate: its bars drawn up into the frame, leaving a slot in the floor.
fn draw_open_gate(p: &mut Painter) {
    metal(p);
    p.rect(0, 0, 16, 3, rgb(0x2a2624));
    p.rect(1, 13, 14, 1, rgb(0x2a2624));
}

/// A shut gate: thick iron bars from floor to ceiling.
fn draw_shut_gate(p: &mut Painter) {
    metal(p);
    p.rect(0, 0, 16, 2, rgb(0x2a2624));
    for x in [1u32, 5, 9, 13] {
        p.rect(x, 1, 2, 15, rgb(0x2a2624));
        p.rect(x, 1, 1, 15, rgb(0x6b625b));
    }
    p.rect(0, 7, 16, 2, rgb(0x3a3532));
}

/// Moonlit grass by the fey lake, blue-green and faintly glimmering.
fn feygrass(p: &mut Painter) {
    p.fill(rgb(0x2f5a5a));
    p.scatter(101, 8, 1, 2, rgb(0x234646));
    p.scatter(102, 4, 1, 1, rgb(0x4b8080));
    if hash(p.pos, 103).is_multiple_of(3) {
        p.scatter(104, 1, 1, 1, rgb(0xe0e7ff));
    }
}

/// Flagstones of mirror glass, reflecting a starry sky that isn't there.
fn draw_mirror(p: &mut Painter) {
    p.fill(rgb(0x9fb0e8));
    p.rect(0, 0, 16, 1, rgb(0x6b7bbf));
    p.rect(0, 0, 1, 16, rgb(0x6b7bbf));
    p.rect(8, 0, 1, 16, rgb(0x7a89c9));
    p.rect(0, 8, 16, 1, rgb(0x7a89c9));
    // A diagonal sheen across each pane.
    for i in 0..5u32 {
        p.rect(2 + i, 6 - i, 1, 1, rgb(0xe0e7ff));
        p.rect(10 + i, 14 - i, 1, 1, rgb(0xe0e7ff));
    }
    p.scatter(105, 2, 1, 1, rgb(0xffffff));
}

/// The mesa's windswept red rock, streaked and cracked.
fn redrock(p: &mut Painter) {
    p.fill(rgb(0xb4532a));
    p.scatter(98, 5, 4, 1, rgb(0x9a4522));
    p.scatter(99, 3, 2, 1, rgb(0xd0703f));
    p.scatter(100, 3, 1, 1, rgb(0x7c3518));
}

/// Glowcap Hollow's floor: dark earth woven with pale threads of fungus.
fn mycelium(p: &mut Painter) {
    p.fill(rgb(0x3a3448));
    p.scatter(95, 5, 3, 1, rgb(0x2c2738));
    p.scatter(96, 4, 2, 1, rgb(0x6b6480));
    p.scatter(97, 2, 1, 1, rgb(0x99f6e4));
}

/// Warm, wind-rippled desert sand.
fn dune(p: &mut Painter) {
    p.fill(rgb(0xe0b872));
    // Ripples blown by the wind, in curving rows.
    for row in 0..3u32 {
        let y = 3 + row * 5 + hash(p.pos, 80 + row) % 2;
        let x = hash(p.pos, 83 + row) % 6;
        p.rect(x, y, 8, 1, rgb(0xc99d58));
        p.rect(x + 8, y.saturating_sub(1), 3.min(16 - (x + 8)), 1, rgb(0xc99d58));
    }
    p.scatter(86, 4, 1, 1, rgb(0xf0d49a));
}

/// Quicksand: darker, glistening sand that swirls in toward the middle of the pit.
fn draw_quicksand(p: &mut Painter) {
    p.fill(rgb(0xb8925a));
    p.scatter(87, 4, 3, 1, rgb(0x9a7746));
    p.scatter(88, 3, 1, 1, rgb(0xd9b77c));
    // A swirl ring.
    p.rect(4, 5, 8, 1, rgb(0xa1814e));
    p.rect(3, 6, 1, 4, rgb(0xa1814e));
    p.rect(12, 6, 1, 4, rgb(0xa1814e));
    p.rect(4, 10, 8, 1, rgb(0xa1814e));
    p.rect(7, 7, 2, 2, rgb(0x8a6a3e));
}

/// A mirage: a waystone shimmering in the heat haze, slightly see-through and wavering.
fn draw_mirage(p: &mut Painter) {
    dune(p);
    p.grid(&WAYSTONE, MIRAGE_LEGEND);
    // Heat-haze lines rippling across it.
    for y in [4u32, 9, 13] {
        let x = hash(p.pos, 89 + y) % 4;
        p.rect(x, y, 10, 1, rgba(0xfff7e0, 0.35));
    }
}

/// Grey ash over cinders, with the odd ember still glowing.
fn ash(p: &mut Painter) {
    p.fill(rgb(0x5f5955));
    p.scatter(60, 8, 1, 1, rgb(0x47423f));
    p.scatter(61, 4, 2, 1, rgb(0x726b66));
    if hash(p.pos, 62).is_multiple_of(3) {
        p.scatter(63, 1, 1, 1, rgb(0xf97316));
    }
}

/// Molten rock: churning orange under a cracked dark crust, glowing brighter at its banks.
fn draw_lava(p: &mut Painter) {
    p.fill(rgb(0xdc2626));
    p.scatter(64, 5, 3, 2, rgb(0xf97316));
    p.scatter(65, 3, 2, 1, rgb(0xfde047));
    p.scatter(66, 3, 3, 1, rgb(0x7f1d1d));
    let bank = |t: Tile| t != Tile::Lava;
    let (crust, glow) = (rgb(0x3a2a26), rgb(0xfb923c));
    if bank(p.neighbor(0, -1)) {
        p.rect(0, 0, 16, 1, crust);
        p.rect(0, 1, 16, 1, glow);
    }
    if bank(p.neighbor(0, 1)) {
        p.rect(0, 15, 16, 1, crust);
        p.rect(0, 14, 16, 1, glow);
    }
    if bank(p.neighbor(-1, 0)) {
        p.rect(0, 0, 1, 16, crust);
        p.rect(1, 0, 1, 16, glow);
    }
    if bank(p.neighbor(1, 0)) {
        p.rect(15, 0, 1, 16, crust);
        p.rect(14, 0, 1, 16, glow);
    }
}

/// Wind-packed snow with soft blue shadows and the odd glint.
fn snow(p: &mut Painter) {
    p.fill(rgb(0xe8eef5));
    p.scatter(50, 6, 3, 1, rgb(0xd3deea));
    p.scatter(51, 4, 1, 1, rgb(0xc3d3e6));
    p.scatter(52, 3, 1, 1, rgb(0xffffff));
}

/// A frozen lake: smooth blue ice with cracks and glints, frosted where it meets the shore.
fn draw_ice(p: &mut Painter) {
    p.fill(rgb(0x9cc9e6));
    p.scatter(53, 2, 4, 1, rgb(0xb7daf0));
    p.scatter(54, 3, 1, 1, rgb(0xe0f2ff));
    // A hairline crack running across some tiles.
    if hash(p.pos, 55).is_multiple_of(3) {
        let r = hash(p.pos, 56);
        let (mut x, mut y) = (r % 8, 4 + (r >> 8) % 8);
        for i in 0..7 {
            p.rect(x, y, 2, 1, rgb(0x7fb0d6));
            x = (x + 2).min(14);
            y = if (r >> (i + 16)) & 1 == 0 { y.saturating_sub(1) } else { (y + 1).min(15) };
        }
    }
    let frost = rgb(0xd6e8f5);
    let shore = |t: Tile| t != Tile::Ice;
    if shore(p.neighbor(0, -1)) {
        p.rect(0, 0, 16, 2, frost);
    }
    if shore(p.neighbor(0, 1)) {
        p.rect(0, 14, 16, 2, frost);
    }
    if shore(p.neighbor(-1, 0)) {
        p.rect(0, 0, 2, 16, frost);
    }
    if shore(p.neighbor(1, 0)) {
        p.rect(14, 0, 2, 16, frost);
    }
}

/// Soggy olive grass with reed tufts and little puddles.
fn marsh(p: &mut Painter) {
    p.fill(rgb(0x4f6b3a));
    p.scatter(44, 8, 1, 1, rgb(0x3d5530));
    p.scatter(45, 4, 1, 3, rgb(0x7c8f4a));
    p.scatter(46, 2, 2, 1, rgb(0x5a7a6a));
}

/// Dark sucking mud with murky pools and the odd bubble. Its edges fray into the marsh around it.
fn draw_bog(p: &mut Painter) {
    p.fill(rgb(0x4a3f2a));
    p.scatter(40, 3, 3, 2, rgb(0x3b5a4a));
    p.scatter(41, 6, 1, 1, rgb(0x5e5036));
    p.scatter(42, 2, 1, 1, rgb(0x8fae8a));
    let (grass, reed) = (rgb(0x4f6b3a), rgb(0x3d5530));
    let sides = [(0, -1), (0, 1), (-1, 0), (1, 0)].map(|(dx, dy)| p.neighbor(dx, dy) == Tile::Marsh);
    for i in 0..16u32 {
        let r = hash(p.pos, 480 + i);
        let color = if r.is_multiple_of(3) { reed } else { grass };
        if r.is_multiple_of(2) {
            continue;
        }
        if sides[0] {
            p.rect(i, 0, 1, 1, color);
        }
        if sides[1] {
            p.rect(i, 15, 1, 1, color);
        }
        if sides[2] {
            p.rect(0, i, 1, 1, color);
        }
        if sides[3] {
            p.rect(15, i, 1, 1, color);
        }
    }
}

/// Weathered planks on stilts. Boards run across the direction of travel.
fn draw_boardwalk(p: &mut Painter) {
    let along = |t: Tile| matches!(t, Tile::Boardwalk | Tile::Waystone);
    let vertical = (along(p.neighbor(0, -1)) || along(p.neighbor(0, 1))) && !(along(p.neighbor(-1, 0)) || along(p.neighbor(1, 0)));
    marsh(p);
    let (plank, seam, lit, post) = (rgb(0x8a6a42), rgb(0x5c4a30), rgb(0x9c7a4e), rgb(0x3f3222));
    if vertical {
        p.rect(2, 0, 12, 16, plank);
        for y in (3..SIZE as u32).step_by(4) {
            p.rect(2, y, 12, 1, seam);
            p.rect(3, y - 2, 4, 1, lit);
        }
        p.rect(1, 0, 1, 16, post);
        p.rect(14, 0, 1, 16, post);
    } else {
        p.rect(0, 2, 16, 12, plank);
        for x in (3..SIZE as u32).step_by(4) {
            p.rect(x, 2, 1, 12, seam);
            p.rect(x - 2, 3, 1, 4, lit);
        }
        p.rect(0, 1, 16, 1, post);
        p.rect(0, 14, 16, 1, post);
    }
    p.scatter(43, 3, 1, 1, post);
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

/// The pine, with its lit needles buried under snow.
const SNOWY_TREE_LEGEND: Legend = &[
    ('G', rgb(0xf8fafc)), // snow on the boughs
    ('g', rgb(0x2f5d3a)), // needles
    ('d', rgb(0x1f3d2a)), // shaded needles
    ('t', rgb(0x5c4033)), // trunk
    ('T', rgb(0x3f2a20)), // trunk shadow
    ('s', rgb(0xb8c7d9)), // blue shadow on the snow
];

/// The snag, burnt black with embers in its cracks.
/// Dead scrub on the mesa, bleached by sun and wind.
/// Silver birches: pale silver-green leaves on white bark.
/// Heaps of rusted scrap, where other zones have rock.
const SCRAP_LEGEND: Legend = &[
    ('r', rgb(0x5e4a3c)), // rusted iron
    ('R', rgb(0x8a5a3c)), // lit rust
    ('w', rgb(0xa8a29e)), // bare steel
    ('k', rgb(0x2a2624)), // shadow
];

const BIRCH_LEGEND: Legend = &[
    ('G', rgb(0xc7e3d4)), // lit leaves
    ('g', rgb(0x8fbfab)), // leaves
    ('d', rgb(0x5b8a79)), // shaded leaves
    ('t', rgb(0xf1f5f9)), // white bark
    ('T', rgb(0x94a3b8)), // bark markings
    ('s', rgb(0x234646)), // shadow on the grass
];

const DRY_SNAG_LEGEND: Legend = &[
    ('t', rgb(0xa8916a)), // dry wood
    ('T', rgb(0x7a6748)), // shaded wood
    ('m', rgb(0x8a9a5b)), // a last few leaves
    ('s', rgb(0x8f3f1f)), // shadow on the rock
];

/// Mesa buttes: layered red sandstone, bleached pale at the top.
const MESA_LEGEND: Legend = &[
    ('r', rgb(0x9a4522)), // red sandstone
    ('R', rgb(0xc8693a)), // lit sandstone
    ('w', rgb(0xe8c9a0)), // sun-bleached top
    ('k', rgb(0x5e2a12)), // crevice
];

const CHARRED_LEGEND: Legend = &[
    ('t', rgb(0x2b2622)), // charred wood
    ('T', rgb(0x171412)), // shaded char
    ('m', rgb(0xf97316)), // embers
    ('s', rgb(0x3a3532)), // shadow on the ash
];

/// Mountains as dark basalt, glowing where snow would lie.
const BASALT_LEGEND: Legend = &[
    ('r', rgb(0x3f3a37)), // basalt
    ('R', rgb(0x5a5450)), // lit basalt
    ('w', rgb(0xf97316)), // ember glow
    ('k', rgb(0x1f1b19)), // crevice
];

const SNAG_LEGEND: Legend = &[
    ('t', rgb(0x5a4a36)), // dead wood
    ('T', rgb(0x3a2e22)), // shaded wood
    ('m', rgb(0x7c8f4a)), // hanging moss
    ('s', rgb(0x34472a)), // shadow on the ground
];

#[rustfmt::skip]
const SNAG: Grid = [
    "................",
    "......t.........",
    "..t...t...t.....",
    "...t..t..t......",
    "....t.tTt.......",
    ".....ttT...t....",
    "......tT..t.....",
    "....m.tTtt......",
    "....m.tT.m......",
    "......tT.m......",
    "......tT........",
    "......tT........",
    ".....ttTt.......",
    "....tttTTt......",
    "...sssssssss....",
    "................",
];

const SANDSTONE_LEGEND: Legend = &[
    ('r', rgb(0xa8895f)), // sandstone
    ('R', rgb(0xcdb083)), // lit sandstone
    ('w', rgb(0xe9dcc0)), // salt-bleached top
    ('k', rgb(0x6e573a)), // crevice
];

const GLOWCAP_LEGEND: Legend = &[
    ('c', rgb(0x2dd4bf)), // glowing caps
    ('C', rgb(0x99f6e4)), // brightest caps
    ('s', rgb(0xccfbf1)), // pale stalks
    ('d', rgb(0x0f766e)), // shaded caps
];

#[rustfmt::skip]
const GLOWCAP: Grid = [
    "................",
    "................",
    "....dccd........",
    "...dcCCcd.......",
    "...ccCCcc.......",
    ".....ss...dccd..",
    ".....ss..dcCCcd.",
    ".....ss..ccCCcc.",
    "..dcd.s....ss...",
    ".dcCcd.s...ss...",
    ".ccCcc.s...ss...",
    "...s...s...ss...",
    "...s...ss..ss...",
    "...ss..ss.sss...",
    "................",
    "................",
];

const MUSHROOM_LEGEND: Legend = &[
    ('r', rgb(0x7c3aed)), // cap
    ('R', rgb(0xa78bfa)), // lit cap
    ('w', rgb(0xede9fe)), // spots
    ('s', rgb(0xd6d3d1)), // stalk
    ('S', rgb(0xa8a29e)), // shaded stalk
    ('g', rgb(0x4c1d95)), // gills
];

#[rustfmt::skip]
const MUSHROOM: Grid = [
    "................",
    ".....rrrrrr.....",
    "...rrRRrrwrrr...",
    "..rRRwRrrrrrrr..",
    ".rRRRrrrrwrrrrr.",
    ".rrwrrrrrrrrwrr.",
    ".rrrrrrrrrrrrrr.",
    "..gggggggggggg..",
    "......sSSs......",
    "......sSSs......",
    "......sSSs......",
    "......sSSs......",
    ".....ssSSss.....",
    ".....ssSSSs.....",
    "....sssSSSss....",
    "................",
];

const HOLLOW_LEGEND: Legend = &[
    ('b', rgb(0x6b4423)), // bark
    ('B', rgb(0x8b5a2b)), // lit bark
    ('k', rgb(0x0c0a08)), // the dark inside
    ('r', rgb(0x4a2e17)), // roots
    ('m', rgb(0x4f7d2a)), // moss
];

#[rustfmt::skip]
const HOLLOW: Grid = [
    "................",
    "................",
    "................",
    "...mmbbbbbbmm...",
    "..bBBbbbbbbBBb..",
    "..bBkkkkkkkkBb..",
    "..bkkkkkkkkkkb..",
    "..bkkkkkkkkkkb..",
    "..bkkkkkkkkkkb..",
    "..bBkkkkkkkkBb..",
    "..bBBkkkkkkBBb..",
    ".rbBBbbbbbbBBbr.",
    "rr.rbb....bbr.rr",
    "r...r......r...r",
    "................",
    "................",
];

const OBSIDIAN_LEGEND: Legend = &[
    ('r', rgb(0x1f1a2b)), // obsidian
    ('R', rgb(0x3b3152)), // lit obsidian
    ('w', rgb(0xa78bfa)), // starlit edge
    ('k', rgb(0x120e1a)), // crevice
];

const SPIRE_LEGEND: Legend = &[
    ('c', rgb(0x8b5cf6)),        // crystal
    ('C', rgb(0xc4b5fd)),        // lit crystal
    ('d', rgb(0x5b21b6)),        // shaded crystal
    ('g', rgba(0xc4b5fd, 0.25)), // glow
];

#[rustfmt::skip]
const SPIRE: Grid = [
    "................",
    ".......gg.......",
    "......gCcg......",
    "......gCcd......",
    ".....gCccdg.....",
    ".....gCccd......",
    "..g..CCccd..g...",
    ".gCg.Cccdd.gCg..",
    ".gCd.Cccdd.gcd..",
    ".Ccd.Cccdd.Ccd..",
    ".Ccd.CcccddCcd..",
    ".CccdCcccdCccd..",
    "..CccCccccCcd...",
    "...ccccccccd....",
    "....dddddddd....",
    "................",
];

const CACTUS_LEGEND: Legend = &[
    ('G', rgb(0x76b852)), // lit cactus
    ('g', rgb(0x4d8b3a)), // cactus
    ('d', rgb(0x2f5d26)), // shaded cactus
    ('s', rgb(0xc99d58)), // shadow on the sand
];

#[rustfmt::skip]
const CACTUS: Grid = [
    "................",
    ".......gg.......",
    "......gGgd......",
    "......gGgd......",
    "..gd..gGgd......",
    "..gd..gGgd..gd..",
    "..gGddgGgd..gd..",
    "...gggGGgd..gd..",
    "......gGgdddgd..",
    "......gGgggggd..",
    "......gGgd......",
    "......gGgd......",
    "......gGgd......",
    "......gGgd......",
    ".....sgGgds.....",
    "....sssssssss...",
];

const PALM_LEGEND: Legend = &[
    ('G', rgb(0x6cc04a)), // lit fronds
    ('g', rgb(0x3f9a3a)), // fronds
    ('d', rgb(0x2a6b2a)), // shaded fronds
    ('c', rgb(0x6b4423)), // coconuts
    ('t', rgb(0x9a6b3c)), // trunk
    ('T', rgb(0x6e4a26)), // trunk shadow
    ('s', rgb(0xc9b27e)), // shadow on the sand
];

#[rustfmt::skip]
const PALM: Grid = [
    "................",
    "...ddg....gdd...",
    "..dgGGg..gGGgd..",
    ".dg...gGGg...gd.",
    ".d...ggcGgg...d.",
    "....dgc.cgd.....",
    "...dg..tT.gd....",
    "..d....tT...d...",
    ".......tT.......",
    "........tT......",
    "........tT......",
    "........tT......",
    ".......tT.......",
    ".......tT.......",
    "......stTs......",
    ".....sssssss....",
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

/// The waystone's colors, see-through: how a mirage looks through the heat haze.
const MIRAGE_LEGEND: Legend = &[
    ('S', rgba(0x4b5563, 0.6)),
    ('s', rgba(0x9ca3af, 0.6)),
    ('l', rgba(0xc7ccd3, 0.6)),
    ('r', rgba(0x67e8f9, 0.6)),
    ('v', rgba(0xa5f3fc, 0.6)),
    ('m', rgba(0x6b7f45, 0.6)),
    ('k', rgba(0x57524c, 0.6)),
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
        for (grid, legend) in [
            (&OAK, TREE_LEGEND),
            (&PINE, TREE_LEGEND),
            (&MOUNTAIN, MOUNTAIN_LEGEND),
            (&WELL, WELL_LEGEND),
            (&WAKING_DOOR, WAKING_DOOR_LEGEND),
            (&WAYSTONE, WAYSTONE_LEGEND),
            (&SNAG, SNAG_LEGEND),
            (&PINE, SNOWY_TREE_LEGEND),
            (&SNAG, CHARRED_LEGEND),
            (&MOUNTAIN, BASALT_LEGEND),
        ] {
            for line in grid {
                assert_eq!(line.chars().count(), SIZE, "{line:?}");
                for ch in line.chars().filter(|&c| c != TRANSPARENT) {
                    assert!(legend.iter().any(|(c, _)| *c == ch), "{ch:?} missing from legend");
                }
            }
        }
    }

    #[test]
    fn the_drawn_view_stays_on_the_map_or_centers_a_small_zone() {
        let tile = SIZE as f32 * TILE_SCALE;
        let screens = [Size::new(10.0 * tile, 8.0 * tile), Size::new(960.0, 860.0), Size::new(1920.0, 1080.0), Size::new(3840.0, 2160.0)];
        for zone in Zone::ALL {
            let map = zone.map();
            let (w, h) = (map.width as f32, map.height as f32);
            for hero in [Glide::at(Pos { x: 0, y: 0 }), Glide::at(Pos { x: map.width - 1, y: map.height - 1 })] {
                for size in screens {
                    let v = visible_tiles(map, hero, size);
                    if v.width <= w {
                        assert!(v.x >= 0.0 && v.x + v.width <= w, "{} at {size:?}: {v:?}", zone.name());
                    } else {
                        assert_eq!(v.x, (w - v.width) / 2.0, "{} at {size:?}: {v:?}", zone.name());
                    }
                    if v.height <= h {
                        assert!(v.y >= 0.0 && v.y + v.height <= h, "{} at {size:?}: {v:?}", zone.name());
                    } else {
                        assert_eq!(v.y, (h - v.height) / 2.0, "{} at {size:?}: {v:?}", zone.name());
                    }
                }
                // A view larger than the zone centers it.
                assert_eq!(map.view_corner((hero.x, hero.y), (w + 4.0, h + 6.0)), (-2.0, -3.0), "{}", zone.name());
            }
        }
    }

    #[test]
    fn tile_scale_steps_up_in_whole_pixels_to_cap_visible_tiles() {
        assert_eq!(tile_scale(Size::ZERO), TILE_SCALE);
        assert_eq!(tile_scale(Size::new(640.0, 480.0)), 3.0);
        assert_eq!(tile_scale(Size::new(960.0, 860.0)), 3.0);
        assert_eq!(tile_scale(Size::new(1440.0, 900.0)), 4.0);
        assert_eq!(tile_scale(Size::new(1920.0, 1080.0)), 5.0);
        assert_eq!(tile_scale(Size::new(2560.0, 1440.0)), 7.0);
        assert_eq!(tile_scale(Size::new(3840.0, 2160.0)), 10.0);
        for size in [
            Size::new(640.0, 480.0),
            Size::new(960.0, 860.0),
            Size::new(1440.0, 900.0),
            Size::new(1920.0, 1080.0),
            Size::new(3840.0, 2160.0),
        ] {
            let scale = tile_scale(size);
            assert_eq!(scale, scale.floor(), "scale should stay whole pixels at {size:?}");
            let (cols, rows) = tiles_in_view(size);
            assert!(cols <= MAX_VIEW_COLS && rows <= MAX_VIEW_ROWS, "{size:?} -> ({cols}, {rows})");
        }
    }

    #[test]
    fn the_world_map_fits_whatever_room_it_gets() {
        let (cols, rows) = Zone::world_size();
        for room in [Size::new(620.0, 640.0), Size::new(900.0, 700.0), Size::new(2000.0, 1400.0)] {
            let layout = MapLayout::fit(room);
            let far = Point::new(layout.corner.x + cols as f32 * layout.tile, layout.corner.y + rows as f32 * layout.tile);
            assert!(layout.corner.x >= 0.0 && far.x <= room.width && far.y <= room.height, "{room:?} -> {layout:?}");
            assert!(layout.tile <= WORLD_MAP_MAX_TILE);
        }
    }

    #[test]
    fn the_map_font_can_write_every_area_name() {
        let blank = glyph(' ');
        for zone in Zone::ALL {
            for ch in zone.name().chars().filter(|&ch| ch != ' ') {
                assert_ne!(glyph(ch), blank, "no glyph for {ch:?} in {}", zone.name());
            }
        }
        for ch in "ABCDEFGHIJKLMNOPQRSTUVWXYZ-'".chars() {
            assert!(glyph(ch).iter().all(|row| row.len() == 5), "{ch:?} isn't 5 wide");
        }
    }

    #[test]
    fn mirages_look_just_like_waystones() {
        let chars = |legend: Legend| legend.iter().map(|&(ch, _)| ch).collect::<Vec<_>>();
        assert_eq!(chars(MIRAGE_LEGEND), chars(WAYSTONE_LEGEND));
    }

    #[test]
    fn each_zone_detects_its_biome() {
        assert_eq!(Biome::of(Zone::Bramblewick.map()), Biome::Meadow);
        assert_eq!(Biome::of(Zone::Greenhollow.map()), Biome::Meadow);
        assert_eq!(Biome::of(Zone::Darkwood.map()), Biome::Forest);
        assert_eq!(Biome::of(Zone::SunkenRuins.map()), Biome::Ruins);
        assert_eq!(Biome::of(Zone::TrollCaverns.map()), Biome::Cavern);
        assert_eq!(Biome::of(Zone::FenmireMarsh.map()), Biome::Marsh);
        assert_eq!(Biome::of(Zone::Croakwater.map()), Biome::Marsh);
        assert_eq!(Biome::of(Zone::FrostspinePeaks.map()), Biome::Snow);
        assert_eq!(Biome::of(Zone::Quillhaven.map()), Biome::Snow);
        assert_eq!(Biome::of(Zone::Highroost.map()), Biome::Snow);
        assert_eq!(Biome::of(Zone::AshenWastes.map()), Biome::Ash);
        assert_eq!(Biome::of(Zone::SaltglassCoast.map()), Biome::Coast);
        assert_eq!(Biome::of(Zone::Saltmarrow.map()), Biome::Coast);
        assert_eq!(Biome::of(Zone::SunscorchDunes.map()), Biome::Desert);
        assert_eq!(Biome::of(Zone::Emberhold.map()), Biome::Ash);
        assert_eq!(Biome::of(Zone::StarfallCrater.map()), Biome::Crater);
        assert_eq!(Biome::of(Zone::GlowcapHollow.map()), Biome::Fungal);
        assert_eq!(Biome::of(Zone::WindscourMesa.map()), Biome::Mesa);
        assert_eq!(Biome::of(Zone::Mirrormere.map()), Biome::Fey);
        assert_eq!(Biome::of(Zone::Rustworks.map()), Biome::Machine);
        assert_eq!(Biome::of(Zone::Greenhollow.map()), Biome::Meadow, "one still pool doesn't make the meadow fey");
    }

    #[test]
    fn image_blends_translucent_fills() {
        let mut image = Image { width: 2, height: 2, rgb: [200, 100, 50].repeat(4) };
        image.fill(Point::ORIGIN, Size::new(1.0, 1.0), Color::from_rgba8(0, 0, 0, 0.5));
        // Semi-transparent black roughly halves the underlying color, while the neighboring pixel is untouched.
        assert!(image.rgb[0] < 110 && image.rgb[0] > 90);
        assert_eq!(&image.rgb[3..6], &[200, 100, 50]);
    }
}
