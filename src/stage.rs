//! Pixel-art battle stage: zone-themed backdrops for every region, visual distance positioning,
//! idle motion, attack lunges and recoil, slash/arrow/burst VFX, status cues, and floating damage numbers.

use std::f32::consts::TAU;

use iced::mouse;
use iced::time::Instant;
use iced::widget::canvas::{self, Canvas, Frame, Path, Stroke};
use iced::widget::text::Alignment;
use iced::{alignment, Color, Element, Length, Pixels, Point, Rectangle, Renderer, Size, Theme, Vector};

use crate::battle::{Battle, HitKind, Outcome, Target, MAX_DISTANCE};
use crate::hero::Hero;
use crate::monster::{Intent, Quirk};
use crate::popups::{ActiveEffect, ActiveNumber, Popups};
use crate::sprites::{self, rgb, Sprite, Surface, SIZE};
use crate::world::Zone;

/// Height of the battle stage canvas in logical screen pixels.
pub const STAGE_HEIGHT: f32 = 232.0;
/// Screen pixels per backdrop pixel-art block.
const BG_PX: f32 = 4.0;
/// Screen pixels per combatant sprite pixel.
const SPRITE_PX: f32 = 5.0;

const fn rgba(hex: u32, a: f32) -> Color {
    Color { a, ..rgb(hex) }
}

/// A `Surface` adapter that multiplies every drawn pixel's alpha, used for fading out defeated sprites.
struct AlphaSurface<'a> {
    frame: &'a mut Frame,
    alpha: f32,
}

impl Surface for AlphaSurface<'_> {
    fn fill(&mut self, at: Point, size: Size, color: Color) {
        self.frame.fill_rectangle(at, size, Color { a: color.a * self.alpha, ..color });
    }
}

/// Snapshot of the current battle state ready to render onto the stage canvas.
pub struct BattleStage {
    zone: Zone,
    arena_wave: Option<u32>,
    hero_sprite: Sprite,
    monster_sprite: Option<Sprite>,
    monster_name: String,
    monster_quirk: Quirk,
    monster_elite: bool,
    monster_enraged: bool,
    monster_stunned: bool,
    monster_bleeding: bool,
    monster_weakened: bool,
    monster_sundered: bool,
    monster_pinned: bool,
    intent: Intent,
    hero_braced: bool,
    hero_sharpened: bool,
    hero_fortified: bool,
    distance: u32,
    display_distance: f32,
    in_reach: bool,
    ranged_weapon: bool,
    outcome: Option<Outcome>,
    elapsed: f32,
    defeat_visibility: f32,
    hero_flashing: bool,
    monster_flashing: bool,
    hero_lunge: f32,
    hero_recoil: f32,
    monster_lunge: f32,
    monster_recoil: f32,
    shake: (f32, f32),
    effects: Vec<ActiveEffect>,
    numbers: Vec<ActiveNumber>,
}

impl BattleStage {
    pub fn new(zone: Zone, hero: &Hero, battle: &Battle, popups: &Popups, now: Instant) -> Self {
        let monster = &battle.monster;
        BattleStage {
            zone,
            arena_wave: battle.arena,
            hero_sprite: sprites::hero(hero),
            monster_sprite: if monster.boss { sprites::boss(monster.species) } else { sprites::monster(monster.species) },
            monster_name: monster.name.clone(),
            monster_quirk: monster.quirk,
            monster_elite: monster.elite,
            monster_enraged: monster.enraged,
            monster_stunned: monster.statuses.stunned,
            monster_bleeding: monster.statuses.bleed_turns > 0,
            monster_weakened: monster.statuses.weakened > 0,
            monster_sundered: monster.statuses.sundered > 0,
            monster_pinned: monster.statuses.pinned > 0,
            intent: battle.intent,
            hero_braced: battle.braced,
            hero_sharpened: battle.sharpened,
            hero_fortified: battle.fortified,
            distance: battle.distance,
            display_distance: popups.display_distance(battle.distance, now),
            in_reach: battle.can_attack(hero),
            ranged_weapon: Battle::reach(hero) > 0,
            outcome: battle.outcome,
            elapsed: popups.elapsed_secs(now),
            defeat_visibility: popups.defeat_visibility(now),
            hero_flashing: popups.flashing(Target::Hero, now),
            monster_flashing: popups.flashing(Target::Monster, now),
            hero_lunge: popups.lunge_offset(Target::Hero, now),
            hero_recoil: popups.recoil_offset(Target::Hero, now),
            monster_lunge: popups.lunge_offset(Target::Monster, now),
            monster_recoil: popups.recoil_offset(Target::Monster, now),
            shake: popups.screen_shake(now),
            effects: popups.active_effects(now),
            numbers: popups.active_numbers(now),
        }
    }

    pub fn view<'a, Message: 'a>(self) -> Element<'a, Message> {
        Canvas::new(self).width(Length::Fill).height(Length::Fixed(STAGE_HEIGHT)).into()
    }
}

impl<Message> canvas::Program<Message> for BattleStage {
    type State = ();

    fn draw(&self, _state: &(), renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        let ground_y = (h * 0.77).floor();

        frame.with_save(|frame| {
            frame.translate(Vector::new(self.shake.0, self.shake.1));

            // 1. Zone-themed (or Pit Arena) pixel-art backdrop.
            if let Some(wave) = self.arena_wave {
                backdrop_pit_arena(frame, w, h, ground_y, self.elapsed, wave);
            } else {
                draw_backdrop(frame, self.zone, w, h, ground_y, self.elapsed);
            }

            // 2. Combatant resting & animated coordinates.
            let sprite_span = SIZE as f32 * SPRITE_PX;
            let cx = w * 0.5;
            let min_half_gap = sprite_span * 0.68;
            let max_half_gap = (w * 0.39).max(min_half_gap + 80.0);
            let step_gap = (max_half_gap - min_half_gap) / MAX_DISTANCE as f32;
            let half_gap = min_half_gap + self.display_distance * step_gap;

            let hero_cx = cx - half_gap + self.hero_lunge + self.hero_recoil;
            let monster_cx = cx + half_gap + self.monster_lunge + self.monster_recoil;

            // Ground distance ticks & range highlight between combatants.
            draw_distance_markers(
                frame,
                cx,
                ground_y,
                min_half_gap,
                step_gap,
                hero_cx,
                monster_cx,
                self.distance,
                self.in_reach,
                self.ranged_weapon,
            );

            // Idle vertical bob.
            let hero_alive = self.outcome != Some(Outcome::Lost);
            let monster_alive = self.outcome != Some(Outcome::Won);
            let hero_bob = if hero_alive { (self.elapsed * 3.1).sin() * 1.6 } else { 4.0 };
            let monster_bob = if !monster_alive {
                (1.0 - self.defeat_visibility) * 14.0
            } else if self.monster_stunned {
                0.0
            } else if self.monster_quirk == Quirk::Ethereal {
                (self.elapsed * 2.6 + 1.2).sin() * 4.5 - 4.0
            } else {
                (self.elapsed * 2.9 + 1.4).sin() * 1.8
            };

            let hero_origin = Point::new((hero_cx - sprite_span * 0.5).round(), (ground_y - sprite_span + hero_bob).round());
            let monster_origin = Point::new((monster_cx - sprite_span * 0.5).round(), (ground_y - sprite_span + monster_bob).round());

            // 3. Ground shadows.
            draw_ground_shadow(frame, hero_cx, ground_y, sprite_span * 0.72, 1.0);
            if self.defeat_visibility > 0.02 {
                draw_ground_shadow(frame, monster_cx, ground_y, sprite_span * 0.78, self.defeat_visibility);
            }

            // 4. Back-layer status auras (enraged / braced).
            if self.hero_braced && hero_alive {
                draw_braced_aura(frame, hero_cx, ground_y - sprite_span * 0.48, self.elapsed);
            }
            if self.monster_enraged && monster_alive {
                draw_enraged_aura(frame, monster_cx, ground_y - sprite_span * 0.48, self.elapsed);
            } else if self.monster_elite && monster_alive {
                let pulse = 0.25 + 0.12 * (self.elapsed * 4.0).sin();
                frame.fill(
                    &Path::circle(Point::new(monster_cx, ground_y - sprite_span * 0.48), sprite_span * 0.56),
                    Color { a: pulse, ..rgb(0xd946ef) },
                );
            }

            // 5. Hero sprite + dynamic battle pose (attack lean, braced crouch, or stride) + front buffs.
            let moving_distance = (self.display_distance - self.distance as f32).abs() > 0.08;
            let mut hero_sprite = self.hero_sprite;
            if hero_alive {
                if self.hero_lunge > 2.0 {
                    hero_sprite = hero_sprite.attack_pose(true);
                } else if moving_distance {
                    hero_sprite = hero_sprite.walk_pose(((self.elapsed * 12.0) as u32).is_multiple_of(2));
                } else if self.hero_braced {
                    hero_sprite = hero_sprite.guard_pose();
                }
            }
            if self.hero_flashing {
                hero_sprite = hero_sprite.tint(Color::WHITE, 0.85);
            } else if !hero_alive {
                hero_sprite = hero_sprite.tint(rgb(0x4a1d1d), 0.55);
            }
            hero_sprite.draw(frame, hero_origin, SPRITE_PX);
            if hero_alive {
                if self.hero_sharpened {
                    draw_sharpened_glint(frame, hero_origin, sprite_span, self.elapsed);
                }
                if self.hero_fortified {
                    draw_fortified_shield(frame, hero_cx + sprite_span * 0.55, ground_y - sprite_span * 0.48, self.elapsed);
                }
            }

            // 6. Monster sprite + dynamic lunge/stride pose + status/telegraph cues.
            if let Some(mut monster_sprite) = self.monster_sprite {
                if self.defeat_visibility > 0.02 {
                    if monster_alive {
                        if self.monster_lunge < -2.0 {
                            monster_sprite = monster_sprite.attack_pose(false);
                        } else if moving_distance && self.monster_quirk != Quirk::Ethereal {
                            monster_sprite = monster_sprite.walk_pose(((self.elapsed * 12.0) as u32).is_multiple_of(2));
                        }
                    }
                    if self.monster_flashing {
                        monster_sprite = monster_sprite.tint(Color::WHITE, 0.85);
                    } else if self.monster_enraged {
                        monster_sprite = monster_sprite.tint(rgb(0xdc2626), 0.35);
                    }
                    let outline = if self.monster_elite { Some(rgb(0xe879f9)) } else { None };
                    if self.defeat_visibility >= 0.99 {
                        match outline {
                            Some(color) => monster_sprite.draw_outlined(frame, monster_origin, SPRITE_PX, color),
                            None => monster_sprite.draw(frame, monster_origin, SPRITE_PX),
                        }
                    } else {
                        let mut faded = AlphaSurface { frame, alpha: self.defeat_visibility };
                        match outline {
                            Some(color) => monster_sprite.draw_outlined(&mut faded, monster_origin, SPRITE_PX, color),
                            None => monster_sprite.draw(&mut faded, monster_origin, SPRITE_PX),
                        }
                    }
                }
            }

            if monster_alive {
                if self.monster_pinned {
                    draw_pinned_arrow(frame, monster_cx - sprite_span * 0.28, ground_y - 4.0);
                }
                if self.monster_bleeding {
                    draw_bleed_drops(frame, monster_cx, monster_origin.y + sprite_span * 0.35, self.elapsed);
                }
                if self.monster_sundered {
                    draw_sunder_mark(frame, monster_cx - sprite_span * 0.42, monster_origin.y + sprite_span * 0.35);
                }
                if self.monster_weakened {
                    draw_weaken_arrows(frame, monster_cx + sprite_span * 0.42, monster_origin.y + sprite_span * 0.35, self.elapsed);
                }
                if self.monster_stunned {
                    draw_stun_stars(frame, monster_cx, monster_origin.y - 8.0, self.elapsed);
                } else {
                    draw_intent_cue(frame, self.intent, monster_cx, monster_origin.y - 12.0, self.elapsed);
                }
            }

            // 7. Active attack VFX (slashes, flying arrows, bleed bursts, volatile flames).
            let hero_mid = Point::new(hero_cx, ground_y - sprite_span * 0.52);
            let monster_mid = Point::new(monster_cx, ground_y - sprite_span * 0.52);
            for effect in &self.effects {
                draw_effect(frame, *effect, hero_mid, monster_mid);
            }

            // 8. Floating damage numbers directly over the struck combatant.
            for number in &self.numbers {
                let anchor_x = match number.target {
                    Target::Hero => hero_cx,
                    Target::Monster => monster_cx,
                };
                draw_damage_number(frame, number, anchor_x, ground_y - sprite_span * 0.9);
            }
        });

        // 9. Unshaken top overlay pills (zone/arena name + distance status) & crisp stage border.
        draw_stage_hud(
            &mut frame,
            self.zone,
            self.arena_wave,
            self.distance,
            &self.monster_name,
            self.in_reach,
            self.ranged_weapon,
            self.outcome,
            w,
        );
        draw_stage_border(&mut frame, w, h);

        vec![frame.into_geometry()]
    }
}

