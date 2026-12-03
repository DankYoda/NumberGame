//! Smooth movement on the world map.
//!
//! The world itself moves in whole tiles. This module only remembers where everyone was drawn
//! before the last step and when that step started, so the map can glide the hero, the monsters
//! and the camera between tiles instead of snapping. It also tracks which direction keys are held,
//! so holding a key walks at a steady pace instead of at the operating system's key repeat rate.

use std::collections::HashMap;

use iced::time::{Duration, Instant};

use crate::world::{Dir, Pos, World};

/// How long one step from tile to tile takes.
const STEP: Duration = Duration::from_millis(150);
/// How long one step takes while sprinting (holding Shift).
const SPRINT_STEP: Duration = Duration::from_millis(90);
/// How long one step takes when wading through deep bog.
const BOG_STEP: Duration = Duration::from_millis(320);
/// How long one step takes when sprinting through deep bog.
const BOG_SPRINT_STEP: Duration = Duration::from_millis(200);
/// How long each tile of a slide across ice takes. Faster than walking, since the hero is skidding.
const SLIDE_TILE: Duration = Duration::from_millis(70);

/// Maximum sprint energy, energy spent per sprinted tile, recharge speed, and recovery threshold.
pub const MAX_SPRINT_ENERGY: f32 = 100.0;
const SPRINT_STEP_COST: f32 = 16.0;
const SPRINT_REGEN_PER_SEC: f32 = 28.0;
const SPRINT_RECOVER_THRESHOLD: f32 = 25.0;

/// A step that starts within this long of the last one ending carries straight on from it.
const CHAIN_WINDOW: Duration = Duration::from_millis(40);

/// Where to draw something partway through a step, in fractional map tiles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glide {
    pub x: f32,
    pub y: f32,
    /// How far through a walking step, from 0 to 1, for the little hop. `None` when sliding or standing.
    pub stride: Option<f32>,
    /// Alternates left/right foot between consecutive steps for 2-frame walk animation.
    pub left_foot: bool,
}

impl Glide {
    pub fn at(pos: Pos) -> Self {
        Glide { x: pos.x as f32, y: pos.y as f32, stride: None, left_foot: false }
    }
}

#[derive(Debug, Clone, Copy)]
struct RoamerGlide {
    from: Pos,
    to: Pos,
    started: Instant,
    duration: Duration,
    left_foot: bool,
}

impl RoamerGlide {
    fn stationary(pos: Pos, now: Instant) -> Self {
        RoamerGlide { from: pos, to: pos, started: now, duration: Duration::ZERO, left_foot: false }
    }

    fn moving(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.started) < self.duration
    }

    fn at(&self, now: Instant) -> Glide {
        let t = if self.duration.is_zero() {
            1.0
        } else {
            (now.saturating_duration_since(self.started).as_secs_f32() / self.duration.as_secs_f32()).min(1.0)
        };
        let stride = (self.from != self.to && t < 1.0).then_some(t);
        glide(self.from, self.to, t, stride, self.left_foot)
    }
}

pub struct Walk {
    hero_from: Pos,
    /// Alternates left/right foot on each hero step.
    hero_left_foot: bool,
    /// Each roamer's independent glide state, keyed by [`crate::world::Roamer::id`].
    roamers: HashMap<u64, RoamerGlide>,
    started: Instant,
    duration: Duration,
    /// Whether the hero slid across ice rather than walked.
    sliding: bool,
    /// Whether Shift is currently held down to sprint.
    shift_held: bool,
    /// Whether the hero's current step is a sprint step.
    sprinting_step: bool,
    /// Sprint energy remaining (0..=100), updated lazily from `sprint_updated`.
    sprint_energy: f32,
    sprint_updated: Instant,
    /// True once drained below one sprint step; clears once energy recovers above `SPRINT_RECOVER_THRESHOLD`.
    exhausted: bool,
    /// Direction keys being held down, most recently pressed last.
    held: Vec<Dir>,
    /// A key pressed mid-step, so a quick tap still takes a step once the current one ends.
    queued: Option<Dir>,
}

