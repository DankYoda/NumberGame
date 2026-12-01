use crate::element::ElementType;
use crate::moves::*;

#[derive(Debug, Clone)]
pub struct MoveSlot {
    pub mv: Move,
    pub pp: u32,
}

#[derive(Debug, Clone)]
pub struct Creature {
    pub name: String,
    pub element: ElementType,
    pub level: u32,
    pub max_hp: u32,
    pub hp: u32,
    pub attack: u32,
    pub defense: u32,
    pub speed: u32,
    pub moves: Vec<MoveSlot>,
}

impl Creature {
    pub fn new(
        name: &str,
        element: ElementType,
        (max_hp, attack, defense, speed): (u32, u32, u32, u32),
        moves: &[Move],
    ) -> Self {
        Self {
            name: name.to_string(),
            element,
            level: 10,
            max_hp,
            hp: max_hp,
            attack,
            defense,
            speed,
            moves: moves.iter().map(|&mv| MoveSlot { mv, pp: mv.max_pp }).collect(),
        }
    }

    pub fn is_fainted(&self) -> bool {
        self.hp == 0
    }

    pub fn take_damage(&mut self, amount: u32) {
        self.hp = self.hp.saturating_sub(amount);
    }

    /// Heals up to `amount`, never above max HP. Returns how much was actually restored.
    pub fn heal(&mut self, amount: u32) -> u32 {
        let before = self.hp;
        self.hp = (self.hp + amount).min(self.max_hp);
        self.hp - before
    }

    /// Indexes of moves that still have PP.
    pub fn usable_moves(&self) -> Vec<usize> {
        (0..self.moves.len()).filter(|&i| self.moves[i].pp > 0).collect()
    }
}

/// Every creature you can pick (and fight against).
pub fn roster() -> Vec<Creature> {
    vec![
        //                                       (hp, atk, def, spd)
        Creature::new("Emberpup", ElementType::Fire, (44, 56, 42, 60), &[TACKLE, EMBER, FLAME_BURST, QUICK_JAB]),
        Creature::new("Tidalfin", ElementType::Water, (50, 48, 56, 44), &[TACKLE, SPLASH_SHOT, TIDAL_CRASH, QUICK_JAB]),
        Creature::new("Sproutle", ElementType::Grass, (48, 50, 50, 50), &[TACKLE, LEAF_FLICK, THORN_STORM, QUICK_JAB]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heal_is_capped_at_max_hp() {
        let mut c = roster().remove(0);
        c.take_damage(5);
        assert_eq!(c.heal(20), 5);
        assert_eq!(c.hp, c.max_hp);
    }
}
