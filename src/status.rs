//! Status effects the hero's weapons can inflict on monsters.

/// Bleed lasts this many turns and ticks for this fraction of the hero's attack each turn.
const BLEED_TURNS: u32 = 3;
const BLEED_POWER: f32 = 0.3;
const WEAKEN_TURNS: u32 = 2;
/// A weakened monster deals this fraction of its normal damage.
pub const WEAKEN_MULTIPLIER: f32 = 0.75;
const SUNDER_TURNS: u32 = 3;
/// A sundered monster takes this much extra damage.
pub const SUNDER_MULTIPLIER: f32 = 1.25;
const PIN_TURNS: u32 = 2;
/// After a stun wears off, the monster can't be stunned again for this many turns.
const STUN_COOLDOWN: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Damage every turn, ignoring armor.
    Bleed,
    /// Deals less damage.
    Weaken,
    /// Takes more damage.
    Sunder,
    /// Loses its next move.
    Stun,
    /// Can only use its basic attack.
    Pin,
}

impl Effect {
    /// Which effect a weapon type inflicts, and the chance per hit.
    pub fn for_weapon(kind: &str) -> Option<(Effect, f64)> {
        match kind {
            "Dagger" => Some((Effect::Bleed, 0.40)),
            "Sword" => Some((Effect::Weaken, 0.30)),
            "Greatsword" => Some((Effect::Sunder, 0.30)),
            "Greathammer" => Some((Effect::Stun, 0.25)),
            "Warhammer" => Some((Effect::Stun, 0.20)),
            "Shortbow" | "Longbow" => Some((Effect::Pin, 0.30)),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Effect::Bleed => "Bleed",
            Effect::Weaken => "Weaken",
            Effect::Sunder => "Sunder",
            Effect::Stun => "Stun",
            Effect::Pin => "Pin",
        }
    }
}

/// Effects currently on a monster. Durations count down at the end of each turn.
#[derive(Debug, Clone, Default)]
pub struct Statuses {
    pub bleed_turns: u32,
    pub bleed_damage: u32,
    pub weakened: u32,
    pub sundered: u32,
    pub pinned: u32,
    pub stunned: bool,
    stun_cooldown: u32,
}

impl Statuses {
    /// Applies an effect. `hero_attack` sets bleed damage. Returns false if it didn't take hold.
    pub fn apply(&mut self, effect: Effect, hero_attack: u32) -> bool {
        match effect {
            Effect::Bleed => {
                self.bleed_turns = BLEED_TURNS;
                let damage = ((hero_attack as f32 * BLEED_POWER).round() as u32).max(1);
                self.bleed_damage = self.bleed_damage.max(damage);
            }
            Effect::Weaken => self.weakened = WEAKEN_TURNS,
            Effect::Sunder => self.sundered = SUNDER_TURNS,
            Effect::Pin => self.pinned = PIN_TURNS,
            Effect::Stun => {
                if self.stunned || self.stun_cooldown > 0 {
                    return false;
                }
                self.stunned = true;
            }
        }
        true
    }

    /// Uses up a stun when the monster would act. Returns true if it was stunned.
    pub fn consume_stun(&mut self) -> bool {
        if self.stunned {
            self.stunned = false;
            self.stun_cooldown = STUN_COOLDOWN;
            true
        } else {
            false
        }
    }

    /// Bleed damage dealt this tick (0 if not bleeding).
    pub fn bleed_tick(&self) -> u32 {
        if self.bleed_turns > 0 {
            self.bleed_damage
        } else {
            0
        }
    }

    /// Counts every duration down by one turn.
    pub fn tick_down(&mut self) {
        for turns in [&mut self.bleed_turns, &mut self.weakened, &mut self.sundered, &mut self.pinned, &mut self.stun_cooldown] {
            *turns = turns.saturating_sub(1);
        }
        if self.bleed_turns == 0 {
            self.bleed_damage = 0;
        }
    }

    pub fn damage_dealt_multiplier(&self) -> f32 {
        if self.weakened > 0 {
            WEAKEN_MULTIPLIER
        } else {
            1.0
        }
    }

    pub fn damage_taken_multiplier(&self) -> f32 {
        if self.sundered > 0 {
            SUNDER_MULTIPLIER
        } else {
            1.0
        }
    }

    /// Short labels for the UI, e.g. "Bleeding 6/turn (2)".
    pub fn labels(&self) -> Vec<String> {
        let mut labels = Vec::new();
        if self.stunned {
            labels.push("Stunned".to_string());
        }
        if self.bleed_turns > 0 {
            labels.push(format!("Bleeding {}/turn ({})", self.bleed_damage, self.bleed_turns));
        }
        if self.weakened > 0 {
            labels.push(format!("Weakened ({})", self.weakened));
        }
        if self.sundered > 0 {
            labels.push(format!("Sundered ({})", self.sundered));
        }
        if self.pinned > 0 {
            labels.push(format!("Pinned ({})", self.pinned));
        }
        labels
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stun_cannot_chain() {
        let mut s = Statuses::default();
        assert!(s.apply(Effect::Stun, 10));
        assert!(!s.apply(Effect::Stun, 10), "already stunned");
        assert!(s.consume_stun());
        assert!(!s.apply(Effect::Stun, 10), "on cooldown right after a stun");
        s.tick_down();
        s.tick_down();
        assert!(s.apply(Effect::Stun, 10));
    }

    #[test]
    fn effects_wear_off() {
        let mut s = Statuses::default();
        for effect in [Effect::Bleed, Effect::Weaken, Effect::Sunder, Effect::Pin] {
            s.apply(effect, 20);
        }
        assert_eq!(s.bleed_tick(), 6);
        for _ in 0..3 {
            s.tick_down();
        }
        assert!(s.labels().is_empty());
        assert_eq!(s.bleed_tick(), 0);
        assert_eq!(s.damage_dealt_multiplier(), 1.0);
        assert_eq!(s.damage_taken_multiplier(), 1.0);
    }

    #[test]
    fn every_weapon_kind_has_an_effect() {
        for kind in ["Dagger", "Sword", "Greatsword", "Greathammer", "Warhammer", "Shortbow", "Longbow"] {
            assert!(Effect::for_weapon(kind).is_some(), "{kind}");
        }
    }
}