// ============================================================================
// Zone backdrops (all 8 zones)
// ============================================================================

fn draw_backdrop(frame: &mut Frame, zone: Zone, w: f32, h: f32, ground_y: f32, t: f32) {
    match zone {
        Zone::Bramblewick => backdrop_bramblewick(frame, w, h, ground_y, t),
        Zone::Greenhollow => backdrop_greenhollow(frame, w, h, ground_y, t),
        Zone::Darkwood => backdrop_darkwood(frame, w, h, ground_y, t),
        Zone::SunkenRuins => backdrop_sunken_ruins(frame, w, h, ground_y, t),
        Zone::GlowcapHollow => backdrop_glowcap_hollow(frame, w, h, ground_y, t),
        Zone::WindscourMesa => backdrop_windscour_mesa(frame, w, h, ground_y, t),
        Zone::Mirrormere => backdrop_mirrormere(frame, w, h, ground_y, t),
        Zone::Rustworks => backdrop_rustworks(frame, w, h, ground_y, t),
        // No monsters roam Saltmarrow, but if a fight ever happens there, it looks like the beach around it.
        Zone::SaltglassCoast | Zone::Saltmarrow => backdrop_saltglass_coast(frame, w, h, ground_y, t),
        // Bouts in the Pit are fought underground too.
        Zone::TrollCaverns | Zone::Burrowdeep => backdrop_troll_caverns(frame, w, h, ground_y, t),
        // No monsters roam Croakwater, but if a fight ever happens there, it looks like the marsh around it.
        Zone::FenmireMarsh | Zone::Croakwater => backdrop_fenmire_marsh(frame, w, h, ground_y, t),
        Zone::FrostspinePeaks | Zone::Quillhaven | Zone::Highroost => backdrop_frostspine_peaks(frame, w, h, ground_y, t),
        // No monsters roam Emberhold, but if a fight ever happens there, it looks like the wastes beside it.
        Zone::AshenWastes | Zone::Emberhold => backdrop_ashen_wastes(frame, w, h, ground_y, t),
        Zone::SunscorchDunes => backdrop_sunscorch_dunes(frame, w, h, ground_y, t),
        Zone::StarfallCrater => backdrop_starfall_crater(frame, w, h, ground_y, t),
    }
}

/// Horizontal sky gradient in crisp pixel bands.
fn sky_bands(frame: &mut Frame, w: f32, ground_y: f32, colors: &[Color]) {
    let band_h = (ground_y / colors.len() as f32).ceil();
    for (i, &color) in colors.iter().enumerate() {
        frame.fill_rectangle(Point::new(0.0, i as f32 * band_h), Size::new(w, band_h + 1.0), color);
    }
}

/// The shape of a rolling ridge of hills: how high it sits above the ground, how much it rolls,
/// how tightly, and where along the roll it starts.
struct Hills {
    height: f32,
    roll: f32,
    tightness: f32,
    phase: f32,
}

/// Rolling pixel hill ridge across the width.
fn pixel_hills(
    frame: &mut Frame,
    w: f32,
    ground_y: f32,
    Hills { height: base_height, roll: amp, tightness: freq, phase }: Hills,
    color: Color,
) {
    let cols = (w / BG_PX).ceil() as i32;
    for col in 0..cols {
        let x = col as f32 * BG_PX;
        let wave = (col as f32 * freq + phase).sin() * amp + (col as f32 * freq * 0.45 + phase * 1.7).cos() * (amp * 0.45);
        let top = (ground_y - base_height - wave).round().clamp(0.0, ground_y);
        frame.fill_rectangle(Point::new(x, top), Size::new(BG_PX + 0.5, ground_y - top), color);
    }
}

/// The shape of a range of jagged peaks: the height of their foothills, how much taller the peaks
/// rise, how far apart they stand, and where along the range it starts.
struct Peaks {
    base: f32,
    rise: f32,
    spacing: f32,
    phase: f32,
}

/// Jagged pixel mountain peaks across the width.
fn pixel_peaks(
    frame: &mut Frame,
    w: f32,
    ground_y: f32,
    Peaks { base: base_h, rise: peak_h, spacing: period, phase }: Peaks,
    rock: Color,
    snow: Option<Color>,
) {
    let cols = (w / BG_PX).ceil() as i32;
    for col in 0..cols {
        let x = col as f32 * BG_PX;
        let p = ((col as f32 + phase) / period).rem_euclid(1.0);
        let tri = 1.0 - (p * 2.0 - 1.0).abs();
        let secondary = 1.0 - ((((col as f32 + phase * 1.9) / (period * 0.63)).rem_euclid(1.0)) * 2.0 - 1.0).abs();
        let height = base_h + tri.max(secondary * 0.72) * peak_h;
        let top = (ground_y - height).round().clamp(0.0, ground_y);
        frame.fill_rectangle(Point::new(x, top), Size::new(BG_PX + 0.5, ground_y - top), rock);
        if let Some(snow_color) = snow {
            let cap = ((height - base_h) * 0.34).floor();
            if cap >= BG_PX {
                frame.fill_rectangle(Point::new(x, top), Size::new(BG_PX + 0.5, cap), snow_color);
            }
        }
    }
}

/// Pixel-art pine tree silhouette anchored at `base_y`.
fn pixel_pine(frame: &mut Frame, cx: f32, base_y: f32, scale: f32, foliage: Color, trunk: Color) {
    let p = BG_PX * scale;
    frame.fill_rectangle(Point::new(cx - p * 0.5, base_y - p * 2.0), Size::new(p, p * 2.0), trunk);
    for tier in 0..4 {
        let half_w = (4 - tier) as f32 * p * 0.7;
        let y = base_y - p * (2.5 + tier as f32 * 1.4);
        frame.fill_rectangle(Point::new(cx - half_w, y), Size::new(half_w * 2.0, p * 1.6), foliage);
    }
    frame.fill_rectangle(Point::new(cx - p * 0.5, base_y - p * 8.2), Size::new(p, p * 1.4), foliage);
}

/// Pixel-art round oak tree silhouette anchored at `base_y`.
fn pixel_oak(frame: &mut Frame, cx: f32, base_y: f32, scale: f32, foliage: Color, lit: Color, trunk: Color) {
    let p = BG_PX * scale;
    frame.fill_rectangle(Point::new(cx - p * 0.6, base_y - p * 2.6), Size::new(p * 1.2, p * 2.6), trunk);
    frame.fill_rectangle(Point::new(cx - p * 2.5, base_y - p * 5.2), Size::new(p * 5.0, p * 2.8), foliage);
    frame.fill_rectangle(Point::new(cx - p * 1.8, base_y - p * 6.4), Size::new(p * 3.6, p * 1.4), foliage);
    frame.fill_rectangle(Point::new(cx - p * 1.5, base_y - p * 5.8), Size::new(p * 1.6, p * 1.2), lit);
}

fn pixel_cloud(frame: &mut Frame, x: f32, y: f32, color: Color) {
    frame.fill_rectangle(Point::new(x, y), Size::new(40.0, 8.0), color);
    frame.fill_rectangle(Point::new(x + 8.0, y - 6.0), Size::new(22.0, 6.0), color);
}

fn backdrop_bramblewick(frame: &mut Frame, w: f32, h: f32, ground_y: f32, t: f32) {
    sky_bands(frame, w, ground_y, &[rgb(0x4b93cf), rgb(0x6ab0e3), rgb(0x96cdf0), rgb(0xc3e4f7)]);
    let drift = (t * 4.0) % (w + 80.0);
    pixel_cloud(frame, (drift + 60.0) % (w + 80.0) - 40.0, 26.0, rgba(0xffffff, 0.72));
    pixel_cloud(frame, (drift * 0.6 + 380.0) % (w + 80.0) - 40.0, 46.0, rgba(0xffffff, 0.58));

    pixel_hills(frame, w, ground_y, Hills { height: 38.0, roll: 12.0, tightness: 0.05, phase: 0.4 }, rgb(0x4f8e3b));
    pixel_hills(frame, w, ground_y, Hills { height: 20.0, roll: 6.0, tightness: 0.08, phase: 1.8 }, rgb(0x3f7b2c));

    // Distant village cottage silhouette & wooden fence posts.
    let cx = w * 0.20;
    frame.fill_rectangle(Point::new(cx, ground_y - 34.0), Size::new(44.0, 24.0), rgb(0xd9ccb0));
    frame.fill_rectangle(Point::new(cx - 4.0, ground_y - 46.0), Size::new(52.0, 14.0), rgb(0xa0402e));
    frame.fill_rectangle(Point::new(cx + 8.0, ground_y - 26.0), Size::new(10.0, 8.0), rgb(0xfde68a));
    frame.fill_rectangle(Point::new(cx + 26.0, ground_y - 26.0), Size::new(10.0, 8.0), rgb(0xfde68a));
    pixel_oak(frame, w * 0.80, ground_y - 8.0, 1.1, rgb(0x2f6823), rgb(0x4e8e38), rgb(0x5c3a1e));

    // Cobble & meadow ground.
    frame.fill_rectangle(Point::new(0.0, ground_y - 6.0), Size::new(w, h - ground_y + 6.0), rgb(0x5b9a35));
    frame.fill_rectangle(Point::new(0.0, ground_y - 2.0), Size::new(w, 24.0), rgb(0x8f877b));
    frame.fill_rectangle(Point::new(0.0, ground_y - 4.0), Size::new(w, 2.0), rgb(0x4a8229));
    for i in 0..((w / 24.0) as i32) {
        let x = i as f32 * 24.0 + 4.0;
        frame.fill_rectangle(Point::new(x, ground_y + 4.0), Size::new(12.0, 4.0), rgb(0x9e968a));
        frame.fill_rectangle(Point::new(x + 10.0, ground_y + 12.0), Size::new(10.0, 4.0), rgb(0x7c756b));
    }
}

