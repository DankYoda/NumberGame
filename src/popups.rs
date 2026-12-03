//! Battle animation timing: hit flashes, floating damage numbers, attack lunges,
//! knockback recoil, screen shake, attack VFX, distance easing, and victory fade.
//!
//! Every hit from a turn becomes a `Popup`. Several hits on the same target
//! (a strike and then bleeding, say) are staggered so each number, flash, and
//! effect can be seen on its own.

use iced::time::{Duration, Instant};
use iced::Color;

use crate::battle::{Hit, HitKind, Target};

/// How long a damage number floats before it disappears.
const LIFETIME: Duration = Duration::from_millis(900);
/// Gap between hits on the same target.
const STAGGER: Duration = Duration::from_millis(220);
/// How long a sprite blinks after a hit, and how long each on/off blink lasts.
const FLASH_DURATION: Duration = Duration::from_millis(360);
const FLASH_BLINK: Duration = Duration::from_millis(90);
/// Duration of an attacker's lunge, defender's recoil, attack VFX, and camera shake.
const LUNGE_DURATION: Duration = Duration::from_millis(280);
const RECOIL_DURATION: Duration = Duration::from_millis(220);
const EFFECT_DURATION: Duration = Duration::from_millis(320);
const SHAKE_DURATION: Duration = Duration::from_millis(240);
/// How long combatants take to glide to a new battle distance.
const MOVE_DURATION: Duration = Duration::from_millis(260);
/// Beat before a defeated monster starts fading out, and the fade duration.
const DEFEAT_DELAY: Duration = Duration::from_millis(180);
const DEFEAT_FADE: Duration = Duration::from_millis(480);

const HERO_DAMAGE: Color = Color::from_rgb(0.94, 0.27, 0.27);
const MONSTER_DAMAGE: Color = Color::WHITE;
const CRITICAL_DAMAGE: Color = Color::from_rgb(0.98, 0.80, 0.08);
const BLEED_DAMAGE: Color = Color::from_rgb(0.95, 0.45, 0.50);

struct Popup {
    hit: Hit,
    /// When this popup appears. Can be in the future for a staggered hit.
    start: Instant,
    /// Sideways nudge so stacked numbers don't overlap exactly.
    nudge: f32,
}

/// One floating damage number, ready to draw on the battle stage.
#[derive(Debug, Clone)]
pub struct ActiveNumber {
    pub target: Target,
    pub text: String,
    pub color: Color,
    pub size: f32,
    /// 0.0 when it appears, 1.0 when it's gone.
    pub progress: f32,
    pub nudge: f32,
}

/// One active slash, arrow, bleed splash, or flame burst, ready to draw on the stage.
#[derive(Debug, Clone, Copy)]
pub struct ActiveEffect {
    pub target: Target,
    pub kind: HitKind,
    pub critical: bool,
    /// 0.0 at start, 1.0 when finished.
    pub progress: f32,
}

pub struct Popups {
    list: Vec<Popup>,
    started_at: Instant,
    from_distance: f32,
    to_distance: f32,
    moved_at: Instant,
    ended_at: Option<Instant>,
}

impl Default for Popups {
    fn default() -> Self {
        let now = Instant::now();
        Popups {
            list: Vec::new(),
            started_at: now,
            from_distance: 2.0,
            to_distance: 2.0,
            moved_at: now,
            ended_at: None,
        }
    }
}

impl Popups {
    /// Resets all stage animations for a newly started battle.
    pub fn start_battle(&mut self, distance: u32, now: Instant) {
        self.list.clear();
        self.started_at = now;
        self.from_distance = distance as f32;
        self.to_distance = distance as f32;
        self.moved_at = now;
        self.ended_at = None;
    }

    /// Records the results of a turn: hits, any distance change, and whether the battle just ended.
    pub fn on_turn(&mut self, hits: &[Hit], prev_distance: u32, new_distance: u32, ended: bool, now: Instant) {
        if new_distance != prev_distance {
            self.from_distance = self.display_distance(prev_distance, now);
            self.to_distance = new_distance as f32;
            self.moved_at = now;
        }
        self.add_hits(hits, now);
        if ended && self.ended_at.is_none() {
            self.ended_at = Some(now);
        }
    }

    /// Queues one popup per hit, staggering repeat hits on the same target.
    pub fn add_hits(&mut self, hits: &[Hit], now: Instant) {
        for target in [Target::Hero, Target::Monster] {
            for (i, hit) in hits.iter().filter(|hit| hit.target == target).enumerate() {
                let nudge = [0.0, 14.0, -14.0][i % 3];
                self.list.push(Popup { hit: *hit, start: now + STAGGER * i as u32, nudge });
            }
        }
    }

    /// Drops popups that have finished.
    pub fn tick(&mut self, now: Instant) {
        self.list.retain(|p| now < p.start + LIFETIME);
    }

