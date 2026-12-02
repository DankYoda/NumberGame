//! The overworld of Eldmere: a tile map the hero walks around, with monsters roaming each region.
//!
//! The hero wakes in the village of Bramblewick, having stumbled through the Waking Door from
//! another world. Its folk are talking beasts, and they have troubles: since the Great Stag Aurelion
//! fell silent, a gloom called the Hush has crept over the land.
//!
//! Every region has its own monsters and danger level. Monsters stay inside their home region,
//! wander around, and chase the hero when they get close. Walking into one (or getting caught)
//! starts a battle. Roads, the bridge and the village belong to no region, so they're always safe.

use rand::Rng;

use crate::monster::Monster;

pub const WIDTH: usize = 44;
pub const HEIGHT: usize = 30;

/// Monsters within this many steps of the hero come after them.
const CHASE_RANGE: u32 = 4;
/// Chance an idle monster takes a random step.
const WANDER_CHANCE: f64 = 0.4;
/// Every this many hero steps, one region that's short of monsters gets a new one.
const RESPAWN_STEPS: u32 = 10;
/// New monsters appear at least this far from the hero.
const SPAWN_DISTANCE: u32 = 7;

/// `.` meadow, `,` flowers, `f` forest, `:` ruins, `c` caverns: where monsters roam.
/// `=` road, `H` bridge, `o` cobbles, `g` lawn, `p` flower bed: safe ground.
/// `I` inn door, `S` shop door: walk in (or press the action button) to go inside.
/// `h` cottage door, `A` the Waking Door, `O` well: face them and press the action button to look.
/// `T` tree, `~` water, `^` mountain, `#` ruin wall, `F` fence, `R` roof, `w` house wall: blocked.
#[rustfmt::skip]
const MAP: [&str; HEIGHT] = [
    "^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^",
    "^TT.T,..,...T.,....~~.TffffTTTfff^^^^^^^^^^^",
    "^TT..T..T.,........~~.ffTffTfTfff^^ccccc^c^^",
    "^T.,.,.....T.......~~.Tffffffffff^^c^ccccc^^",
    "^TT.......,T,...T..~~.ffffffffTff^^ccccccc^^",
    "^T................,~~.fffTffffffT^^cccc^cc^^",
    "^TFFFFFFFoFFFFFFFF.~~.fTffTfffTff^^ccccccc^^",
    "^TFpRRRggoggRRRRgF.~~.fTfTffffffT^^^^c^^^^^^",
    "^TFgwIwggoggwSwwgF.~~.ffffTTfffff^^^^c^^^^^^",
    "^TFggogggogggogggF.~~.fff=============fffTT^",
    "^TFggooooooooooggF..~~Tff=fffffTTfffffffTff^",
    "^TFggoggoOoggogggF,.~~fff=TffffffffffTfTTfT^",
    "^TFgRRRgooogRRRgpF..~~fff=fffTfffffffffffff^",
    "^TFgwhwgoAogwhwggo==HH====fffffffTTfTfTfffT^",
    "^TFggoggoooggogggF..~~^^T=^T^^^^^^^TT^T^T^T^",
    "^TFggooooooooooggF..~~ffT=fTfTffTfTfTTTTfTf^",
    "^TFpggggggpgggggpF..~~.::=:::::::::::::::::^",
    "^TFFFFFFFFFFFFFFFF..~~.::=:::::::::::::::::^",
    "^T..........,..T....~~.:#:###:###:###:####:^",
    "^T.........,,....,..~~.:#::::::::::::::::#:^",
    "^TT.....T.........,~~..:#::::::::::::::::#:^",
    "^T......T...T,.....~~..::::::##::::::::::::^",
    "^TT,~~~~.......,...~~..::::::::::::::::::::^",
    "^T..~~~~...........~~..:#:::::::::##:::::#:^",
    "^TT.~~~~...........~~..:#:::#::::::#:::::#:^",
    "^TT,,..........,...~~..:#::::::::::::::::#:^",
    "^TT..,...T......,..~~..:#:###:###:###:####:^",
    "^TT....,...,,,.....~~..::::::::::::::::::::^",
    "^T........,....,...~~..::::::::::::::::::::^",
    "^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Pos {
    pub x: i32,
    pub y: i32,
}