fn backdrop_greenhollow(frame: &mut Frame, w: f32, h: f32, ground_y: f32, t: f32) {
    sky_bands(frame, w, ground_y, &[rgb(0x4992ce), rgb(0x6eb2e5), rgb(0x9bd0f2), rgb(0xc8e7f8)]);
    let drift = (t * 5.0) % (w + 100.0);
    pixel_cloud(frame, (drift + 90.0) % (w + 100.0) - 50.0, 22.0, rgba(0xffffff, 0.78));
    pixel_cloud(frame, (drift * 0.7 + 440.0) % (w + 100.0) - 50.0, 44.0, rgba(0xffffff, 0.62));
    pixel_cloud(frame, (drift * 0.5 + 700.0) % (w + 100.0) - 50.0, 28.0, rgba(0xffffff, 0.68));

    pixel_hills(frame, w, ground_y, Hills { height: 44.0, roll: 14.0, tightness: 0.045, phase: 0.2 }, rgb(0x52923c));
    pixel_hills(frame, w, ground_y, Hills { height: 24.0, roll: 8.0, tightness: 0.07, phase: 2.1 }, rgb(0x3f7b2c));

    // Distant meadow oaks.
    for &(frac, scale) in &[(0.12, 1.0), (0.31, 0.75), (0.72, 0.85), (0.88, 1.1)] {
        pixel_oak(frame, w * frac, ground_y - 8.0, scale, rgb(0x2e6622), rgb(0x51963c), rgb(0x5c3a1e));
    }

    // Lush meadow grass ground with scattered wildflowers.
    frame.fill_rectangle(Point::new(0.0, ground_y - 6.0), Size::new(w, 6.0), rgb(0x4a8229));
    frame.fill_rectangle(Point::new(0.0, ground_y), Size::new(w, h - ground_y), rgb(0x5b9a35));
    frame.fill_rectangle(Point::new(0.0, ground_y + 18.0), Size::new(w, h - ground_y - 18.0), rgb(0x4e882c));
    for i in 0..18 {
        let x = ((i * 53 + 17) as f32) % w;
        let y = ground_y + 6.0 + ((i * 19) % 28) as f32;
        frame.fill_rectangle(Point::new(x, y), Size::new(4.0, 4.0), rgb(0x74b84a));
        if i % 3 == 0 {
            let petal = [rgb(0xf5f5f4), rgb(0xf9a8d4), rgb(0xfacc15)][(i / 3) % 3];
            frame.fill_rectangle(Point::new(x + 8.0, y + 4.0), Size::new(4.0, 4.0), petal);
        }
    }
}

fn backdrop_darkwood(frame: &mut Frame, w: f32, h: f32, ground_y: f32, t: f32) {
    sky_bands(frame, w, ground_y, &[rgb(0x131a29), rgb(0x1b2738), rgb(0x233544), rgb(0x2c4448)]);

    // Pale crescent moon.
    let mx = w * 0.78;
    frame.fill_rectangle(Point::new(mx, 22.0), Size::new(16.0, 16.0), rgb(0xe2e8f0));
    frame.fill_rectangle(Point::new(mx + 6.0, 20.0), Size::new(12.0, 14.0), rgb(0x131a29));

    // Layered pine silhouettes and low twilight mist.
    pixel_hills(frame, w, ground_y, Hills { height: 32.0, roll: 8.0, tightness: 0.06, phase: 0.9 }, rgb(0x1a3420));
    for i in 0..14 {
        let x = (i as f32 + 0.4) * (w / 14.0);
        let scale = 0.85 + ((i * 37) % 5) as f32 * 0.12;
        pixel_pine(frame, x, ground_y - 10.0, scale, rgb(0x142c18), rgb(0x261d14));
    }
    let mist_shift = (t * 6.0).sin() * 14.0;
    frame.fill_rectangle(Point::new(0.0, ground_y - 26.0), Size::new(w, 16.0), rgba(0x88b8a8, 0.10));
    frame.fill_rectangle(Point::new(mist_shift, ground_y - 14.0), Size::new(w, 10.0), rgba(0x88b8a8, 0.14));

    for &(frac, scale) in &[(0.06, 1.3), (0.22, 1.05), (0.78, 1.15), (0.94, 1.35)] {
        pixel_pine(frame, w * frac, ground_y - 4.0, scale, rgb(0x1d3f1d), rgb(0x3a2818));
    }

    // Mossy forest floor.
    frame.fill_rectangle(Point::new(0.0, ground_y - 4.0), Size::new(w, 4.0), rgb(0x224719));
    frame.fill_rectangle(Point::new(0.0, ground_y), Size::new(w, h - ground_y), rgb(0x2f5d22));
    frame.fill_rectangle(Point::new(0.0, ground_y + 20.0), Size::new(w, h - ground_y - 20.0), rgb(0x264d1b));
    for i in 0..16 {
        let x = ((i * 61 + 11) as f32) % w;
        let y = ground_y + 8.0 + ((i * 23) % 26) as f32;
        frame.fill_rectangle(Point::new(x, y), Size::new(8.0, 4.0), rgb(0x3f7330));
        if i % 4 == 0 {
            frame.fill_rectangle(Point::new(x + 12.0, y + 6.0), Size::new(8.0, 4.0), rgb(0x5c4a2a));
        }
    }
}

fn backdrop_sunken_ruins(frame: &mut Frame, w: f32, h: f32, ground_y: f32, _t: f32) {
    sky_bands(frame, w, ground_y, &[rgb(0x3d4854), rgb(0x52606e), rgb(0x6d7b87), rgb(0x88959e)]);
    pixel_hills(frame, w, ground_y, Hills { height: 26.0, roll: 7.0, tightness: 0.05, phase: 1.3 }, rgb(0x5c6361));

    // Ruined stone arches and broken columns in the background.
    let (stone, dark, moss) = (rgb(0x75706b), rgb(0x54504c), rgb(0x5d733c));
    for &(frac, col_h, broken_top) in
        &[(0.10, 74.0, false), (0.24, 62.0, true), (0.52, 46.0, true), (0.76, 78.0, false), (0.90, 56.0, true)]
    {
        let x = w * frac;
        frame.fill_rectangle(Point::new(x, ground_y - col_h), Size::new(20.0, col_h), stone);
        frame.fill_rectangle(Point::new(x + 16.0, ground_y - col_h), Size::new(4.0, col_h), dark);
        frame.fill_rectangle(Point::new(x - 4.0, ground_y - 10.0), Size::new(28.0, 10.0), dark);
        if broken_top {
            frame.fill_rectangle(Point::new(x + 8.0, ground_y - col_h), Size::new(12.0, 8.0), rgb(0x6d7b87));
        } else {
            frame.fill_rectangle(Point::new(x - 4.0, ground_y - col_h), Size::new(28.0, 8.0), rgb(0x8e8880));
        }
        frame.fill_rectangle(Point::new(x + 2.0, ground_y - col_h + 12.0), Size::new(6.0, 10.0), moss);
    }
    // Connecting lintel between left columns.
    frame.fill_rectangle(Point::new(w * 0.10, ground_y - 74.0), Size::new(w * 0.14, 10.0), stone);

    // Flagstone ground with seams, moss, and flooded puddle shimmer.
    frame.fill_rectangle(Point::new(0.0, ground_y - 4.0), Size::new(w, 4.0), rgb(0x6e6a65));
    frame.fill_rectangle(Point::new(0.0, ground_y), Size::new(w, h - ground_y), rgb(0x8a8580));
    frame.fill_rectangle(Point::new(0.0, ground_y + 18.0), Size::new(w, 2.0), rgb(0x6e6a65));
    frame.fill_rectangle(Point::new(0.0, ground_y + 36.0), Size::new(w, 2.0), rgb(0x6e6a65));
    for i in 0..((w / 48.0) as i32) {
        let x = i as f32 * 48.0;
        frame.fill_rectangle(Point::new(x, ground_y), Size::new(2.0, 18.0), rgb(0x6e6a65));
        frame.fill_rectangle(Point::new(x + 24.0, ground_y + 18.0), Size::new(2.0, 18.0), rgb(0x6e6a65));
    }
    // Flooded cistern puddle in the foreground.
    frame.fill_rectangle(Point::new(w * 0.42, ground_y + 22.0), Size::new(88.0, 10.0), rgb(0x2d6cc0));
    frame.fill_rectangle(Point::new(w * 0.44, ground_y + 24.0), Size::new(28.0, 3.0), rgb(0x6ca4e8));
}

