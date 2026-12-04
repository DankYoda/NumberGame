//! The village shop: spend gold on supplies that help in the next fight, or sell spare gear.

use serde::{Deserialize, Serialize};

use crate::gear::{Item, Rarity};

/// Most of any one supply you can carry.
pub const MAX_CARRY: u32 = 3;
/// A whetstone sharpens every strike (and riposte) by this much for the rest of the fight.
pub const WHETSTONE_BONUS: f32 = 1.25;
/// An ironbark tonic cuts damage taken to this fraction for the rest of the fight.
pub const TONIC_DAMAGE_TAKEN: f32 = 0.75;
/// Emberhold's cooling salve: its price, and how many steps across ash it keeps the heat off.
pub const SALVE_PRICE: u32 = 20;
pub const SALVE_STEPS: u32 = 60;

/// Things the shop sells. They go in your pack and are used mid-fight, taking your turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Supply {
    /// Drunk with the Potion action once your free potions run out.
    Potion,
    /// Harder hits for the rest of the fight.
    Whetstone,
    /// Take less damage for the rest of the fight.
    IronbarkTonic,
    /// Refill stamina.
    StaminaDraught,
    /// Cure poison.
    Antidote,
}

impl Supply {
    pub const ALL: [Supply; 5] = [Supply::Potion, Supply::Whetstone, Supply::IronbarkTonic, Supply::StaminaDraught, Supply::Antidote];
    /// The supplies with their own battle button. (Potions use the Potion button.)
    pub const USABLE: [Supply; 4] = [Supply::Whetstone, Supply::IronbarkTonic, Supply::StaminaDraught, Supply::Antidote];

    pub fn name(self) -> &'static str {
        match self {
            Supply::Potion => "Healing Potion",
            Supply::Whetstone => "Whetstone",
            Supply::IronbarkTonic => "Ironbark Tonic",
            Supply::StaminaDraught => "Stamina Draught",
            Supply::Antidote => "Antidote",
        }
    }

    pub fn description(self) -> String {
        match self {
            Supply::Potion => "An extra potion, drunk after your free ones run out".to_string(),
            Supply::Whetstone => format!("+{:.0}% damage for the rest of a fight", (WHETSTONE_BONUS - 1.0) * 100.0),
            Supply::IronbarkTonic => format!("-{:.0}% damage taken for the rest of a fight", (1.0 - TONIC_DAMAGE_TAKEN) * 100.0),
            Supply::StaminaDraught => "Refill your stamina mid-fight".to_string(),
            Supply::Antidote => "Cure poison mid-fight".to_string(),
        }
    }

    pub fn price(self) -> u32 {
        match self {
            Supply::Potion => 15,
            Supply::Whetstone => 30,
            Supply::IronbarkTonic => 30,
            Supply::StaminaDraught => 20,
            Supply::Antidote => 25,
        }
    }
}

/// Supplies you're carrying. Whatever you don't use stays in your pack after the fight.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pack {
    pub potions: u32,
    pub whetstones: u32,
    pub tonics: u32,
    pub draughts: u32,
    pub antidotes: u32,
}

impl Pack {
    pub fn count(&self, supply: Supply) -> u32 {
        match supply {
            Supply::Potion => self.potions,
            Supply::Whetstone => self.whetstones,
            Supply::IronbarkTonic => self.tonics,
            Supply::StaminaDraught => self.draughts,
            Supply::Antidote => self.antidotes,
        }
    }

    fn count_mut(&mut self, supply: Supply) -> &mut u32 {
        match supply {
            Supply::Potion => &mut self.potions,
            Supply::Whetstone => &mut self.whetstones,
            Supply::IronbarkTonic => &mut self.tonics,
            Supply::StaminaDraught => &mut self.draughts,
            Supply::Antidote => &mut self.antidotes,
        }
    }

    pub fn has_room_for(&self, supply: Supply) -> bool {
        self.count(supply) < MAX_CARRY
    }

    pub fn add(&mut self, supply: Supply) {
        *self.count_mut(supply) += 1;
    }

    /// Uses one up. Returns false if there were none.
    pub fn take(&mut self, supply: Supply) -> bool {
        let count = self.count_mut(supply);
        if *count == 0 {
            return false;
        }
        *count -= 1;
        true
    }
}

/// Gold the shop pays for a piece of gear: more for rarer and better-made pieces.
pub fn sell_price(item: &Item) -> u32 {
    let base = match item.rarity() {
        Rarity::Common => 5.0,
        Rarity::Uncommon => 12.0,
        Rarity::Rare => 25.0,
        Rarity::Legendary => 50.0,
        Rarity::Mythic => 80.0,
    };
    (base * item.quality().multiplier()).round() as u32
}

/// Gold the Quillforge charges to temper a piece of gear up to the next rarity, or `None` if
/// it's already Mythic.
pub fn temper_price(item: &Item) -> Option<u32> {
    Some(match item.rarity().next()? {
        Rarity::Common => unreachable!("nothing tempers down to Common"),
        Rarity::Uncommon => 40,
        Rarity::Rare => 100,
        Rarity::Legendary => 220,
        Rarity::Mythic => 400,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_holds_up_to_the_limit_and_hands_supplies_out() {
        let mut pack = Pack::default();
        for _ in 0..MAX_CARRY {
            assert!(pack.has_room_for(Supply::Whetstone));
            pack.add(Supply::Whetstone);
        }
        assert!(!pack.has_room_for(Supply::Whetstone));
        assert!(pack.has_room_for(Supply::Potion));

        assert!(pack.take(Supply::Whetstone));
        assert_eq!(pack.count(Supply::Whetstone), MAX_CARRY - 1);
        assert!(!pack.take(Supply::Potion));
    }
}