impl Walk {
    pub fn new(world: &World, now: Instant) -> Self {
        let roamers = world.roamers.iter().map(|r| (r.id, RoamerGlide::stationary(r.pos, now))).collect();
        Walk {
            hero_from: world.hero,
            hero_left_foot: false,
            roamers,
            started: now,
            duration: Duration::ZERO,
            sliding: false,
            shift_held: false,
            sprinting_step: false,
            sprint_energy: MAX_SPRINT_ENERGY,
            sprint_updated: now,
            exhausted: false,
            held: Vec::new(),
            queued: None,
        }
    }

    /// Updates whether the Sprint key (Shift) is currently held.
    pub fn set_sprint(&mut self, held: bool, now: Instant) {
        self.refresh_sprint(now);
        self.shift_held = held;
    }

    /// Recharges sprint energy based on time elapsed since last update (only when not mid-sprint step).
    fn refresh_sprint(&mut self, now: Instant) {
        if self.sprinting_step && self.moving(now) {
            self.sprint_updated = now;
            return;
        }
        let dt = now.saturating_duration_since(self.sprint_updated).as_secs_f32();
        self.sprint_energy = (self.sprint_energy + dt * SPRINT_REGEN_PER_SEC).min(MAX_SPRINT_ENERGY);
        self.sprint_updated = now;
        if self.exhausted && self.sprint_energy >= SPRINT_RECOVER_THRESHOLD {
            self.exhausted = false;
        }
    }

    /// Current sprint energy (0..=100), including any recharge up to `now`.
    pub fn sprint_energy(&self, now: Instant) -> f32 {
        if self.sprinting_step && self.moving(now) {
            return self.sprint_energy;
        }
        let dt = now.saturating_duration_since(self.sprint_updated).as_secs_f32();
        (self.sprint_energy + dt * SPRINT_REGEN_PER_SEC).min(MAX_SPRINT_ENERGY)
    }

    /// Whether sprint is temporarily recovering after being completely drained.
    pub fn sprint_exhausted(&self, now: Instant) -> bool {
        self.exhausted && self.sprint_energy(now) < SPRINT_RECOVER_THRESHOLD
    }

    /// Whether the hero is actively sprinting right now (used for dust effects and footstep noise).
    pub fn is_sprinting(&self, now: Instant) -> bool {
        self.sprinting_step && self.moving(now)
    }