/// Burrowdeep's underground Pit: tiered stone seating, cheering crowd silhouettes, red-and-gold
/// banners, flickering wall torches, and a raked sandy fighting ring.
fn backdrop_pit_arena(frame: &mut Frame, w: f32, h: f32, ground_y: f32, t: f32, wave: u32) {
    // Vaulted cavern dome ceiling.
    sky_bands(frame, w, ground_y, &[rgb(0x161113), rgb(0x22191c), rgb(0x2d2124), rgb(0x3a2a2c)]);

    // Stone amphitheater arches in the far background.
    for i in 0..((w / 88.0).ceil() as i32) {
        let ax = i as f32 * 88.0 + 8.0;
        frame.fill_rectangle(Point::new(ax, 12.0), Size::new(56.0, ground_y - 68.0), rgb(0x1b1417));
        frame.fill_rectangle(Point::new(ax - 6.0, 10.0), Size::new(10.0, ground_y - 62.0), rgb(0x4b3f3c));
        frame.fill_rectangle(Point::new(ax + 52.0, 10.0), Size::new(10.0, ground_y - 62.0), rgb(0x4b3f3c));
    }

    // Tiered stone spectator benches with cheering mole/bat/shrew silhouettes.
    let cheer_speed = 5.0 + (wave.min(10) as f32) * 0.6;
    for tier in (0..3).rev() {
        let bench_y = ground_y - 26.0 - tier as f32 * 22.0;
        let stone = [rgb(0x574c47), rgb(0x4a403c), rgb(0x3e3532)][tier];
        let edge = [rgb(0x6e6059), rgb(0x5c504b), rgb(0x4f4440)][tier];
        frame.fill_rectangle(Point::new(0.0, bench_y), Size::new(w, 22.0), stone);
        frame.fill_rectangle(Point::new(0.0, bench_y), Size::new(w, 3.0), edge);

        // Crowd silhouettes bouncing in excitement.
        let spacing = 22.0;
        let count = (w / spacing) as i32;
        for c in 0..count {
            if (c * 7 + tier as i32 * 13) % 5 == 0 {
                continue;
            }
            let cx = c as f32 * spacing + (tier as f32 * 9.0) + 4.0;
            let phase = c as f32 * 1.13 + tier as f32 * 2.1;
            let hop = if (t * cheer_speed + phase).sin() > 0.3 { 3.0 } else { 0.0 };
            let silhouette = [rgb(0x231b1a), rgb(0x2a201f), rgb(0x1f1716)][(c as usize + tier) % 3];
            frame.fill_rectangle(Point::new(cx, bench_y - 12.0 - hop), Size::new(10.0, 12.0), silhouette);
            frame.fill_rectangle(Point::new(cx + 2.0, bench_y - 16.0 - hop), Size::new(6.0, 5.0), silhouette);
            // Tiny ears on spectators.
            frame.fill_rectangle(Point::new(cx + 1.0, bench_y - 18.0 - hop), Size::new(2.0, 2.0), silhouette);
            frame.fill_rectangle(Point::new(cx + 7.0, bench_y - 18.0 - hop), Size::new(2.0, 2.0), silhouette);
        }
    }

    // Hanging crimson-and-gold Pit banners + flickering iron wall torches.
    for &frac in &[0.14, 0.38, 0.62, 0.86] {
        let bx = w * frac;
        // Banner.
        frame.fill_rectangle(Point::new(bx - 12.0, 14.0), Size::new(24.0, 42.0), rgb(0x991b1b));
        frame.fill_rectangle(Point::new(bx - 12.0, 14.0), Size::new(24.0, 4.0), rgb(0xf59e0b));
        frame.fill_rectangle(Point::new(bx - 4.0, 24.0), Size::new(8.0, 16.0), rgb(0xd97706));
        frame.fill_rectangle(Point::new(bx - 12.0, 56.0), Size::new(8.0, 6.0), rgb(0x7f1d1d));
        frame.fill_rectangle(Point::new(bx + 4.0, 56.0), Size::new(8.0, 6.0), rgb(0x7f1d1d));
    }

    for &(i, frac) in &[0.07, 0.28, 0.50, 0.72, 0.93].iter().enumerate().collect::<Vec<_>>() {
        let tx = w * frac;
        let ty = ground_y - 36.0;
        let flicker = (t * 9.5 + i as f32 * 1.9).sin();
        let glow_r = 34.0 + flicker * 4.0;
        frame.fill(&Path::circle(Point::new(tx, ty - 4.0), glow_r), rgba(0xf97316, 0.16 + flicker * 0.03));
        frame.fill(&Path::circle(Point::new(tx, ty - 4.0), glow_r * 0.5), rgba(0xfde047, 0.18));
        // Torch sconce & flame.
        frame.fill_rectangle(Point::new(tx - 2.0, ty), Size::new(4.0, 12.0), rgb(0x44403c));
        frame.fill_rectangle(Point::new(tx - 4.0, ty - 8.0), Size::new(8.0, 8.0), rgb(0xf97316));
        frame.fill_rectangle(Point::new(tx - 2.0, ty - 10.0 - flicker.max(0.0) * 2.0), Size::new(4.0, 8.0), rgb(0xfef08a));
    }

    // Timber pit wall railing along the ring edge.
    frame.fill_rectangle(Point::new(0.0, ground_y - 16.0), Size::new(w, 4.0), rgb(0x78350f));
    frame.fill_rectangle(Point::new(0.0, ground_y - 12.0), Size::new(w, 10.0), rgb(0x57260b));
    for i in 0..((w / 54.0).ceil() as i32) {
        let px = i as f32 * 54.0 + 6.0;
        frame.fill_rectangle(Point::new(px, ground_y - 20.0), Size::new(6.0, 20.0), rgb(0x92400e));
        frame.fill_rectangle(Point::new(px, ground_y - 20.0), Size::new(6.0, 2.0), rgb(0xb45309));
    }

    // Raked sandy Pit floor.
    frame.fill_rectangle(Point::new(0.0, ground_y - 2.0), Size::new(w, 3.0), rgb(0x9a7b4f));
    frame.fill_rectangle(Point::new(0.0, ground_y), Size::new(w, h - ground_y), rgb(0xc9a56b));
    frame.fill_rectangle(Point::new(0.0, ground_y + 20.0), Size::new(w, h - ground_y - 20.0), rgb(0xb59058));
    for i in 0..18 {
        let sx = ((i * 59 + 19) as f32) % w;
        let sy = ground_y + 6.0 + ((i * 13) % 28) as f32;
        frame.fill_rectangle(Point::new(sx, sy), Size::new(14.0, 2.0), rgb(0xd9ba82));
    }
}

fn backdrop_troll_caverns(frame: &mut Frame, w: f32, h: f32, ground_y: f32, t: f32) {
    sky_bands(frame, w, ground_y, &[rgb(0x181310), rgb(0x231c18), rgb(0x2e2520), rgb(0x382d27)]);

    // Background rock ridges and cavern pillars.
    pixel_peaks(frame, w, ground_y, Peaks { base: 26.0, rise: 40.0, spacing: 26.0, phase: 4.0 }, rgb(0x2a231f), None);
    for &(frac, pw) in &[(0.14, 28.0), (0.58, 22.0), (0.86, 32.0)] {
        let x = w * frac;
        frame.fill_rectangle(Point::new(x, 0.0), Size::new(pw, ground_y), rgb(0x332b26));
        frame.fill_rectangle(Point::new(x + pw - 6.0, 0.0), Size::new(6.0, ground_y), rgb(0x221c18));
    }

    // Hanging stalactites along the ceiling.
    for i in 0..((w / 32.0) as i32) {
        let x = i as f32 * 32.0 + 4.0;
        let len = 18.0 + ((i * 29) % 34) as f32;
        frame.fill_rectangle(Point::new(x, 0.0), Size::new(14.0, len * 0.5), rgb(0x463d37));
        frame.fill_rectangle(Point::new(x + 3.0, len * 0.5), Size::new(8.0, len * 0.35), rgb(0x3a322d));
        frame.fill_rectangle(Point::new(x + 5.0, len * 0.85), Size::new(4.0, len * 0.2), rgb(0x2b2521));
    }

    // Glowing cyan cave crystal clusters.
    let pulse = 0.14 + (t * 2.4).sin() * 0.05;
    for &(frac, cy) in &[(0.16, ground_y - 26.0), (0.44, ground_y - 18.0), (0.84, ground_y - 32.0)] {
        let x = w * frac;
        frame.fill(&Path::circle(Point::new(x + 6.0, cy + 6.0), 22.0), rgba(0x67e8f9, pulse));
        frame.fill_rectangle(Point::new(x, cy + 4.0), Size::new(4.0, 10.0), rgb(0x22d3ee));
        frame.fill_rectangle(Point::new(x + 5.0, cy), Size::new(4.0, 14.0), rgb(0x67e8f9));
        frame.fill_rectangle(Point::new(x + 6.0, cy), Size::new(2.0, 6.0), rgb(0xcffafe));
        frame.fill_rectangle(Point::new(x + 10.0, cy + 6.0), Size::new(4.0, 8.0), rgb(0x22d3ee));
    }

    // Cavern earth floor.
    frame.fill_rectangle(Point::new(0.0, ground_y - 4.0), Size::new(w, 4.0), rgb(0x2b211c));
    frame.fill_rectangle(Point::new(0.0, ground_y), Size::new(w, h - ground_y), rgb(0x3a2e28));
    frame.fill_rectangle(Point::new(0.0, ground_y + 22.0), Size::new(w, h - ground_y - 22.0), rgb(0x2d231e));
    for i in 0..14 {
        let x = ((i * 67 + 23) as f32) % w;
        let y = ground_y + 8.0 + ((i * 17) % 26) as f32;
        frame.fill_rectangle(Point::new(x, y), Size::new(8.0, 4.0), rgb(0x4d3e35));
    }
}

fn backdrop_fenmire_marsh(frame: &mut Frame, w: f32, h: f32, ground_y: f32, t: f32) {
    sky_bands(frame, w, ground_y, &[rgb(0x273832), rgb(0x384f43), rgb(0x4c6654), rgb(0x627c66)]);
    pixel_hills(frame, w, ground_y, Hills { height: 24.0, roll: 6.0, tightness: 0.05, phase: 0.7 }, rgb(0x344a2e));

    // Gnarled dead marsh trees.
    for &(frac, tree_h) in &[(0.11, 68.0), (0.33, 52.0), (0.71, 58.0), (0.89, 72.0)] {
        let x = w * frac;
        let bark = rgb(0x3a3228);
        frame.fill_rectangle(Point::new(x, ground_y - tree_h), Size::new(8.0, tree_h), bark);
        frame.fill_rectangle(Point::new(x - 14.0, ground_y - tree_h + 12.0), Size::new(16.0, 4.0), bark);
        frame.fill_rectangle(Point::new(x + 6.0, ground_y - tree_h + 22.0), Size::new(18.0, 4.0), bark);
        frame.fill_rectangle(Point::new(x - 10.0, ground_y - tree_h + 16.0), Size::new(4.0, 14.0), rgb(0x4f6b3a));
        frame.fill_rectangle(Point::new(x + 18.0, ground_y - tree_h + 26.0), Size::new(4.0, 12.0), rgb(0x4f6b3a));
    }

    // Drifting low marsh mist & fireflies.
    let drift = (t * 10.0).sin() * 20.0;
    frame.fill_rectangle(Point::new(drift - 20.0, ground_y - 24.0), Size::new(w + 40.0, 14.0), rgba(0xc2dbc0, 0.14));
    for i in 0..7 {
        let fx = ((i * 119 + 40) as f32 + (t * (8.0 + i as f32)).sin() * 16.0) % w;
        let fy = ground_y - 18.0 - ((i * 29) % 44) as f32 + (t * 2.5 + i as f32).cos() * 4.0;
        let glow = 0.45 + 0.45 * (t * 3.5 + i as f32 * 1.7).sin();
        frame.fill_rectangle(Point::new(fx, fy), Size::new(4.0, 4.0), rgba(0xd9f99d, glow));
    }

    // Soggy marsh ground + bog pools + reed tufts.
    frame.fill_rectangle(Point::new(0.0, ground_y - 4.0), Size::new(w, 4.0), rgb(0x3b522c));
    frame.fill_rectangle(Point::new(0.0, ground_y), Size::new(w, h - ground_y), rgb(0x4f6b3a));
    frame.fill_rectangle(Point::new(w * 0.16, ground_y + 18.0), Size::new(110.0, 14.0), rgb(0x4a3f2a));
    frame.fill_rectangle(Point::new(w * 0.64, ground_y + 14.0), Size::new(120.0, 16.0), rgb(0x4a3f2a));
    frame.fill_rectangle(Point::new(w * 0.19, ground_y + 22.0), Size::new(28.0, 3.0), rgb(0x6d6144));
    frame.fill_rectangle(Point::new(w * 0.68, ground_y + 20.0), Size::new(36.0, 3.0), rgb(0x6d6144));
    for &(frac, rh) in &[(0.05, 18.0), (0.07, 14.0), (0.92, 16.0), (0.94, 20.0)] {
        frame.fill_rectangle(Point::new(w * frac, ground_y - rh), Size::new(4.0, rh), rgb(0x2f4722));
    }
}