impl Pos {
    pub fn step(self, dir: Dir) -> Pos {
        let (dx, dy) = dir.delta();
        Pos { x: self.x + dx, y: self.y + dy }
    }

    /// Steps apart, moving only up, down, left and right.
    pub fn distance(self, other: Pos) -> u32 {
        self.x.abs_diff(other.x) + self.y.abs_diff(other.y)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

impl Dir {
    pub const ALL: [Dir; 4] = [Dir::Up, Dir::Down, Dir::Left, Dir::Right];

    fn delta(self) -> (i32, i32) {
        match self {
            Dir::Up => (0, -1),
            Dir::Down => (0, 1),
            Dir::Left => (-1, 0),
            Dir::Right => (1, 0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tile {
    Grass,
    Flowers,
    Forest,
    Ruins,
    Cave,
    Road,
    Bridge,
    Cobbles,
    Lawn,
    FlowerBed,
    InnDoor,
    ShopDoor,
    CottageDoor,
    WakingDoor,
    Well,
    Tree,
    Water,
    Mountain,
    Wall,
    Fence,
    Roof,
    HouseWall,
}

impl Tile {
    fn from_char(ch: char) -> Tile {
        match ch {
            '.' => Tile::Grass,
            ',' => Tile::Flowers,
            'f' => Tile::Forest,
            ':' => Tile::Ruins,
            'c' => Tile::Cave,
            '=' => Tile::Road,
            'H' => Tile::Bridge,
            'o' => Tile::Cobbles,
            'g' => Tile::Lawn,
            'p' => Tile::FlowerBed,
            'I' => Tile::InnDoor,
            'S' => Tile::ShopDoor,
            'h' => Tile::CottageDoor,
            'A' => Tile::WakingDoor,
            'O' => Tile::Well,
            'T' => Tile::Tree,
            '~' => Tile::Water,
            '#' => Tile::Wall,
            'F' => Tile::Fence,
            'R' => Tile::Roof,
            'w' => Tile::HouseWall,
            _ => Tile::Mountain,
        }
    }

    pub fn walkable(self) -> bool {
        matches!(
            self,
            Tile::Grass | Tile::Flowers | Tile::Forest | Tile::Ruins | Tile::Cave | Tile::Road | Tile::Bridge | Tile::Cobbles | Tile::Lawn | Tile::FlowerBed
        )
    }

    /// Part of Bramblewick.
    fn in_village(self) -> bool {
        matches!(
            self,
            Tile::Cobbles | Tile::Lawn | Tile::FlowerBed | Tile::InnDoor | Tile::ShopDoor | Tile::CottageDoor | Tile::WakingDoor | Tile::Well
        )
    }

    /// The region whose monsters roam this tile. `None` for safe ground and obstacles.
    pub fn region(self) -> Option<Region> {
        match self {
            Tile::Grass | Tile::Flowers => Some(Region::Meadow),
            Tile::Forest => Some(Region::Forest),
            Tile::Ruins => Some(Region::Ruins),
            Tile::Cave => Some(Region::Caverns),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Region {
    Meadow,
    Forest,
    Ruins,
    Caverns,
}

impl Region {
    pub const ALL: [Region; 4] = [Region::Meadow, Region::Forest, Region::Ruins, Region::Caverns];

    pub fn name(self) -> &'static str {
        match self {
            Region::Meadow => "Greenhollow Meadow",
            Region::Forest => "Darkwood",
            Region::Ruins => "Sunken Ruins",
            Region::Caverns => "Troll Caverns",
        }
    }

    /// Monsters here are 10% tougher per point.
    pub fn danger(self) -> u32 {
        match self {
            Region::Meadow => 0,
            Region::Forest => 2,
            Region::Ruins => 4,
            Region::Caverns => 7,
        }
    }

    pub fn danger_label(self) -> &'static str {
        match self {
            Region::Meadow => "Danger: low",
            Region::Forest => "Danger: moderate",
            Region::Ruins => "Danger: high",
            Region::Caverns => "Danger: deadly",
        }
    }

    /// Bestiary names of the monsters that live here.
    pub fn monsters(self) -> &'static [&'static str] {
        match self {
            Region::Meadow => &["Goblin", "Skeleton"],
            Region::Forest => &["Dire Wolf", "Goblin"],
            Region::Ruins => &["Skeleton", "Orc Brute"],
            Region::Caverns => &["Cave Troll", "Orc Brute"],
        }
    }

    /// A monster that always lives here. Whenever the region gets a new monster and this one
    /// isn't around, it's this one.
    fn guardian(self) -> Option<&'static str> {
        match self {
            Region::Caverns => Some("Cave Troll"),
            _ => None,
        }
    }

    /// How many monsters roam here at once.
    fn population(self) -> usize {
        match self {
            Region::Meadow => 5,
            Region::Forest => 6,
            Region::Ruins => 6,
            Region::Caverns => 3,
        }
    }
}

/// A place in the village you can go into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Building {
    /// The Sleeping Stag: rest and change gear.
    Inn,
    /// The Copper Kettle: buy supplies and sell gear.
    Shop,
}

impl Building {
    pub fn name(self) -> &'static str {
        match self {
            Building::Inn => "The Sleeping Stag",
            Building::Shop => "The Copper Kettle",
        }
    }
}

/// The talking beasts of Bramblewick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Villager {
    /// Mother Brisk, the badger who keeps the inn.
    Badger,
    /// Pip Thistledown, a hare just back from the Darkwood.
    Hare,
    /// Elder Ashgrove, the oldest owl in Eldmere.
    Owl,
}

impl Villager {
    pub fn name(self) -> &'static str {
        match self {
            Villager::Badger => "Mother Brisk",
            Villager::Hare => "Pip Thistledown",
            Villager::Owl => "Elder Ashgrove",
        }
    }

    /// What they say, one line each time you talk to them, round and round.
    fn lines(self) -> &'static [&'static str] {
        match self {
            Villager::Badger => &[
                "Well now, another one through the Door! Don't stand there gawping, dear. There's stew at the Sleeping Stag.",
                "Folk who come through the Waking Door are always needed for something. That's what my grandmother said, and she was never wrong about stew or prophecy.",
                "You come back to the inn whenever you're battered. A bed and a bowl will put you right.",
            ],
            Villager::Hare => &[
                "Don't go east into the Darkwood unless you mean it! The wolves there have forgotten how to talk. They only bite now.",
                "The wolves used to be beasts like us, you know. Then the Hush came. They stopped speaking, and then they stopped remembering.",
                "Keep to the road if you're tired. Nothing wild will set paw on it. Old magic, that.",
            ],
            Villager::Owl => &[
                "Hoo. So the Door has opened again. It has not opened since the Great Stag Aurelion walked these lands.",
                "Aurelion has been silent for a hundred winters. Without him the Hush spreads: goblins in the meadow, dead things in the Sunken Ruins.",
                "Beneath the northeastern peaks the Troll King stirs. I fear you were brought here for him. Grow strong before you go looking.",
                "The Sunken Ruins were once Castle Velmora, until the river turned. Old bones guard it still.",
            ],
        }
    }
}