    /// Whether the hero is still mid-step.
    pub fn moving(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.started) < self.duration
    }

    /// Whether any roaming monster is currently gliding between tiles.
    pub fn roamers_moving(&self, now: Instant) -> bool {
        self.roamers.values().any(|g| g.moving(now))
    }

    /// Whether the map needs animation frames: the hero or any monster is gliding, a key is held/queued,
    /// or the sprint meter is recharging back to full.
    pub fn busy(&self, now: Instant) -> bool {
        self.moving(now)
            || self.roamers_moving(now)
            || self.queued.is_some()
            || !self.held.is_empty()
            || self.sprint_energy(now) < MAX_SPRINT_ENERGY
    }

    /// A direction key went down. Returns the direction to step in right away, if the hero is standing still.
    pub fn press(&mut self, dir: Dir, now: Instant) -> Option<Dir> {
        if self.held.contains(&dir) {
            return None;
        }
        self.held.push(dir);
        if self.moving(now) {
            self.queued = Some(dir);
            None
        } else {
            Some(dir)
        }
    }

    pub fn release(&mut self, dir: Dir) {
        self.held.retain(|&held| held != dir);
    }

    /// Forgets held keys, for when something else takes over the screen and their releases won't arrive.
    pub fn let_go(&mut self) {
        self.held.clear();
        self.queued = None;
        self.shift_held = false;
        self.sprinting_step = false;
    }

    /// Once the current step has finished, the direction to take the next one in: a tapped key first,
    /// then whichever held key was pressed last.
    pub fn next_step(&mut self, now: Instant) -> Option<Dir> {
        if self.moving(now) {
            return None;
        }
        self.queued.take().or_else(|| self.held.last().copied())
    }

    /// Starts gliding the hero from `hero_from` to `world.hero`. Changing zones snaps everyone;
    /// otherwise roaming monsters keep their own independent glides undisturbed.
    pub fn start_hero(&mut self, hero_from: Pos, changed_zone: bool, world: &World, now: Instant) {
        if changed_zone {
            self.snap(world, now);
            return;
        }
        self.sync_roamers(world, now);
        self.refresh_sprint(now);
        let tiles = hero_from.distance(world.hero);
        if tiles == 0 {
            self.hero_from = world.hero;
            self.duration = Duration::ZERO;
            self.sprinting_step = false;
            return;
        }
        self.hero_from = hero_from;
        self.hero_left_foot = !self.hero_left_foot;
        self.sliding = tiles > 1;
        let can_sprint = !self.sliding && self.shift_held && !self.exhausted && self.sprint_energy >= SPRINT_STEP_COST;
        if can_sprint {
            self.sprint_energy = (self.sprint_energy - SPRINT_STEP_COST).max(0.0);
            if self.sprint_energy < SPRINT_STEP_COST {
                self.exhausted = true;
            }
            self.sprinting_step = true;
        } else {
            self.sprinting_step = false;
        }
        self.sprint_updated = now;
        // Steps taken back to back join up exactly, even though the next one only starts on the next
        // animation frame, so holding a key walks at a perfectly even pace.
        let previous_end = self.started + self.duration;
        let continuing = !self.duration.is_zero() && now.saturating_duration_since(previous_end) < CHAIN_WINDOW;
        self.started = if continuing { previous_end.min(now) } else { now };
        self.duration = if self.sliding {
            SLIDE_TILE * tiles
        } else if self.sprinting_step {
            if world.mired() { BOG_SPRINT_STEP } else { SPRINT_STEP }
        } else if world.mired() {
            BOG_STEP
        } else {
            STEP
        };
    }

    /// Updates each roamer's independent glide state after [`World::tick_roamers`], starting a
    /// smooth glide for any monster that just stepped (or phased) onto a nearby tile.
    pub fn sync_roamers(&mut self, world: &World, now: Instant) {
        self.roamers.retain(|id, _| world.roamers.iter().any(|r| r.id == *id));
        for roamer in &world.roamers {
            match self.roamers.get_mut(&roamer.id) {
                Some(entry) if entry.to != roamer.pos => {
                    let dist = entry.to.distance(roamer.pos);
                    if (1..=2).contains(&dist) {
                        entry.from = entry.to;
                        entry.to = roamer.pos;
                        entry.started = now;
                        entry.duration = Duration::from_millis(roamer.glide_ms() as u64);
                        entry.left_foot = !entry.left_foot;
                    } else {
                        *entry = RoamerGlide::stationary(roamer.pos, now);
                    }
                }
                Some(_) => {}
                None => {
                    self.roamers.insert(roamer.id, RoamerGlide::stationary(roamer.pos, now));
                }
            }
        }
    }

    /// Draws everyone where they stand, with no gliding.
    pub fn snap(&mut self, world: &World, now: Instant) {
        self.hero_from = world.hero;
        self.duration = Duration::ZERO;
        self.roamers = world.roamers.iter().map(|r| (r.id, RoamerGlide::stationary(r.pos, now))).collect();
    }

    /// How far through the current hero step, from 0 to 1.
    fn progress(&self, now: Instant) -> f32 {
        if self.duration.is_zero() {
            return 1.0;
        }
        (now.saturating_duration_since(self.started).as_secs_f32() / self.duration.as_secs_f32()).min(1.0)
    }

    pub fn hero(&self, world: &World, now: Instant) -> Glide {
        let t = self.progress(now);
        let stride = (!self.sliding && t < 1.0).then_some(t);
        glide(self.hero_from, world.hero, t, stride, self.hero_left_foot)
    }

    /// Where to draw each of [`World::roamers`], in the same order.
    pub fn roamers(&self, world: &World, now: Instant) -> Vec<Glide> {
        world
            .roamers
            .iter()
            .map(|roamer| {
                self.roamers
                    .get(&roamer.id)
                    .map_or_else(|| Glide::at(roamer.pos), |g| g.at(now))
            })
            .collect()
    }
}