fn backdrop_saltglass_coast(frame: &mut Frame, w: f32, h: f32, ground_y: f32, t: f32) {
    sky_bands(frame, w, ground_y, &[rgb(0x4f9bd9), rgb(0x76b4e3), rgb(0xa2cdeb), rgb(0xcfe6f3)]);
    pixel_cloud(frame, w * 0.18 + (t * 4.0) % 40.0, ground_y * 0.22, rgb(0xf8fafc));
    pixel_cloud(frame, w * 0.66 + (t * 3.0) % 40.0, ground_y * 0.12, rgb(0xf1f5f9));

    // The open sea along the horizon, with a few glints and a slow swell.
    let sea_top = ground_y - 40.0;
    frame.fill_rectangle(Point::new(0.0, sea_top), Size::new(w, 40.0), rgb(0x2a66b8));
    frame.fill_rectangle(Point::new(0.0, sea_top), Size::new(w, 4.0), rgb(0x1f4f91));
    for i in 0..9 {
        let gx = ((i * 137 + 30) as f32 + (t * 6.0 + i as f32).sin() * 10.0) % w;
        let gy = sea_top + 8.0 + ((i * 11) % 24) as f32;
        frame.fill_rectangle(Point::new(gx, gy), Size::new(10.0, 2.0), rgb(0x9cc3f0));
    }
    // Surf breaking on the beach.
    let surf = (t * 1.6).sin() * 6.0;
    frame.fill_rectangle(Point::new(0.0, ground_y - 8.0 + surf * 0.3), Size::new(w, 6.0), rgb(0x6fa8dc));
    frame.fill_rectangle(Point::new(0.0, ground_y - 4.0 + surf * 0.3), Size::new(w, 4.0), rgb(0xf1f5f9));

    // Leaning palms at the edges.
    for &(frac, lean) in &[(0.07, 1.0), (0.93, -1.0)] {
        let x = w * frac;
        let trunk = rgb(0x9a6b3c);
        for i in 0..8 {
            let fi = i as f32;
            frame.fill_rectangle(Point::new(x + lean * fi * 2.0, ground_y + 6.0 - fi * 10.0), Size::new(8.0, 10.0), trunk);
        }
        let top = Point::new(x + lean * 16.0, ground_y - 76.0);
        for &(dx, dy, fw) in &[(-30.0, 4.0, 28.0), (4.0, 4.0, 28.0), (-22.0, -6.0, 20.0), (6.0, -6.0, 20.0), (-6.0, -10.0, 16.0)] {
            frame.fill_rectangle(Point::new(top.x + dx, top.y + dy), Size::new(fw, 6.0), rgb(0x3f9a3a));
        }
        frame.fill_rectangle(Point::new(top.x - 2.0, top.y + 6.0), Size::new(6.0, 6.0), rgb(0x6b4423));
    }

    // The beach, with damp sand near the water, pebbles and shells.
    frame.fill_rectangle(Point::new(0.0, ground_y), Size::new(w, h - ground_y), rgb(0xe6d3a3));
    frame.fill_rectangle(Point::new(0.0, ground_y), Size::new(w, 8.0), rgb(0xb9a47a));
    for &(frac, dy, color) in &[(0.22, 18.0, 0xa8916a), (0.41, 30.0, 0xf9d5c9), (0.58, 14.0, 0xa8916a), (0.77, 26.0, 0xf4e7c3)] {
        frame.fill_rectangle(Point::new(w * frac, ground_y + dy), Size::new(6.0, 4.0), rgb(color));
    }
}

fn backdrop_sunscorch_dunes(frame: &mut Frame, w: f32, h: f32, ground_y: f32, t: f32) {
    sky_bands(frame, w, ground_y, &[rgb(0xf3b562), rgb(0xf6c77d), rgb(0xf8d99a), rgb(0xfbe9bd)]);
    // A blazing sun.
    let sun = Point::new(w * 0.78, ground_y * 0.28);
    frame.fill_rectangle(Point::new(sun.x - 22.0, sun.y - 22.0), Size::new(44.0, 44.0), rgba(0xfff3c4, 0.5));
    frame.fill_rectangle(Point::new(sun.x - 14.0, sun.y - 14.0), Size::new(28.0, 28.0), rgb(0xfffbeb));

    // Rolling dunes, far and near.
    pixel_hills(frame, w, ground_y, Hills { height: 30.0, roll: 14.0, tightness: 0.018, phase: 0.4 }, rgb(0xd9a55c));
    pixel_hills(frame, w, ground_y, Hills { height: 16.0, roll: 10.0, tightness: 0.03, phase: 2.1 }, rgb(0xe3b46a));

    // A distant mirage waystone, wavering in the haze.
    let haze = (t * 2.0).sin() * 2.0;
    let mx = w * 0.32 + haze;
    frame.fill_rectangle(Point::new(mx, ground_y - 46.0), Size::new(10.0, 22.0), rgba(0x9ca3af, 0.45));
    frame.fill_rectangle(Point::new(mx + 3.0, ground_y - 42.0), Size::new(4.0, 4.0), rgba(0x67e8f9, 0.55));

    // A tall cactus at each side.
    for &(frac, scale) in &[(0.08, 1.2), (0.9, 1.0)] {
        let x = w * frac;
        let green = rgb(0x4d8b3a);
        frame.fill_rectangle(Point::new(x, ground_y - 64.0 * scale), Size::new(12.0, 64.0 * scale), green);
        frame.fill_rectangle(Point::new(x - 12.0, ground_y - 40.0 * scale), Size::new(12.0, 6.0), green);
        frame.fill_rectangle(Point::new(x - 12.0, ground_y - 56.0 * scale), Size::new(6.0, 16.0 * scale), green);
        frame.fill_rectangle(Point::new(x + 12.0, ground_y - 32.0 * scale), Size::new(10.0, 6.0), green);
        frame.fill_rectangle(Point::new(x + 16.0, ground_y - 46.0 * scale), Size::new(6.0, 14.0 * scale), green);
        frame.fill_rectangle(Point::new(x + 2.0, ground_y - 64.0 * scale), Size::new(4.0, 64.0 * scale), rgb(0x76b852));
    }

    // Hot sand, with heat shimmer rising off it.
    frame.fill_rectangle(Point::new(0.0, ground_y), Size::new(w, h - ground_y), rgb(0xe0b872));
    for i in 0..6 {
        let y = ground_y + 8.0 + i as f32 * 9.0;
        let x = ((i * 97) as f32 + t * 12.0) % w;
        frame.fill_rectangle(Point::new(x, y), Size::new(60.0, 2.0), rgb(0xc99d58));
    }
    for i in 0..5 {
        let x = w * (0.15 + 0.17 * i as f32) + (t * 3.0 + i as f32).sin() * 6.0;
        frame.fill_rectangle(Point::new(x, ground_y - 14.0), Size::new(30.0, 2.0), rgba(0xfff7e0, 0.3));
    }
}

fn backdrop_starfall_crater(frame: &mut Frame, w: f32, h: f32, ground_y: f32, t: f32) {
    sky_bands(frame, w, ground_y, &[rgb(0x0b0614), rgb(0x150c26), rgb(0x22143a), rgb(0x2e1a4d)]);
    // A sky crowded with stars, twinkling.
    for i in 0..40 {
        let x = ((i * 157 + 23) % 997) as f32 / 997.0 * w;
        let y = ((i * 89 + 11) % 467) as f32 / 467.0 * (ground_y - 50.0);
        let glow = 0.4 + 0.5 * (t * 2.0 + i as f32 * 0.9).sin().abs();
        let size = if i % 7 == 0 { 3.0 } else { 2.0 };
        frame.fill_rectangle(Point::new(x, y), Size::new(size, size), rgba(0xf5f3ff, glow));
    }
    // A falling star streaking across now and then.
    let streak = (t * 0.25).fract();
    if streak < 0.3 {
        let p = streak / 0.3;
        let (sx, sy) = (w * (0.9 - 0.6 * p), ground_y * (0.1 + 0.3 * p));
        for i in 0..6 {
            let fi = i as f32;
            frame.fill_rectangle(Point::new(sx + fi * 6.0, sy - fi * 3.0), Size::new(4.0, 2.0), rgba(0xfde047, 1.0 - fi / 6.0));
        }
    }
    // The crater's rim, and crystal spires along it.
    pixel_hills(frame, w, ground_y, Hills { height: 34.0, roll: 12.0, tightness: 0.025, phase: 1.3 }, rgb(0x1f1a2b));
    for &(frac, tall) in &[(0.1, 60.0), (0.16, 36.0), (0.84, 48.0), (0.9, 70.0)] {
        let x = w * frac;
        frame.fill_rectangle(Point::new(x, ground_y - tall), Size::new(10.0, tall), rgb(0x8b5cf6));
        frame.fill_rectangle(Point::new(x + 2.0, ground_y - tall), Size::new(3.0, tall), rgb(0xc4b5fd));
        frame.fill_rectangle(Point::new(x - 4.0, ground_y - tall - 6.0), Size::new(18.0, tall + 6.0), rgba(0xa78bfa, 0.12));
    }
    // Dark starstone underfoot, flecked with light.
    frame.fill_rectangle(Point::new(0.0, ground_y), Size::new(w, h - ground_y), rgb(0x2e2440));
    for i in 0..14 {
        let x = ((i * 211 + 40) % 991) as f32 / 991.0 * w;
        let y = ground_y + 6.0 + ((i * 37) % 40) as f32;
        frame.fill_rectangle(Point::new(x, y), Size::new(2.0, 2.0), rgb(0xc4b5fd));
    }
}

