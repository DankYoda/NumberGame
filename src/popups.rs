//! Hit feedback: a sprite flashes white and a damage number floats up off it.
//!
//! Every hit from a turn becomes a `Popup`. Several hits on the same target
//! (a strike and then bleeding, say) are staggered so each number and flash
//! can be seen on its own.

use iced::mouse;
use iced::time::{Duration, Instant};
use iced::widget::canvas::{self, Canvas};
use iced::widget::text::Alignment;
use iced::{alignment, Color, Element, Length, Pixels, Point, Rectangle, Renderer, Theme, Vector};

use crate::battle::{Hit, Target};

/// How long a damage number floats before it disappears.
const LIFETIME: Duration = Duration::from_millis(900);
/// Gap between hits on the same target.
const STAGGER: Duration = Duration::from_millis(220);
/// How long a sprite blinks after a hit, and how long each on/off blink lasts.
const FLASH_DURATION: Duration = Duration::from_millis(360);
const FLASH_BLINK: Duration = Duration::from_millis(90);

const HERO_DAMAGE: Color = Color::from_rgb(0.94, 0.27, 0.27);
const MONSTER_DAMAGE: Color = Color::WHITE;
const CRITICAL_DAMAGE: Color = Color::from_rgb(0.98, 0.80, 0.08);

struct Popup {
    hit: Hit,
    /// When this popup appears. Can be in the future for a staggered hit.
    start: Instant,
    /// Sideways nudge so stacked numbers don't overlap exactly.
    nudge: f32,
}

#[derive(Default)]
pub struct Popups {
    list: Vec<Popup>,
}

impl Popups {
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
    }

    /// True while anything is still animating, so the clock should keep running.
    pub fn is_active(&self) -> bool {
        !self.list.is_empty()
    }

    /// Whether `target`'s sprite should be drawn white right now: it blinks on and off.
    pub fn flashing(&self, target: Target, now: Instant) -> bool {
        self.list.iter().filter(|p| p.hit.target == target).any(|p| {
            now.checked_duration_since(p.start).is_some_and(|elapsed| {
                elapsed < FLASH_DURATION && (elapsed.as_millis() / FLASH_BLINK.as_millis()) % 2 == 0
            })
        })
    }

    /// A transparent layer, `size` pixels square, with `target`'s damage numbers on it.
    /// Meant to be stacked on top of the target's sprite.
    pub fn view<'a, Message: 'a>(&self, target: Target, now: Instant, size: f32) -> Element<'a, Message> {
        let numbers = self
            .list
            .iter()
            .filter(|p| p.hit.target == target)
            .filter_map(|p| {
                let elapsed = now.checked_duration_since(p.start)?;
                let progress = elapsed.as_secs_f32() / LIFETIME.as_secs_f32();
                (progress < 1.0).then(|| Number {
                    text: p.hit.damage.to_string(),
                    color: if p.hit.critical {
                        CRITICAL_DAMAGE
                    } else if target == Target::Hero {
                        HERO_DAMAGE
                    } else {
                        MONSTER_DAMAGE
                    },
                    size: if p.hit.critical { 28.0 } else { 20.0 },
                    progress,
                    nudge: p.nudge,
                })
            })
            .collect();
        Canvas::new(Numbers(numbers)).width(Length::Fixed(size)).height(Length::Fixed(size)).into()
    }
}

/// One damage number, ready to draw.
struct Number {
    text: String,
    color: Color,
    size: f32,
    /// 0.0 when it appears, 1.0 when it's gone.
    progress: f32,
    nudge: f32,
}

struct Numbers(Vec<Number>);

impl<Message> canvas::Program<Message> for Numbers {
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
        for number in &self.0 {
            // Ease out: rise quickly, then slow down. Fade over the last 40%.
            let rise = 1.0 - (1.0 - number.progress).powi(2);
            let alpha = if number.progress < 0.6 { 1.0 } else { (1.0 - number.progress) / 0.4 };
            let position = Point::new(
                bounds.width / 2.0 + number.nudge,
                bounds.height * 0.55 - rise * bounds.height * 0.4,
            );
            let text = |offset: Vector, color: Color| canvas::Text {
                content: number.text.clone(),
                position: position + offset,
                color: Color { a: alpha, ..color },
                size: Pixels(number.size),
                align_x: Alignment::Center,
                align_y: alignment::Vertical::Center,
                ..canvas::Text::default()
            };
            // A dark outline keeps the number readable over any sprite.
            for offset in [Vector::new(-1.5, 0.0), Vector::new(1.5, 0.0), Vector::new(0.0, -1.5), Vector::new(0.0, 1.5)] {
                frame.fill_text(text(offset, Color::BLACK));
            }
            frame.fill_text(text(Vector::ZERO, number.color));
        }
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(target: Target) -> Hit {
        Hit { target, damage: 5, critical: false }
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
}