/// A villager standing in Bramblewick.
pub struct Npc {
    pub pos: Pos,
    pub villager: Villager,
    /// Which of their lines comes next.
    said: usize,
}

/// A monster out on the map.
pub struct Roamer {
    pub pos: Pos,
    pub home: Region,
    pub monster: Monster,
}

/// What happened when the hero tried to take a step or interact with something.
pub enum Event {
    /// Something's in the way (or there's nothing to interact with). No time passes.
    Blocked,
    Moved,
    Enter(Building),
    /// Someone (or something) has something to say.
    Talk(String),
    /// A battle starts. `ambush` is true when the monster caught the hero, not the other way around.
    Encounter { monster: Monster, ambush: bool },
}

pub struct World {
    pub hero: Pos,
    /// The way the hero last tried to move. The action button interacts with whatever is there.
    pub facing: Dir,
    pub roamers: Vec<Roamer>,
    pub npcs: Vec<Npc>,
    steps: u32,
}

impl World {
    pub fn new(rng: &mut impl Rng) -> Self {
        let npcs = [(Villager::Badger, Pos { x: 4, y: 11 }), (Villager::Hare, Pos { x: 15, y: 14 }), (Villager::Owl, Pos { x: 12, y: 11 })]
            .map(|(villager, pos)| Npc { pos, villager, said: 0 })
            .into();
        let mut world = World { hero: World::start(), facing: Dir::Up, roamers: Vec::new(), npcs, steps: 0 };
        for region in Region::ALL {
            for _ in 0..region.population() {
                world.spawn_in(region, rng);
            }
        }
        world
    }