fn backdrop_rustworks(frame: &mut Frame, w: f32, h: f32, ground_y: f32, t: f32) {
    // A dim iron hall, lit red-orange from somewhere deep in the works.
    sky_bands(frame, w, ground_y, &[rgb(0x120c08), rgb(0x1f1510), rgb(0x2e1e14), rgb(0x3d2817)]);
    // Great gears turning slowly in the gloom.
    for &(frac, height, size, speed) in &[(0.16, 0.42, 34.0, 0.4), (0.5, 0.25, 52.0, -0.25), (0.82, 0.48, 40.0, 0.35)] {
        let center = Point::new(w * frac, ground_y * height);
        frame.fill(&Path::circle(center, size), rgb(0x4a3a2e));
        frame.fill(&Path::circle(center, size * 0.45), rgb(0x2e2420));
        for k in 0..8 {
            let angle = t * speed + k as f32 * std::f32::consts::TAU / 8.0;
            let tooth = Point::new(center.x + angle.cos() * size, center.y + angle.sin() * size);
            frame.fill_rectangle(Point::new(tooth.x - 6.0, tooth.y - 6.0), Size::new(12.0, 12.0), rgb(0x4a3a2e));
        }
    }
    // Pipes along the wall, one leaking steam.
    frame.fill_rectangle(Point::new(0.0, ground_y - 40.0), Size::new(w, 8.0), rgb(0x5e4a3c));
    frame.fill_rectangle(Point::new(0.0, ground_y - 24.0), Size::new(w, 6.0), rgb(0x4a3a2e));
    let puff = (t * 0.8).fract();
    frame.fill_rectangle(
        Point::new(w * 0.64, ground_y - 48.0 - puff * 30.0),
        Size::new(14.0 + puff * 20.0, 8.0),
        rgba(0xe7e5e4, 0.25 * (1.0 - puff)),
    );
    // Riveted iron floor.
    frame.fill_rectangle(Point::new(0.0, ground_y), Size::new(w, h - ground_y), rgb(0x5b5049));
    for i in 0..10 {
        let x = w * i as f32 / 10.0;
        frame.fill_rectangle(Point::new(x, ground_y), Size::new(2.0, h - ground_y), rgb(0x463d37));
        frame.fill_rectangle(Point::new(x + 6.0, ground_y + 6.0), Size::new(3.0, 3.0), rgb(0x8a8079));
    }
}

fn backdrop_mirrormere(frame: &mut Frame, w: f32, h: f32, ground_y: f32, t: f32) {
    // A deep night sky full of stars, and a great pale moon.
    sky_bands(frame, w, ground_y, &[rgb(0x0b0b24), rgb(0x141638), rgb(0x1e2350), rgb(0x2a3266)]);
    for i in 0..30 {
        let x = ((i * 173 + 41) % 991) as f32 / 991.0 * w;
        let y = ((i * 97 + 13) % 433) as f32 / 433.0 * (ground_y - 60.0);
        let glow = 0.35 + 0.55 * (t * 1.7 + i as f32 * 1.1).sin().abs();
        frame.fill_rectangle(Point::new(x, y), Size::new(2.0, 2.0), rgba(0xe0e7ff, glow));
    }
    let moon = Point::new(w * 0.7, ground_y * 0.3);
    frame.fill_rectangle(Point::new(moon.x - 26.0, moon.y - 26.0), Size::new(52.0, 52.0), rgba(0xe0e7ff, 0.18));
    frame.fill_rectangle(Point::new(moon.x - 16.0, moon.y - 16.0), Size::new(32.0, 32.0), rgb(0xf1f5f9));
    // Silver birches at either side.
    for &(frac, tall) in &[(0.06, 90.0), (0.14, 64.0), (0.86, 70.0), (0.94, 96.0)] {
        let x = w * frac;
        frame.fill_rectangle(Point::new(x, ground_y - tall), Size::new(7.0, tall), rgb(0xf1f5f9));
        for k in 0..4 {
            frame.fill_rectangle(Point::new(x, ground_y - tall + 12.0 + k as f32 * 16.0), Size::new(7.0, 2.0), rgb(0x64748b));
        }
        frame.fill_rectangle(Point::new(x - 18.0, ground_y - tall - 16.0), Size::new(44.0, 26.0), rgb(0x8fbfab));
    }
    // The lake, mirroring the moon.
    frame.fill_rectangle(Point::new(0.0, ground_y), Size::new(w, h - ground_y), rgb(0x1e2a5a));
    let ripple = (t * 1.5).sin() * 3.0;
    frame.fill_rectangle(Point::new(moon.x - 14.0 + ripple, ground_y + 10.0), Size::new(28.0, 4.0), rgba(0xf1f5f9, 0.7));
    frame.fill_rectangle(Point::new(moon.x - 10.0 - ripple, ground_y + 20.0), Size::new(20.0, 3.0), rgba(0xf1f5f9, 0.45));
    frame.fill_rectangle(Point::new(moon.x - 6.0 + ripple, ground_y + 28.0), Size::new(12.0, 2.0), rgba(0xf1f5f9, 0.3));
}

fn backdrop_windscour_mesa(frame: &mut Frame, w: f32, h: f32, ground_y: f32, t: f32) {
    // A wide, wind-scoured sky, and clouds racing past.
    sky_bands(frame, w, ground_y, &[rgb(0x3b82c4), rgb(0x6aa6d8), rgb(0xa6c9e6), rgb(0xf2d6b0)]);
    for i in 0..3 {
        let x = ((t * (28.0 + i as f32 * 9.0) + i as f32 * 260.0) % (w + 200.0)) - 100.0;
        pixel_cloud(frame, x, ground_y * (0.12 + 0.12 * i as f32), rgb(0xf8fafc));
    }
    // Flat-topped red buttes on the horizon.
    for &(frac, width, tall) in &[(0.05, 120.0, 70.0), (0.3, 80.0, 46.0), (0.62, 150.0, 84.0), (0.88, 90.0, 52.0)] {
        let x = w * frac;
        frame.fill_rectangle(Point::new(x, ground_y - tall), Size::new(width, tall), rgb(0xa8492a));
        frame.fill_rectangle(Point::new(x, ground_y - tall), Size::new(width, 6.0), rgb(0xe8c9a0));
        frame.fill_rectangle(Point::new(x, ground_y - tall * 0.55), Size::new(width, 4.0), rgb(0x8a3a1f));
    }
    // Red rock underfoot.
    frame.fill_rectangle(Point::new(0.0, ground_y), Size::new(w, h - ground_y), rgb(0xb4532a));
    frame.fill_rectangle(Point::new(0.0, ground_y), Size::new(w, 4.0), rgb(0x8f3f1f));
    // Wind streaks and dust tearing across the scene.
    for i in 0..10 {
        let x = ((t * (220.0 + (i % 3) as f32 * 60.0) + i as f32 * 137.0) % (w + 160.0)) - 80.0;
        let y = 20.0 + ((i * 53) % ((h - 30.0).max(1.0) as usize)) as f32;
        frame.fill_rectangle(Point::new(x, y), Size::new(40.0 + (i % 4) as f32 * 14.0, 2.0), rgba(0xfef3c7, 0.22));
    }
}

fn backdrop_glowcap_hollow(frame: &mut Frame, w: f32, h: f32, ground_y: f32, t: f32) {
    // Near-black cave air, with a ceiling of rock hanging low overhead.
    sky_bands(frame, w, ground_y, &[rgb(0x05040a), rgb(0x0a0814), rgb(0x110d1e), rgb(0x18132a)]);
    for i in 0..9 {
        let x = w * (i as f32 + 0.3) / 9.0;
        let drop = 14.0 + ((i * 37) % 30) as f32;
        frame.fill_rectangle(Point::new(x, 0.0), Size::new(14.0, drop), rgb(0x1f1a2b));
        frame.fill_rectangle(Point::new(x + 4.0, drop), Size::new(6.0, 8.0), rgb(0x1f1a2b));
    }
    // Giant mushrooms at the edges, their caps glowing softly.
    for &(frac, tall, cap) in &[(0.08, 80.0, 0x7c3aed), (0.2, 46.0, 0x2dd4bf), (0.82, 58.0, 0x2dd4bf), (0.93, 84.0, 0x7c3aed)] {
        let x = w * frac;
        let pulse = 0.18 + 0.08 * (t * 1.7 + frac * 9.0).sin();
        frame.fill_rectangle(Point::new(x - 30.0, ground_y - tall - 26.0), Size::new(70.0, 40.0), rgba(cap, pulse));
        frame.fill_rectangle(Point::new(x, ground_y - tall), Size::new(10.0, tall), rgb(0xd6d3d1));
        frame.fill_rectangle(Point::new(x - 18.0, ground_y - tall - 12.0), Size::new(46.0, 14.0), rgb(cap));
        frame.fill_rectangle(Point::new(x - 12.0, ground_y - tall - 18.0), Size::new(34.0, 8.0), rgb(cap));
    }
    // Glowing spores drifting upward.
    for i in 0..18 {
        let x = ((i * 113 + 30) as f32 + (t * 0.9 + i as f32).sin() * 12.0) % w;
        let y = ground_y - ((t * (8.0 + (i % 4) as f32 * 3.0) + i as f32 * 23.0) % ground_y);
        let glow = 0.3 + 0.5 * (t * 2.0 + i as f32).sin().abs();
        frame.fill_rectangle(Point::new(x, y), Size::new(3.0, 3.0), rgba(0x99f6e4, glow));
    }
    // The mycelium floor, threaded with pale fungus.
    frame.fill_rectangle(Point::new(0.0, ground_y), Size::new(w, h - ground_y), rgb(0x3a3448));
    for i in 0..12 {
        let x = ((i * 191 + 17) % 977) as f32 / 977.0 * w;
        let y = ground_y + 6.0 + ((i * 41) % 40) as f32;
        frame.fill_rectangle(Point::new(x, y), Size::new(18.0, 2.0), rgb(0x6b6480));
    }
}

fn backdrop_frostspine_peaks(frame: &mut Frame, w: f32, h: f32, ground_y: f32, t: f32) {
    sky_bands(frame, w, ground_y, &[rgb(0x5288ba), rgb(0x78aad4), rgb(0xa3cbe8), rgb(0xd0e7f7)]);

    // Towering snow-capped peaks.
    pixel_peaks(frame, w, ground_y, Peaks { base: 28.0, rise: 92.0, spacing: 36.0, phase: 6.0 }, rgb(0x6b7c8f), Some(rgb(0xf1f5f9)));
    pixel_peaks(frame, w, ground_y, Peaks { base: 18.0, rise: 56.0, spacing: 26.0, phase: 19.0 }, rgb(0x536373), Some(rgb(0xe2e8f0)));

    // Snow-laden alpine pines.
    for &(frac, scale) in &[(0.09, 1.15), (0.24, 0.85), (0.76, 0.9), (0.91, 1.2)] {
        let cx = w * frac;
        pixel_pine(frame, cx, ground_y - 4.0, scale, rgb(0x2c4f44), rgb(0x4a3423));
        // Snow dusting on pine top.
        frame.fill_rectangle(Point::new(cx - 6.0 * scale, ground_y - 26.0 * scale), Size::new(12.0 * scale, 4.0), rgb(0xf1f5f9));
    }

    // Snowfield & icy patches.
    frame.fill_rectangle(Point::new(0.0, ground_y - 4.0), Size::new(w, 4.0), rgb(0xc9d6e4));
    frame.fill_rectangle(Point::new(0.0, ground_y), Size::new(w, h - ground_y), rgb(0xe8eef5));
    frame.fill_rectangle(Point::new(0.0, ground_y + 22.0), Size::new(w, h - ground_y - 22.0), rgb(0xd4e0ec));
    frame.fill_rectangle(Point::new(w * 0.36, ground_y + 10.0), Size::new(140.0, 12.0), rgb(0x93c5e8));
    frame.fill_rectangle(Point::new(w * 0.40, ground_y + 12.0), Size::new(42.0, 3.0), rgb(0xdbeafe));

    // Gently falling pixel snowflakes.
    for i in 0..22 {
        let sx = ((i * 83) as f32 + t * (14.0 + (i % 4) as f32 * 4.0)) % w;
        let sy = ((i * 47) as f32 + t * (26.0 + (i % 3) as f32 * 8.0)) % h;
        frame.fill_rectangle(Point::new(sx, sy), Size::new(3.0, 3.0), rgba(0xffffff, 0.78));
    }
}

