//! The camp shop: spend gold on supplies that help in the next fight, or sell spare gear.

use crate::gear::{Item, Rarity};

/// Most extra potions you can pack for one battle.
pub const MAX_EXTRA_POTIONS: u32 = 3;
/// A whetstone sharpens every strike (and riposte) by this much.
pub const WHETSTONE_BONUS: f32 = 1.25;
/// An ironbark tonic cuts damage taken to this fraction.
pub const TONIC_DAMAGE_TAKEN: f32 = 0.75;

/// Things the shop sells. Everything lasts for the next battle only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Supply {
    /// One more potion to drink in the next battle.
    Potion,
    /// Harder hits for the whole battle.
    Whetstone,
    /// Take less damage for the whole battle.
    IronbarkTonic,
    /// Start the battle with full stamina.
    StaminaDraught,
}

impl Supply {
    pub const ALL: [Supply; 4] = [Supply::Potion, Supply::Whetstone, Supply::IronbarkTonic, Supply::StaminaDraught];

    pub fn name(self) -> &'static str {
        match self {
            Supply::Potion => "Healing Potion",
            Supply::Whetstone => "Whetstone",
            Supply::IronbarkTonic => "Ironbark Tonic",
            Supply::StaminaDraught => "Stamina Draught",
        }
    }

    pub fn description(self) -> String {
        match self {
            Supply::Potion => format!("+1 potion next battle (up to {MAX_EXTRA_POTIONS} extra)"),
            Supply::Whetstone => format!("+{:.0}% damage next battle", (WHETSTONE_BONUS - 1.0) * 100.0),
            Supply::IronbarkTonic => format!("-{:.0}% damage taken next battle", (1.0 - TONIC_DAMAGE_TAKEN) * 100.0),
            Supply::StaminaDraught => "Start next battle at full stamina".to_string(),
        }
    }

    pub fn price(self) -> u32 {
        match self {
            Supply::Potion => 15,
            Supply::Whetstone => 30,
            Supply::IronbarkTonic => 30,
            Supply::StaminaDraught => 20,
        }
    }
}

/// Supplies bought at camp, used up by the next battle.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Provisions {
    pub extra_potions: u32,
    pub whetstone: bool,
    pub tonic: bool,
    pub draught: bool,
}

impl Provisions {
    /// False once you're carrying as many of `supply` as one battle allows.
    pub fn has_room_for(&self, supply: Supply) -> bool {
        match supply {
            Supply::Potion => self.extra_potions < MAX_EXTRA_POTIONS,
            Supply::Whetstone => !self.whetstone,
            Supply::IronbarkTonic => !self.tonic,
            Supply::StaminaDraught => !self.draught,
        }
    }

    pub fn add(&mut self, supply: Supply) {
        match supply {
            Supply::Potion => self.extra_potions += 1,
            Supply::Whetstone => self.whetstone = true,
            Supply::IronbarkTonic => self.tonic = true,
            Supply::StaminaDraught => self.draught = true,
        }
    }

    /// Short labels for everything packed, e.g. ["+2 potions", "Whetstone"].
    pub fn labels(&self) -> Vec<String> {
        let mut labels = Vec::new();
        if self.extra_potions > 0 {
            labels.push(format!("+{} potion{}", self.extra_potions, if self.extra_potions == 1 { "" } else { "s" }));
        }
        for (packed, supply) in [(self.whetstone, Supply::Whetstone), (self.tonic, Supply::IronbarkTonic), (self.draught, Supply::StaminaDraught)] {
            if packed {
                labels.push(supply.name().to_string());
            }
        }
        labels
    }

    /// Multiplier on the hero's strikes.
    pub fn damage_multiplier(&self) -> f32 {
        if self.whetstone {
            WHETSTONE_BONUS
        } else {
            1.0
        }
    }

    /// Multiplier on damage the hero takes.
    pub fn damage_taken_multiplier(&self) -> f32 {
        if self.tonic {
            TONIC_DAMAGE_TAKEN
        } else {
            1.0
        }
    }
}

/// Gold the shop pays for a piece of gear.
pub fn sell_price(item: &Item) -> u32 {
    match item.rarity() {
        Rarity::Common => 5,
        Rarity::Uncommon => 12,
        Rarity::Rare => 25,
        Rarity::Legendary => 50,
        Rarity::Mythic => 80,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn potions_stack_up_to_the_limit_and_buffs_only_once() {
        let mut packed = Provisions::default();
        for _ in 0..MAX_EXTRA_POTIONS {
            assert!(packed.has_room_for(Supply::Potion));
            packed.add(Supply::Potion);
        }
        assert!(!packed.has_room_for(Supply::Potion));

        assert!(packed.has_room_for(Supply::Whetstone));
        packed.add(Supply::Whetstone);
        assert!(!packed.has_room_for(Supply::Whetstone));
        assert_eq!(packed.damage_multiplier(), WHETSTONE_BONUS);
    }
}