    /// The tile at `pos`. Off the edge of the map counts as mountains.
    pub fn tile(pos: Pos) -> Tile {
        if pos.x < 0 || pos.y < 0 {
            return Tile::Mountain;
        }
        MAP.get(pos.y as usize)
            .and_then(|row| row.as_bytes().get(pos.x as usize))
            .map_or(Tile::Mountain, |&b| Tile::from_char(b as char))
    }

    /// Where the hero wakes: just in front of the Waking Door.
    pub fn start() -> Pos {
        let door = all_positions().find(|&pos| World::tile(pos) == Tile::WakingDoor).expect("the map has the Waking Door");
        door.step(Dir::Down)
    }

    /// Name of the place the hero is standing.
    pub fn place_name(&self) -> &'static str {
        match World::tile(self.hero) {
            tile if tile.in_village() => "Bramblewick",
            Tile::Bridge => "Old Bridge",
            Tile::Road => "The Road",
            tile => tile.region().map_or("The Wilds", Region::name),
        }
    }

    pub fn region(&self) -> Option<Region> {
        World::tile(self.hero).region()
    }

    /// Interacts with whatever the hero is facing: talks to a villager, goes through a door, or
    /// takes a look at something. No time passes.
    pub fn interact(&mut self) -> Event {
        let target = self.hero.step(self.facing);
        if let Some(npc) = self.npcs.iter_mut().find(|npc| npc.pos == target) {
            let lines = npc.villager.lines();
            let line = lines[npc.said % lines.len()];
            npc.said += 1;
            return Event::Talk(format!("{}: \"{line}\"", npc.villager.name()));
        }
        let say = |line: &str| Event::Talk(line.to_string());
        match World::tile(target) {
            Tile::InnDoor => Event::Enter(Building::Inn),
            Tile::ShopDoor => Event::Enter(Building::Shop),
            Tile::CottageDoor => say("The cottage door is latched. From inside comes the smell of baking and the sound of someone humming."),
            Tile::WakingDoor => say("The Waking Door: an old stone arch standing on its own. Through it you see only the square, but the air inside it shimmers faintly, like a memory of home."),
            Tile::Well => say("The village well. Someone has carved a stag's antlers into the stone rim."),
            _ => Event::Blocked,
        }
    }

    /// Turns the hero to face `dir` and moves them one step, then lets every monster move.
    /// Villagers and other things just block the way; use [`World::interact`] on them.
    pub fn step(&mut self, dir: Dir, rng: &mut impl Rng) -> Event {
        self.facing = dir;
        let target = self.hero.step(dir);
        if self.npcs.iter().any(|npc| npc.pos == target) {
            return Event::Blocked;
        }
        match World::tile(target) {
            // Shop and inn doors open as you walk into them.
            Tile::InnDoor | Tile::ShopDoor => return self.interact(),
            tile if !tile.walkable() => return Event::Blocked,
            _ => {}
        }
        if let Some(i) = self.roamer_at(target) {
            return Event::Encounter { monster: self.roamers.remove(i).monster, ambush: false };
        }

        self.hero = target;
        self.steps += 1;

        if self.steps.is_multiple_of(RESPAWN_STEPS) {
            self.respawn(rng);
        }
        match self.move_roamers(rng) {
            Some(i) => Event::Encounter { monster: self.roamers.remove(i).monster, ambush: true },
            None => Event::Moved,
        }
    }

    /// Each monster chases the hero if close, otherwise maybe wanders. Returns the index of a
    /// monster that caught the hero.
    fn move_roamers(&mut self, rng: &mut impl Rng) -> Option<usize> {
        for i in 0..self.roamers.len() {
            let Roamer { pos, home, .. } = self.roamers[i];
            let can_enter = |world: &World, to: Pos| World::tile(to).region() == Some(home) && world.roamer_at(to).is_none();

            let next = if pos.distance(self.hero) <= CHASE_RANGE {
                // Take whichever step gets closest, as long as it actually gets closer.
                let mut options: Vec<Pos> = Dir::ALL.map(|d| pos.step(d)).into_iter().filter(|&to| to.distance(self.hero) < pos.distance(self.hero)).collect();
                options.sort_by_key(|to| to.distance(self.hero));
                options.into_iter().find(|&to| to == self.hero || can_enter(self, to))
            } else if rng.random_bool(WANDER_CHANCE) {
                Some(pos.step(Dir::ALL[rng.random_range(0..4)])).filter(|&to| to != self.hero && can_enter(self, to))
            } else {
                None
            };

            match next {
                Some(to) if to == self.hero => return Some(i),
                Some(to) => self.roamers[i].pos = to,
                None => {}
            }
        }
        None
    }

    /// Tops up one region that's lost monsters.
    fn respawn(&mut self, rng: &mut impl Rng) {
        let short: Vec<Region> = Region::ALL
            .into_iter()
            .filter(|&r| self.roamers.iter().filter(|m| m.home == r).count() < r.population())
            .collect();
        if !short.is_empty() {
            self.spawn_in(short[rng.random_range(0..short.len())], rng);
        }
    }

    /// Adds a monster somewhere in `region`, out of the hero's sight. Does nothing if there's no room.
    fn spawn_in(&mut self, region: Region, rng: &mut impl Rng) {
        let spots: Vec<Pos> = all_positions()
            .filter(|&pos| World::tile(pos).region() == Some(region))
            .filter(|&pos| pos.distance(self.hero) >= SPAWN_DISTANCE && self.roamer_at(pos).is_none())
            .collect();
        if spots.is_empty() {
            return;
        }
        let pos = spots[rng.random_range(0..spots.len())];
        let missing_guardian = region.guardian().filter(|&name| !self.roamers.iter().any(|m| m.home == region && m.monster.name == name));
        let monster = match missing_guardian {
            Some(name) => Monster::spawn(&[name], region.danger(), rng),
            None => Monster::spawn(region.monsters(), region.danger(), rng),
        };
        self.roamers.push(Roamer { pos, home: region, monster });
    }

    fn roamer_at(&self, pos: Pos) -> Option<usize> {
        self.roamers.iter().position(|m| m.pos == pos)
    }
}