fn backdrop_ashen_wastes(frame: &mut Frame, w: f32, h: f32, ground_y: f32, t: f32) {
    sky_bands(frame, w, ground_y, &[rgb(0x1f0f10), rgb(0x3b1815), rgb(0x612418), rgb(0x8c3416)]);

    // Distant jagged basalt crags & horizon lava glow.
    pixel_peaks(frame, w, ground_y, Peaks { base: 26.0, rise: 74.0, spacing: 30.0, phase: 3.0 }, rgb(0x2c2726), None);
    pixel_peaks(frame, w, ground_y, Peaks { base: 16.0, rise: 42.0, spacing: 22.0, phase: 14.0 }, rgb(0x1f1c1b), None);

    let lava_pulse = 0.22 + (t * 3.0).sin() * 0.06;
    frame.fill_rectangle(Point::new(0.0, ground_y - 16.0), Size::new(w, 16.0), rgba(0xf97316, lava_pulse));

    // Scorched ash ground with glowing molten lava fissures.
    frame.fill_rectangle(Point::new(0.0, ground_y - 4.0), Size::new(w, 4.0), rgb(0x423d3a));
    frame.fill_rectangle(Point::new(0.0, ground_y), Size::new(w, h - ground_y), rgb(0x5f5955));
    frame.fill_rectangle(Point::new(0.0, ground_y + 20.0), Size::new(w, h - ground_y - 20.0), rgb(0x4c4744));

    // Glowing lava pool & cracks.
    frame.fill_rectangle(Point::new(w * 0.14, ground_y + 22.0), Size::new(96.0, 10.0), rgb(0xea580c));
    frame.fill_rectangle(Point::new(w * 0.18, ground_y + 25.0), Size::new(42.0, 4.0), rgb(0xfacc15));
    frame.fill_rectangle(Point::new(w * 0.68, ground_y + 18.0), Size::new(112.0, 12.0), rgb(0xea580c));
    frame.fill_rectangle(Point::new(w * 0.72, ground_y + 22.0), Size::new(50.0, 4.0), rgb(0xfacc15));

    // Rising glowing embers.
    for i in 0..18 {
        let ex = ((i * 97 + 19) as f32 + (t * 2.2 + i as f32).sin() * 12.0).rem_euclid(w);
        let ey = (ground_y - ((i * 41) as f32 + t * (28.0 + (i % 4) as f32 * 9.0)).rem_euclid(ground_y + 10.0)).max(0.0);
        let ember = if i % 3 == 0 { rgb(0xfef08a) } else { rgb(0xf97316) };
        frame.fill_rectangle(Point::new(ex, ey), Size::new(3.0, 3.0), Color { a: 0.85, ..ember });
    }
}

// ============================================================================
// Distance track, shadows, status cues, VFX, damage numbers & stage HUD
// ============================================================================

fn draw_ground_shadow(frame: &mut Frame, cx: f32, ground_y: f32, width: f32, alpha: f32) {
    let a = alpha.clamp(0.0, 1.0);
    frame.fill_rectangle(Point::new(cx - width * 0.42, ground_y - 3.0), Size::new(width * 0.84, 5.0), rgba(0x0a0810, 0.24 * a));
    frame.fill_rectangle(Point::new(cx - width * 0.50, ground_y - 1.0), Size::new(width, 6.0), rgba(0x0a0810, 0.34 * a));
    frame.fill_rectangle(Point::new(cx - width * 0.36, ground_y + 4.0), Size::new(width * 0.72, 3.0), rgba(0x0a0810, 0.20 * a));
}

#[allow(clippy::too_many_arguments)]
fn draw_distance_markers(
    frame: &mut Frame,
    cx: f32,
    ground_y: f32,
    min_half_gap: f32,
    step_gap: f32,
    hero_cx: f32,
    monster_cx: f32,
    distance: u32,
    in_reach: bool,
    ranged_weapon: bool,
) {
    let track_y = ground_y + 12.0;
    // Step notches along the battlefield floor.
    for step in 0..=MAX_DISTANCE {
        let dx = min_half_gap + step as f32 * step_gap;
        for x in [cx - dx, cx + dx] {
            frame.fill_rectangle(Point::new(x - 1.5, track_y - 2.0), Size::new(3.0, 6.0), rgba(0xffffff, 0.22));
        }
    }
    // Range connector bar between hero and monster.
    let left = (hero_cx + 34.0).min(cx);
    let right = (monster_cx - 34.0).max(cx);
    if right > left + 6.0 {
        let color = if in_reach && ranged_weapon {
            rgba(0xfacc15, 0.55)
        } else if in_reach {
            rgba(0x4ade80, 0.55)
        } else {
            rgba(0xffffff, 0.22)
        };
        let mut x = left;
        while x < right {
            let seg = (right - x).min(10.0);
            frame.fill_rectangle(Point::new(x, track_y), Size::new(seg, 2.0), color);
            x += 16.0;
        }
    } else if distance == 0 {
        // Melee clash pip right between them.
        frame.fill_rectangle(Point::new(cx - 4.0, track_y - 2.0), Size::new(8.0, 6.0), rgba(0xf97316, 0.65));
    }
}

fn draw_braced_aura(frame: &mut Frame, cx: f32, cy: f32, t: f32) {
    let pulse = 0.20 + (t * 4.5).sin() * 0.08;
    frame.fill(&Path::circle(Point::new(cx, cy), 44.0), rgba(0xfacc15, pulse));
    for i in 0..4 {
        let rise = ((t * 1.6 + i as f32 * 0.25) % 1.0) * 56.0;
        let sx = cx + [-24.0, -8.0, 12.0, 26.0][i];
        let sy = cy + 28.0 - rise;
        frame.fill_rectangle(Point::new(sx, sy), Size::new(4.0, 4.0), rgba(0xfef08a, 1.0 - rise / 56.0));
    }
}

fn draw_sharpened_glint(frame: &mut Frame, origin: Point, span: f32, t: f32) {
    let pulse = (t * 5.0).sin();
    if pulse > 0.1 {
        let gx = origin.x + span * 0.78;
        let gy = origin.y + span * 0.34;
        let a = pulse * 0.9;
        frame.fill_rectangle(Point::new(gx - 6.0, gy - 1.5), Size::new(12.0, 3.0), rgba(0xfef9c3, a));
        frame.fill_rectangle(Point::new(gx - 1.5, gy - 6.0), Size::new(3.0, 12.0), rgba(0xfef9c3, a));
    }
}

fn draw_fortified_shield(frame: &mut Frame, x: f32, cy: f32, t: f32) {
    let pulse = 0.45 + (t * 3.2).sin() * 0.15;
    let arc = Path::new(|b| {
        b.move_to(Point::new(x - 6.0, cy - 28.0));
        b.quadratic_curve_to(Point::new(x + 12.0, cy), Point::new(x - 6.0, cy + 28.0));
    });
    frame.stroke(&arc, Stroke::default().with_color(rgba(0x38bdf8, pulse)).with_width(4.0));
    frame.stroke(&arc, Stroke::default().with_color(rgba(0xbae6fd, pulse * 0.8)).with_width(1.5));
}

fn draw_enraged_aura(frame: &mut Frame, cx: f32, cy: f32, t: f32) {
    let pulse = 0.22 + (t * 6.0).sin() * 0.10;
    frame.fill(&Path::circle(Point::new(cx, cy), 46.0), rgba(0xdc2626, pulse));
    for i in 0..4 {
        let rise = ((t * 2.2 + i as f32 * 0.25) % 1.0) * 58.0;
        let sx = cx + [-28.0, -10.0, 10.0, 28.0][i];
        let sy = cy + 26.0 - rise;
        frame.fill_rectangle(Point::new(sx, sy), Size::new(4.0, 5.0), rgba(0xf97316, (1.0 - rise / 58.0) * 0.85));
    }
}

fn draw_stun_stars(frame: &mut Frame, cx: f32, y: f32, t: f32) {
    for i in 0..3 {
        let angle = t * 4.2 + i as f32 * (TAU / 3.0);
        let sx = cx + angle.cos() * 22.0;
        let sy = y + angle.sin() * 6.0;
        frame.fill_rectangle(Point::new(sx - 3.0, sy - 3.0), Size::new(6.0, 6.0), rgb(0xfacc15));
        frame.fill_rectangle(Point::new(sx - 1.5, sy - 1.5), Size::new(3.0, 3.0), Color::WHITE);
    }
}

fn draw_bleed_drops(frame: &mut Frame, cx: f32, top_y: f32, t: f32) {
    for i in 0..3 {
        let fall = ((t * 1.8 + i as f32 * 0.33) % 1.0) * 38.0;
        let dx = [-18.0, 4.0, 20.0][i];
        frame.fill_rectangle(Point::new(cx + dx, top_y + fall), Size::new(4.0, 6.0), rgba(0xdc2626, 1.0 - fall / 42.0));
    }
}

fn draw_pinned_arrow(frame: &mut Frame, x: f32, ground_y: f32) {
    let shaft = Path::line(Point::new(x - 16.0, ground_y - 16.0), Point::new(x + 2.0, ground_y + 2.0));
    frame.stroke(&shaft, Stroke::default().with_color(rgb(0x8b5a2b)).with_width(3.0));
    frame.fill_rectangle(Point::new(x - 19.0, ground_y - 19.0), Size::new(5.0, 5.0), rgb(0xfef3c7));
}

fn draw_sunder_mark(frame: &mut Frame, x: f32, y: f32) {
    frame.fill_rectangle(Point::new(x - 5.0, y - 5.0), Size::new(10.0, 10.0), rgba(0xf97316, 0.85));
    let crack = Path::line(Point::new(x - 4.0, y - 4.0), Point::new(x + 4.0, y + 4.0));
    frame.stroke(&crack, Stroke::default().with_color(rgb(0x18141e)).with_width(2.0));
}

fn draw_weaken_arrows(frame: &mut Frame, x: f32, y: f32, t: f32) {
    let drop = (t * 2.5).sin() * 3.0;
    let color = rgba(0xa78bfa, 0.9);
    frame.fill_rectangle(Point::new(x - 2.0, y - 6.0 + drop), Size::new(4.0, 10.0), color);
    frame.fill_rectangle(Point::new(x - 6.0, y + 2.0 + drop), Size::new(12.0, 3.0), color);
    frame.fill_rectangle(Point::new(x - 3.0, y + 5.0 + drop), Size::new(6.0, 3.0), color);
}