    pub fn clear(&mut self) {
        self.list.clear();
        self.ended_at = None;
    }

    /// True while any hit popup is still animating.
    pub fn is_active(&self) -> bool {
        !self.list.is_empty()
    }

    /// Seconds since this battle began, for smooth idle cycles and ambient particles.
    pub fn elapsed_secs(&self, now: Instant) -> f32 {
        now.checked_duration_since(self.started_at).map_or(0.0, |d| d.as_secs_f32())
    }

    /// Smoothly interpolated battle distance for gliding combatants across the stage.
    pub fn display_distance(&self, current: u32, now: Instant) -> f32 {
        if (self.to_distance - current as f32).abs() > 0.01 {
            return current as f32;
        }
        let t = now
            .checked_duration_since(self.moved_at)
            .map_or(1.0, |d| (d.as_secs_f32() / MOVE_DURATION.as_secs_f32()).clamp(0.0, 1.0));
        let eased = 1.0 - (1.0 - t).powi(3);
        self.from_distance + (self.to_distance - self.from_distance) * eased
    }

    /// Opacity of the defeated combatant (1.0 while alive, fading to 0.0 after defeat).
    pub fn defeat_visibility(&self, now: Instant) -> f32 {
        let Some(ended_at) = self.ended_at else {
            return 1.0;
        };
        let Some(after_delay) = now.checked_duration_since(ended_at + DEFEAT_DELAY) else {
            return 1.0;
        };
        (1.0 - after_delay.as_secs_f32() / DEFEAT_FADE.as_secs_f32()).clamp(0.0, 1.0)
    }

    /// Whether `target`'s sprite should be drawn white right now: it blinks on and off.
    pub fn flashing(&self, target: Target, now: Instant) -> bool {
        self.list.iter().filter(|p| p.hit.target == target).any(|p| {
            now.checked_duration_since(p.start).is_some_and(|elapsed| {
                elapsed < FLASH_DURATION && (elapsed.as_millis() / FLASH_BLINK.as_millis()).is_multiple_of(2)
            })
        })
    }

    /// Forward lunge offset in screen pixels (+ right for Hero, - left for Monster).
    pub fn lunge_offset(&self, actor: Target, now: Instant) -> f32 {
        let struck = match actor {
            Target::Hero => Target::Monster,
            Target::Monster => Target::Hero,
        };
        let dir = if actor == Target::Hero { 1.0 } else { -1.0 };
        let mut best = 0.0_f32;
        for p in self.list.iter().filter(|p| p.hit.target == struck) {
            if !matches!(p.hit.kind, HitKind::Melee | HitKind::Power) {
                continue;
            }
            let Some(elapsed) = now.checked_duration_since(p.start) else {
                continue;
            };
            let t = elapsed.as_secs_f32() / LUNGE_DURATION.as_secs_f32();
            if t < 1.0 {
                // Fast forward snap peaking at t = 0.25, smooth return to rest.
                let curve = if t < 0.25 { t / 0.25 } else { 1.0 - (t - 0.25) / 0.75 };
                let reach = if p.hit.kind == HitKind::Power { 36.0 } else { 24.0 };
                best = best.max(curve * reach);
            }
        }
        best * dir
    }

    /// Brief knockback kick in screen pixels (- left for Hero, + right for Monster).
    pub fn recoil_offset(&self, target: Target, now: Instant) -> f32 {
        let dir = if target == Target::Hero { -1.0 } else { 1.0 };
        let mut best = 0.0_f32;
        for p in self.list.iter().filter(|p| p.hit.target == target) {
            if p.hit.kind == HitKind::Bleed {
                continue;
            }
            let Some(elapsed) = now.checked_duration_since(p.start) else {
                continue;
            };
            let t = elapsed.as_secs_f32() / RECOIL_DURATION.as_secs_f32();
            if t < 1.0 {
                let kick = if p.hit.critical || matches!(p.hit.kind, HitKind::Power | HitKind::Burst) {
                    16.0
                } else {
                    10.0
                };
                best = best.max((1.0 - t).powi(2) * kick);
            }
        }
        best * dir
    }

    /// Stage camera shake `(dx, dy)` in screen pixels on criticals, heavy/power strikes, and bursts.
    pub fn screen_shake(&self, now: Instant) -> (f32, f32) {
        let mut amp = 0.0_f32;
        let mut phase = 0.0_f32;
        for p in &self.list {
            let heavy = p.hit.critical || matches!(p.hit.kind, HitKind::Power | HitKind::Burst);
            if !heavy {
                continue;
            }
            let Some(elapsed) = now.checked_duration_since(p.start) else {
                continue;
            };
            let t = elapsed.as_secs_f32() / SHAKE_DURATION.as_secs_f32();
            if t < 1.0 {
                let strength = (1.0 - t) * if p.hit.critical { 6.0 } else { 4.0 };
                if strength > amp {
                    amp = strength;
                    phase = elapsed.as_secs_f32() * 65.0;
                }
            }
        }
        if amp <= 0.0 {
            (0.0, 0.0)
        } else {
            (phase.sin() * amp, (phase * 1.3).cos() * amp * 0.6)
        }
    }