/// Moves at an even pace, so steps taken back to back join into one smooth walk.
fn glide(from: Pos, to: Pos, t: f32, stride: Option<f32>, left_foot: bool) -> Glide {
    Glide {
        x: from.x as f32 + (to.x - from.x) as f32 * t,
        y: from.y as f32 + (to.y - from.y) as f32 * t,
        stride,
        left_foot: stride.is_some() && left_foot,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gliding_goes_from_the_old_tile_to_the_new_one() {
        let from = Pos { x: 3, y: 5 };
        let to = Pos { x: 4, y: 5 };
        assert_eq!(glide(from, to, 0.0, None, false), Glide { x: 3.0, y: 5.0, stride: None, left_foot: false });
        assert_eq!(glide(from, to, 0.5, None, false), Glide { x: 3.5, y: 5.0, stride: None, left_foot: false });
        assert_eq!(glide(from, to, 1.0, None, false), Glide::at(to));
    }

    #[test]
    fn keys_pressed_mid_step_wait_for_it_to_finish() {
        let world = World::new(&mut rand::rng());
        let now = Instant::now();
        let mut walk = Walk::new(&world, now);
        assert_eq!(walk.press(Dir::Up, now), Some(Dir::Up), "standing still, the hero steps at once");
        walk.duration = STEP;
        walk.started = now;
        assert_eq!(walk.press(Dir::Left, now), None, "mid-step, the press waits");
        walk.release(Dir::Left);
        assert_eq!(walk.next_step(now), None);
        assert_eq!(walk.next_step(now + STEP), Some(Dir::Left), "a quick tap still counts");
        assert_eq!(walk.next_step(now + STEP), Some(Dir::Up), "then keep going while Up is held");
        walk.release(Dir::Up);
        assert_eq!(walk.next_step(now + STEP), None);
    }

    #[test]
    fn roamers_glide_independently_of_the_hero() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.hero = Pos { x: 10, y: 17 };
        world.step(Dir::Down, &mut rng); // enters Greenhollow
        let now = Instant::now();
        let mut walk = Walk::new(&world, now);
        assert!(!walk.roamers_moving(now));

        let old_pos = world.roamers[0].pos;
        world.roamers[0].pos = Pos { x: old_pos.x + 1, y: old_pos.y };
        walk.sync_roamers(&world, now);
        assert!(walk.roamers_moving(now));
        assert!(walk.busy(now));
        assert!(!walk.moving(now), "hero is still standing still");

        let mid = walk.roamers(&world, now + Duration::from_millis(80))[0];
        assert!(mid.x > old_pos.x as f32 && mid.x < (old_pos.x + 1) as f32);
        let done = walk.roamers(&world, now + Duration::from_millis(500))[0];
        assert_eq!(done, Glide::at(world.roamers[0].pos));
    }

    #[test]
    fn wading_through_bog_slows_the_hero_down() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.zone = crate::world::Zone::FenmireMarsh;
        world.roamers.clear();
        world.hero = Pos { x: 4, y: 4 }; // Bog
        let now = Instant::now();
        let mut walk = Walk::new(&world, now);
        world.hero = Pos { x: 5, y: 4 }; // Bog
        walk.start_hero(Pos { x: 4, y: 4 }, false, &world, now);
        assert_eq!(walk.duration, BOG_STEP);
        assert!(walk.moving(now + STEP), "still mid-step after a normal step's time");
        assert!(!walk.moving(now + BOG_STEP));
    }

    #[test]
    fn sprinting_speeds_up_steps_drains_energy_and_recharges() {
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        let now = Instant::now();
        let mut walk = Walk::new(&world, now);
        walk.set_sprint(true, now);
        let from = world.hero;
        world.hero = from.step(Dir::Right);
        walk.start_hero(from, false, &world, now);
        assert_eq!(walk.duration, SPRINT_STEP);
        assert!(walk.is_sprinting(now));
        assert!(walk.sprint_energy(now) < MAX_SPRINT_ENERGY);

        // Once the step ends and time passes, sprint energy recharges back to full.
        let later = now + SPRINT_STEP + Duration::from_secs(2);
        assert!(!walk.is_sprinting(later));
        assert_eq!(walk.sprint_energy(later), MAX_SPRINT_ENERGY);
    }
}