fn draw_intent_cue(frame: &mut Frame, intent: Intent, cx: f32, y: f32, t: f32) {
    let color = match intent {
        Intent::Heavy | Intent::Pounce => rgb(0xef4444),
        Intent::Steal | Intent::Song => rgb(0xf59e0b),
        Intent::Shell | Intent::Burrow => rgb(0x60a5fa),
        Intent::Erupt => rgb(0xef4444),
        Intent::Warp => rgb(0xa78bfa),
        Intent::Charge => rgb(0xfacc15),
        Intent::Lightning => rgb(0xef4444),
        Intent::Light | Intent::Advance => return,
    };
    let bob = (t * 6.5).sin().abs() * 4.0;
    let cy = y - bob;
    // Pixel exclamation mark with crisp dark backing.
    frame.fill_rectangle(Point::new(cx - 4.0, cy - 16.0), Size::new(8.0, 14.0), rgb(0x18141e));
    frame.fill_rectangle(Point::new(cx - 4.0, cy), Size::new(8.0, 7.0), rgb(0x18141e));
    frame.fill_rectangle(Point::new(cx - 2.0, cy - 14.0), Size::new(4.0, 10.0), color);
    frame.fill_rectangle(Point::new(cx - 2.0, cy + 2.0), Size::new(4.0, 3.0), color);
}

fn draw_effect(frame: &mut Frame, effect: ActiveEffect, hero_mid: Point, monster_mid: Point) {
    let t = effect.progress;
    let alpha = (1.0 - t).clamp(0.0, 1.0);
    let target_pt = match effect.target {
        Target::Hero => hero_mid,
        Target::Monster => monster_mid,
    };

    match effect.kind {
        HitKind::Melee | HitKind::Power => {
            let power = effect.kind == HitKind::Power || effect.critical;
            let color = match (effect.target, power) {
                (Target::Monster, true) => rgb(0xfacc15),
                (Target::Monster, false) => rgb(0xf8fafc),
                (Target::Hero, true) => rgb(0xf97316),
                (Target::Hero, false) => rgb(0xef4444),
            };
            let span = if power { 42.0 } else { 30.0 };
            let dir = if effect.target == Target::Monster { 1.0 } else { -1.0 };
            let sweep = (t * 1.4).min(1.0);
            let p0 = Point::new(target_pt.x - span * 0.65 * dir, target_pt.y - span * 0.75);
            let p2 = Point::new(target_pt.x + span * 0.65 * dir, target_pt.y + span * 0.75);
            let cur = Point::new(p0.x + (p2.x - p0.x) * sweep, p0.y + (p2.y - p0.y) * sweep);
            let ctrl = Point::new(target_pt.x + span * 0.55 * dir, target_pt.y - span * 0.15);
            let slash = Path::new(|b| {
                b.move_to(p0);
                b.quadratic_curve_to(ctrl, cur);
            });
            frame.stroke(
                &slash,
                Stroke::default().with_color(Color { a: alpha * 0.45, ..color }).with_width(if power { 12.0 } else { 8.0 }),
            );
            frame
                .stroke(&slash, Stroke::default().with_color(Color { a: alpha, ..Color::WHITE }).with_width(if power { 4.5 } else { 3.0 }));

            // Impact sparks.
            let count = if power { 6 } else { 4 };
            for i in 0..count {
                let ang = i as f32 * (TAU / count as f32) + 0.4;
                let dist = 10.0 + t * if power { 38.0 } else { 24.0 };
                let sp = Point::new(target_pt.x + ang.cos() * dist, target_pt.y + ang.sin() * dist);
                frame.fill_rectangle(Point::new(sp.x - 2.0, sp.y - 2.0), Size::new(4.0, 4.0), Color { a: alpha, ..color });
            }
        }
        HitKind::Ranged => {
            // Arrow zips from hero to monster over the first 72%, then bursts into sparks.
            let flight = (t / 0.72).min(1.0);
            let start = Point::new(hero_mid.x + 28.0, hero_mid.y - 6.0);
            let end = Point::new(monster_mid.x - 10.0, monster_mid.y - 4.0);
            let arc_lift = -(flight * std::f32::consts::PI).sin() * 18.0;
            let tip = Point::new(start.x + (end.x - start.x) * flight, start.y + (end.y - start.y) * flight + arc_lift);
            if t < 0.80 {
                let tail = Point::new(tip.x - 26.0, tip.y - arc_lift * 0.12);
                let trail = Path::line(Point::new(tip.x - 54.0, tip.y), tip);
                let trail_color = if effect.critical { rgb(0xfacc15) } else { rgb(0xe2e8f0) };
                frame.stroke(&trail, Stroke::default().with_color(Color { a: alpha * 0.4, ..trail_color }).with_width(2.0));
                frame.stroke(&Path::line(tail, tip), Stroke::default().with_color(rgb(0x8b5a2b)).with_width(3.0));
                frame.fill_rectangle(Point::new(tip.x - 2.0, tip.y - 2.5), Size::new(6.0, 5.0), trail_color);
                frame.fill_rectangle(Point::new(tail.x - 3.0, tail.y - 3.0), Size::new(5.0, 6.0), rgb(0xfef3c7));
            }
            if t >= 0.65 {
                let burst_t = ((t - 0.65) / 0.35).clamp(0.0, 1.0);
                let burst_a = 1.0 - burst_t;
                for i in 0..5 {
                    let ang = i as f32 * (TAU / 5.0);
                    let dist = 6.0 + burst_t * 24.0;
                    frame.fill_rectangle(
                        Point::new(end.x + ang.cos() * dist - 2.0, end.y + ang.sin() * dist - 2.0),
                        Size::new(4.0, 4.0),
                        Color { a: burst_a, ..if effect.critical { rgb(0xfacc15) } else { Color::WHITE } },
                    );
                }
            }
        }
        HitKind::Bleed => {
            for i in 0..6 {
                let ang = i as f32 * (TAU / 6.0) + 0.3;
                let dist = 8.0 + t * 24.0;
                let drop_y = t * t * 18.0;
                frame.fill_rectangle(
                    Point::new(target_pt.x + ang.cos() * dist - 2.0, target_pt.y + ang.sin() * dist * 0.6 + drop_y),
                    Size::new(4.0, 6.0),
                    rgba(0xdc2626, alpha),
                );
            }
        }
        HitKind::Burst => {
            let radius = 14.0 + t * 56.0;
            frame.stroke(&Path::circle(monster_mid, radius), Stroke::default().with_color(rgba(0xf97316, alpha * 0.85)).with_width(6.0));
            frame.stroke(
                &Path::circle(target_pt, 10.0 + t * 34.0),
                Stroke::default().with_color(rgba(0xfacc15, alpha * 0.85)).with_width(4.0),
            );
            for i in 0..8 {
                let ang = i as f32 * (TAU / 8.0);
                let dist = 12.0 + t * 44.0;
                frame.fill_rectangle(
                    Point::new(target_pt.x + ang.cos() * dist - 3.0, target_pt.y + ang.sin() * dist - 3.0),
                    Size::new(6.0, 6.0),
                    rgba(0xfef08a, alpha),
                );
            }
        }
    }
}

fn draw_damage_number(frame: &mut Frame, number: &ActiveNumber, anchor_x: f32, anchor_y: f32) {
    let rise = 1.0 - (1.0 - number.progress).powi(2);
    let alpha = if number.progress < 0.6 { 1.0 } else { (1.0 - number.progress) / 0.4 };
    let position = Point::new(anchor_x + number.nudge, anchor_y - rise * 36.0);
    let make = |offset: Vector, color: Color| canvas::Text {
        content: number.text.clone(),
        position: position + offset,
        color: Color { a: alpha, ..color },
        size: Pixels(number.size),
        align_x: Alignment::Center,
        align_y: alignment::Vertical::Center,
        ..canvas::Text::default()
    };
    for offset in [Vector::new(-1.5, 0.0), Vector::new(1.5, 0.0), Vector::new(0.0, -1.5), Vector::new(0.0, 1.5)] {
        frame.fill_text(make(offset, Color::BLACK));
    }
    frame.fill_text(make(Vector::ZERO, number.color));
}

#[allow(clippy::too_many_arguments)]
fn draw_stage_hud(
    frame: &mut Frame,
    zone: Zone,
    arena_wave: Option<u32>,
    distance: u32,
    monster_name: &str,
    in_reach: bool,
    ranged_weapon: bool,
    outcome: Option<Outcome>,
    w: f32,
) {
    // Zone / Pit wave badge (top-left).
    let zone_name = match arena_wave {
        Some(wave) => format!("The Pit · Wave {wave}"),
        None => zone.name().to_string(),
    };
    let zone_w = (zone_name.len() as f32 * 7.4 + 18.0).max(90.0);
    frame.fill_rectangle(Point::new(10.0, 8.0), Size::new(zone_w, 22.0), rgba(0x110e16, 0.65));
    frame.fill_text(canvas::Text {
        content: zone_name,
        position: Point::new(19.0, 19.0),
        color: rgb(0xfde68a),
        size: Pixels(12.0),
        align_y: alignment::Vertical::Center,
        ..canvas::Text::default()
    });

    // Distance / outcome pill (top-right).
    let (label, accent) = match outcome {
        Some(Outcome::Won) => (format!("{monster_name} defeated!"), rgb(0x4ade80)),
        Some(Outcome::Lost) => ("Fallen in battle...".to_string(), rgb(0xef4444)),
        Some(Outcome::Fled) => ("Escaped!".to_string(), rgb(0x60a5fa)),
        None if distance == 0 => ("Melee range".to_string(), rgb(0xf97316)),
        None if in_reach && ranged_weapon => (format!("Distance {distance} · In bow range"), rgb(0xfacc15)),
        None => (format!("Distance {distance} · Out of reach"), rgb(0xcbd5e1)),
    };
    let pill_w = (label.len() as f32 * 7.0 + 20.0).max(110.0);
    let pill_x = (w - pill_w - 10.0).max(zone_w + 18.0);
    frame.fill_rectangle(Point::new(pill_x, 8.0), Size::new(pill_w, 22.0), rgba(0x110e16, 0.65));
    frame.fill_text(canvas::Text {
        content: label,
        position: Point::new(pill_x + pill_w * 0.5, 19.0),
        color: accent,
        size: Pixels(12.0),
        align_x: Alignment::Center,
        align_y: alignment::Vertical::Center,
        ..canvas::Text::default()
    });
}

fn draw_stage_border(frame: &mut Frame, w: f32, h: f32) {
    frame.stroke_rectangle(
        Point::new(1.0, 1.0),
        Size::new((w - 2.0).max(0.0), (h - 2.0).max(0.0)),
        Stroke::default().with_color(rgba(0x0b0910, 0.85)).with_width(2.0),
    );
    frame.stroke_rectangle(
        Point::new(3.0, 3.0),
        Size::new((w - 6.0).max(0.0), (h - 6.0).max(0.0)),
        Stroke::default().with_color(rgba(0xffffff, 0.14)).with_width(1.0),
    );
}
