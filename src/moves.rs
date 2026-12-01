use crate::element::ElementType;

#[derive(Debug, Clone, Copy)]
pub struct Move {
    pub name: &'static str,
    pub element: ElementType,
    pub power: u32,
    /// Chance to hit, out of 100.
    pub accuracy: u32,
    pub max_pp: u32,
}

pub const TACKLE: Move = Move { name: "Tackle", element: ElementType::Normal, power: 40, accuracy: 100, max_pp: 35 };
pub const QUICK_JAB: Move = Move { name: "Quick Jab", element: ElementType::Normal, power: 60, accuracy: 95, max_pp: 20 };
pub const EMBER: Move = Move { name: "Ember", element: ElementType::Fire, power: 40, accuracy: 100, max_pp: 25 };
pub const FLAME_BURST: Move = Move { name: "Flame Burst", element: ElementType::Fire, power: 90, accuracy: 85, max_pp: 10 };
pub const SPLASH_SHOT: Move = Move { name: "Splash Shot", element: ElementType::Water, power: 40, accuracy: 100, max_pp: 25 };
pub const TIDAL_CRASH: Move = Move { name: "Tidal Crash", element: ElementType::Water, power: 90, accuracy: 85, max_pp: 10 };
pub const LEAF_FLICK: Move = Move { name: "Leaf Flick", element: ElementType::Grass, power: 40, accuracy: 100, max_pp: 25 };
pub const THORN_STORM: Move = Move { name: "Thorn Storm", element: ElementType::Grass, power: 90, accuracy: 85, max_pp: 10 };

/// Used automatically when a creature has no PP left on any move. Hurts the user too.
pub const STRUGGLE: Move = Move { name: "Struggle", element: ElementType::Normal, power: 50, accuracy: 100, max_pp: 1 };
