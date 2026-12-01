/// The elemental type of a creature or a move (Fire beats Grass, etc.).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElementType {
    Normal,
    Fire,
    Water,
    Grass,
}

impl ElementType {
    /// Damage multiplier when a move of type `self` hits a creature of type `defender`.
    pub fn effectiveness(self, defender: ElementType) -> f32 {
        use ElementType::*;
        match (self, defender) {
            (Fire, Grass) | (Water, Fire) | (Grass, Water) => 2.0,
            (Fire, Water) | (Water, Grass) | (Grass, Fire) => 0.5,
            (Fire, Fire) | (Water, Water) | (Grass, Grass) => 0.5,
            _ => 1.0,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            ElementType::Normal => "Normal",
            ElementType::Fire => "Fire",
            ElementType::Water => "Water",
            ElementType::Grass => "Grass",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_chart() {
        assert_eq!(ElementType::Fire.effectiveness(ElementType::Grass), 2.0);
        assert_eq!(ElementType::Water.effectiveness(ElementType::Fire), 2.0);
        assert_eq!(ElementType::Grass.effectiveness(ElementType::Water), 2.0);
        assert_eq!(ElementType::Fire.effectiveness(ElementType::Water), 0.5);
        assert_eq!(ElementType::Normal.effectiveness(ElementType::Fire), 1.0);
    }
}