fn all_positions() -> impl Iterator<Item = Pos> {
    (0..HEIGHT as i32).flat_map(|y| (0..WIDTH as i32).map(move |x| Pos { x, y }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashSet, VecDeque};

    #[test]
    fn map_rows_are_all_the_same_width() {
        for (y, row) in MAP.iter().enumerate() {
            assert_eq!(row.len(), WIDTH, "row {y}");
        }
    }

    #[test]
    fn every_open_tile_can_be_reached_from_the_start() {
        let mut seen = HashSet::from([World::start()]);
        let mut queue = VecDeque::from([World::start()]);
        while let Some(pos) = queue.pop_front() {
            for dir in Dir::ALL {
                let next = pos.step(dir);
                if World::tile(next).walkable() && seen.insert(next) {
                    queue.push_back(next);
                }
            }
        }
        for pos in all_positions().filter(|&p| World::tile(p).walkable()) {
            assert!(seen.contains(&pos), "can't reach {pos:?} ({:?})", World::tile(pos));
        }
    }

    #[test]
    fn every_region_starts_with_monsters() {
        let world = World::new(&mut rand::rng());
        for region in Region::ALL {
            assert!(world.roamers.iter().any(|m| m.home == region), "no monsters in {}", region.name());
        }
        assert!(world.roamers.iter().all(|m| m.pos.distance(world.hero) >= SPAWN_DISTANCE));
    }

    /// The hero standing on `hero`, with one goblin at `monster`.
    fn world_with_one_monster(hero: Pos, monster: Pos) -> World {
        let goblin = Monster::spawn(&["Goblin"], 0, &mut rand::rng());
        let home = World::tile(monster).region().expect("monster spot is in a region");
        World { hero, facing: Dir::Up, roamers: vec![Roamer { pos: monster, home, monster: goblin }], npcs: Vec::new(), steps: 1 }
    }

    #[test]
    fn walking_into_a_monster_starts_a_fight() {
        let mut world = world_with_one_monster(Pos { x: 5, y: 5 }, Pos { x: 6, y: 5 });
        assert!(matches!(world.step(Dir::Right, &mut rand::rng()), Event::Encounter { ambush: false, .. }));
        assert!(world.roamers.is_empty());
        assert_eq!(world.hero, Pos { x: 5, y: 5 });
    }

    #[test]
    fn nearby_monsters_chase_and_ambush() {
        let mut rng = rand::rng();
        // Open meadow: the hero steps right, next to the goblin, and it pounces on them.
        let mut world = world_with_one_monster(Pos { x: 3, y: 5 }, Pos { x: 5, y: 5 });
        assert!(matches!(world.step(Dir::Right, &mut rng), Event::Encounter { ambush: true, .. }));
    }

    fn has_a_troll(world: &World) -> bool {
        world.roamers.iter().any(|m| m.home == Region::Caverns && m.monster.name == "Cave Troll")
    }

    #[test]
    fn a_cave_troll_always_lives_in_the_caverns() {
        let mut rng = rand::rng();
        for _ in 0..50 {
            assert!(has_a_troll(&World::new(&mut rng)));
        }
    }

    #[test]
    fn a_slain_cave_troll_comes_back() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.roamers.retain(|m| m.monster.name != "Cave Troll");
        world.spawn_in(Region::Caverns, &mut rng);
        assert!(has_a_troll(&world));
    }

    #[test]
    fn monsters_never_leave_their_region() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        for _ in 0..300 {
            world.move_roamers(&mut rng);
            for m in &world.roamers {
                assert_eq!(World::tile(m.pos).region(), Some(m.home));
            }
        }
    }

    #[test]
    fn roads_and_the_village_are_safe() {
        assert_eq!(World::tile(World::start()).region(), None);
        assert!(all_positions().filter(|&p| World::tile(p).in_village()).all(|p| World::tile(p).region().is_none()));
        assert!(all_positions().any(|p| World::tile(p) == Tile::Road));
        assert_eq!(Tile::Road.region(), None);
        assert_eq!(Tile::Bridge.region(), None);
    }

    #[test]
    fn villagers_stand_on_open_village_ground() {
        let world = World::new(&mut rand::rng());
        for npc in &world.npcs {
            let tile = World::tile(npc.pos);
            assert!(tile.walkable() && tile.in_village(), "{} is on {tile:?}", npc.villager.name());
        }
    }

    #[test]
    fn villagers_take_turns_through_their_lines() {
        let mut world = World::new(&mut rand::rng());
        let (npc_pos, villager) = (world.npcs[0].pos, world.npcs[0].villager);
        world.hero = npc_pos.step(Dir::Left);
        // Walking into them just turns the hero to face them.
        assert!(matches!(world.step(Dir::Right, &mut rand::rng()), Event::Blocked));
        assert_eq!(world.facing, Dir::Right);
        let mut heard = Vec::new();
        for _ in 0..villager.lines().len() + 1 {
            match world.interact() {
                Event::Talk(line) => heard.push(line),
                _ => panic!("expected the villager to talk"),
            }
        }
        assert_ne!(heard[0], heard[1]);
        assert_eq!(heard[0], heard[heard.len() - 1]);
    }

    #[test]
    fn doors_lead_inside() {
        let mut world = World::new(&mut rand::rng());
        let inn = all_positions().find(|&p| World::tile(p) == Tile::InnDoor).unwrap();
        world.hero = inn.step(Dir::Down);
        assert!(matches!(world.step(Dir::Up, &mut rand::rng()), Event::Enter(Building::Inn)));
        assert_eq!(world.hero, inn.step(Dir::Down));
        assert!(matches!(world.interact(), Event::Enter(Building::Inn)));
    }

    #[test]
    fn nothing_to_interact_with_in_open_ground() {
        let mut world = world_with_one_monster(Pos { x: 5, y: 5 }, Pos { x: 10, y: 5 });
        world.facing = Dir::Down;
        assert!(matches!(world.interact(), Event::Blocked));
    }

    #[test]
    fn walls_block_the_hero() {
        let mut world = world_with_one_monster(Pos { x: 2, y: 5 }, Pos { x: 10, y: 5 });
        // (1, 5) is a tree.
        assert!(matches!(world.step(Dir::Left, &mut rand::rng()), Event::Blocked));
        assert_eq!(world.hero, Pos { x: 2, y: 5 });
    }
}