    /// All currently animating attack effects (slashes, arrows, bleed splashes, flame bursts).
    pub fn active_effects(&self, now: Instant) -> Vec<ActiveEffect> {
        self.list
            .iter()
            .filter_map(|p| {
                let elapsed = now.checked_duration_since(p.start)?;
                let progress = elapsed.as_secs_f32() / EFFECT_DURATION.as_secs_f32();
                (progress < 1.0).then_some(ActiveEffect {
                    target: p.hit.target,
                    kind: p.hit.kind,
                    critical: p.hit.critical,
                    progress,
                })
            })
            .collect()
    }

    /// All currently floating damage numbers across both combatants.
    pub fn active_numbers(&self, now: Instant) -> Vec<ActiveNumber> {
        self.list
            .iter()
            .filter_map(|p| {
                let elapsed = now.checked_duration_since(p.start)?;
                let progress = elapsed.as_secs_f32() / LIFETIME.as_secs_f32();
                (progress < 1.0).then(|| ActiveNumber {
                    target: p.hit.target,
                    text: if p.hit.critical {
                        format!("{}!", p.hit.damage)
                    } else {
                        p.hit.damage.to_string()
                    },
                    color: if p.hit.critical {
                        CRITICAL_DAMAGE
                    } else if p.hit.kind == HitKind::Bleed {
                        BLEED_DAMAGE
                    } else if p.hit.target == Target::Hero {
                        HERO_DAMAGE
                    } else {
                        MONSTER_DAMAGE
                    },
                    size: if p.hit.critical { 28.0 } else { 20.0 },
                    progress,
                    nudge: p.nudge,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(target: Target) -> Hit {
        Hit { target, damage: 5, critical: false, kind: HitKind::Melee }
    }

    #[test]
    fn repeat_hits_on_one_target_are_staggered() {
        let now = Instant::now();
        let mut popups = Popups::default();
        popups.add_hits(&[hit(Target::Monster), hit(Target::Hero), hit(Target::Monster)], now);

        // Both targets flash right away; the monster's second hit waits its turn.
        assert!(popups.flashing(Target::Hero, now));
        assert!(popups.flashing(Target::Monster, now));
        let second_monster_hit = popups.list.iter().filter(|p| p.hit.target == Target::Monster).nth(1).unwrap();
        assert_eq!(second_monster_hit.start, now + STAGGER);
        assert!(popups.flashing(Target::Monster, now + STAGGER));
    }

    #[test]
    fn popups_expire() {
        let now = Instant::now();
        let mut popups = Popups::default();
        popups.add_hits(&[hit(Target::Hero), hit(Target::Hero)], now);
        popups.tick(now + LIFETIME);
        assert!(popups.is_active(), "the staggered second hit is still floating");
        popups.tick(now + STAGGER + LIFETIME);
        assert!(!popups.is_active());
    }

    #[test]
    fn melee_hits_lunge_and_ranged_hits_do_not() {
        let now = Instant::now();
        let mut popups = Popups::default();
        popups.add_hits(&[Hit { target: Target::Monster, damage: 10, critical: false, kind: HitKind::Melee }], now);
        let peak = now + Duration::from_millis(70);
        assert!(popups.lunge_offset(Target::Hero, peak) > 10.0);
        assert!(popups.recoil_offset(Target::Monster, peak) > 0.0);

        popups.clear();
        popups.add_hits(&[Hit { target: Target::Monster, damage: 10, critical: false, kind: HitKind::Ranged }], now);
        assert_eq!(popups.lunge_offset(Target::Hero, peak), 0.0);
        assert!(popups.recoil_offset(Target::Monster, peak) > 0.0);
    }

    #[test]
    fn distance_glides_smoothly_and_defeat_fades() {
        let now = Instant::now();
        let mut popups = Popups::default();
        popups.start_battle(2, now);
        popups.on_turn(&[], 2, 1, false, now);
        let mid = popups.display_distance(1, now + Duration::from_millis(100));
        assert!(mid > 1.0 && mid < 2.0, "expected mid-glide distance, got {mid}");
        assert!((popups.display_distance(1, now + MOVE_DURATION) - 1.0).abs() < 0.01);

        popups.on_turn(&[], 1, 1, true, now);
        assert_eq!(popups.defeat_visibility(now), 1.0);
        assert_eq!(popups.defeat_visibility(now + DEFEAT_DELAY + DEFEAT_FADE), 0.0);
    }
}
