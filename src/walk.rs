//! Smooth movement on the world map.
//!
//! The world itself moves in whole tiles. This module only remembers where everyone was drawn
//! before the last step and when that step started, so the map can glide the hero, the monsters
//! and the camera between tiles instead of snapping. It also tracks which direction keys are held,
//! so holding a key walks at a steady pace instead of at the operating system's key repeat rate.

use iced::time::{Duration, Instant};

use crate::world::{Dir, Pos, World};

/// How long one step from tile to tile takes.
const STEP: Duration = Duration::from_millis(150);
/// How long each tile of a slide across ice takes. Faster than walking, since the hero is skidding.
const SLIDE_TILE: Duration = Duration::from_millis(70);

/// A step that starts within this long of the last one ending carries straight on from it.
const CHAIN_WINDOW: Duration = Duration::from_millis(40);

/// Where to draw something partway through a step, in fractional map tiles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glide {
    pub x: f32,
    pub y: f32,
    /// How far through a walking step, from 0 to 1, for the little hop. `None` when sliding or standing.
    pub stride: Option<f32>,
}

impl Glide {
    pub fn at(pos: Pos) -> Self {
        Glide { x: pos.x as f32, y: pos.y as f32, stride: None }
    }
}

pub struct Walk {
    hero_from: Pos,
    /// Each roamer's position before the last step, matched to [`World::roamers`] by index.
    roamers_from: Vec<Pos>,
    started: Instant,
    duration: Duration,
    /// Whether the hero slid across ice rather than walked.
    sliding: bool,
    /// Direction keys being held down, most recently pressed last.
    held: Vec<Dir>,
    /// A key pressed mid-step, so a quick tap still takes a step once the current one ends.
    queued: Option<Dir>,
}

impl Walk {
    pub fn new(world: &World, now: Instant) -> Self {
        Walk {
            hero_from: world.hero,
            roamers_from: world.roamers.iter().map(|r| r.pos).collect(),
            started: now,
            duration: Duration::ZERO,
            sliding: false,
            held: Vec::new(),
            queued: None,
        }
    }

    /// Whether a step is still being animated.
    pub fn moving(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.started) < self.duration
    }

    /// Whether the map needs animation frames: a step is underway, or a key is waiting to take the next one.
    pub fn busy(&self, now: Instant) -> bool {
        self.moving(now) || self.queued.is_some() || !self.held.is_empty()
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
    }

    /// Once the current step has finished, the direction to take the next one in: a tapped key first,
    /// then whichever held key was pressed last.
    pub fn next_step(&mut self, now: Instant) -> Option<Dir> {
        if self.moving(now) {
            return None;
        }
        self.queued.take().or_else(|| self.held.last().copied())
    }

    /// Call just before the world takes a step, so the next frame can glide from here.
    pub fn snapshot(world: &World) -> (Pos, Vec<Pos>) {
        (world.hero, world.roamers.iter().map(|r| r.pos).collect())
    }

    /// Starts gliding from `before` (a [`Walk::snapshot`]) to wherever the world is now. Changing
    /// zones or anything else that isn't a short move snaps straight there.
    pub fn start(&mut self, before: (Pos, Vec<Pos>), changed_zone: bool, world: &World, now: Instant) {
        let (hero_from, roamers_from) = before;
        let tiles = hero_from.distance(world.hero);
        if changed_zone || tiles == 0 {
            self.snap(world);
            return;
        }
        // A monster that was caught or a new one appearing shifts the list; only glide when it still lines up.
        let roamers_line_up = roamers_from.len() <= world.roamers.len()
            && roamers_from.iter().zip(&world.roamers).all(|(from, now)| from.distance(now.pos) <= 2);
        self.roamers_from = if roamers_line_up { roamers_from } else { world.roamers.iter().map(|r| r.pos).collect() };
        self.hero_from = hero_from;
        self.sliding = tiles > 1;
        // Steps taken back to back join up exactly, even though the next one only starts on the next
        // animation frame, so holding a key walks at a perfectly even pace.
        let previous_end = self.started + self.duration;
        let continuing = !self.duration.is_zero() && now.saturating_duration_since(previous_end) < CHAIN_WINDOW;
        self.started = if continuing { previous_end.min(now) } else { now };
        self.duration = if self.sliding { SLIDE_TILE * tiles } else { STEP };
    }

    /// Draws everyone where they stand, with no gliding.
    pub fn snap(&mut self, world: &World) {
        self.hero_from = world.hero;
        self.roamers_from = world.roamers.iter().map(|r| r.pos).collect();
        self.duration = Duration::ZERO;
    }

    /// How far through the current step, from 0 to 1.
    fn progress(&self, now: Instant) -> f32 {
        if self.duration.is_zero() {
            return 1.0;
        }
        (now.saturating_duration_since(self.started).as_secs_f32() / self.duration.as_secs_f32()).min(1.0)
    }

    pub fn hero(&self, world: &World, now: Instant) -> Glide {
        let t = self.progress(now);
        let stride = (!self.sliding && t < 1.0).then_some(t);
        glide(self.hero_from, world.hero, t, stride)
    }

    /// Where to draw each of [`World::roamers`], in the same order.
    pub fn roamers(&self, world: &World, now: Instant) -> Vec<Glide> {
        let t = self.progress(now);
        world
            .roamers
            .iter()
            .enumerate()
            .map(|(i, roamer)| {
                let from = self.roamers_from.get(i).copied().unwrap_or(roamer.pos);
                let stride = (from != roamer.pos && t < 1.0).then_some(t);
                glide(from, roamer.pos, t, stride)
            })
            .collect()
    }
}

/// Moves at an even pace, so steps taken back to back join into one smooth walk.
fn glide(from: Pos, to: Pos, t: f32, stride: Option<f32>) -> Glide {
    Glide {
        x: from.x as f32 + (to.x - from.x) as f32 * t,
        y: from.y as f32 + (to.y - from.y) as f32 * t,
        stride,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gliding_goes_from_the_old_tile_to_the_new_one() {
        let from = Pos { x: 3, y: 5 };
        let to = Pos { x: 4, y: 5 };
        assert_eq!(glide(from, to, 0.0, None), Glide { x: 3.0, y: 5.0, stride: None });
        assert_eq!(glide(from, to, 0.5, None), Glide { x: 3.5, y: 5.0, stride: None });
        assert_eq!(glide(from, to, 1.0, None), Glide::at(to));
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
}
