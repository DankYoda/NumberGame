use iced::widget::{button, column, container, progress_bar, row, scrollable, space, text, Column};
use iced::time::{self, Duration, Instant};
use iced::keyboard::{self, key::Named, Key};
use iced::widget::stack;
use iced::{Center, Color, Element, Fill, Subscription, Theme};

use crate::battle::{
    Action, Battle, Outcome, Target, ATTACK_STAMINA_GAIN, BRACE_BONUS, DEFEND_STAMINA_GAIN, MAX_STAMINA, POWER_ATTACK_ACCURACY,
    POWER_ATTACK_COST, POWER_ATTACK_MULTIPLIER, RETREAT_COST,
};
use crate::gear::{Item, Rarity, Slot};
use crate::hero::{Hero, Stats, HP_PER_LEVEL, STRENGTH_PER_LEVEL};
use crate::monster::Intent;
use crate::popups::Popups;
use crate::shop::{sell_price, Supply, MAX_CARRY, TONIC_DAMAGE_TAKEN, WHETSTONE_BONUS};
use crate::sprites::{self, Sprite, SIZE};
use crate::tiles::MapView;
use crate::world::{Dir, Event, World};

const LOG_LINES_SHOWN: usize = 9;
const WORLD_LOG_LINES_SHOWN: usize = 4;
/// Screen pixels per sprite pixel.
const SPRITE_SCALE: f32 = 5.0;
const COMBATANT_WIDTH: f32 = 380.0;

#[derive(Debug, Clone)]
pub enum Message {
    /// Take a step on the world map.
    Move(Dir),
    LeaveCamp,
    Act(Action),
    /// After a win: collect the rewards and head back out into the world.
    Continue,
    Equip(usize),
    Unequip(Slot),
    /// Sell a bag item to the shop.
    Sell(usize),
    Buy(Supply),
    NewGame,
    /// Animation clock, only running while hit flashes or damage numbers are showing.
    Tick(Instant),
}

pub enum Screen {
    /// Walking around the map.
    World,
    /// Resting, gearing up and shopping.
    Camp,
    Battle(Battle),
}

pub struct Game {
    hero: Hero,
    wins: u32,
    world: World,
    /// What's happened out in the world lately: fights won, level ups, and so on.
    world_log: Vec<String>,
    screen: Screen,
    /// Hit flashes and floating damage numbers.
    popups: Popups,
    now: Instant,
}

impl Default for Game {
    fn default() -> Self {
        Game {
            hero: Hero::new(&mut rand::rng()),
            wins: 0,
            world: World::new(&mut rand::rng()),
            world_log: vec![
                "Your adventure begins at camp. The meadow is quiet, but the lands beyond are not.".to_string(),
            ],
            screen: Screen::World,
            popups: Popups::default(),
            now: Instant::now(),
        }
    }
}

impl Game {
    pub fn update(&mut self, message: Message) {
        match message {
            Message::Move(dir) => {
                if !matches!(self.screen, Screen::World) {
                    return;
                }
                match self.world.step(dir, &mut rand::rng()) {
                    Event::Blocked | Event::Moved => {}
                    Event::ReachedCamp => {
                        self.hero.hp = self.hero.max_hp;
                        self.screen = Screen::Camp;
                    }
                    Event::Encounter { monster, ambush } => {
                        let opener = if ambush {
                            format!("The {} ambushes you!", monster.name)
                        } else {
                            format!("You charge at the {}!", monster.name)
                        };
                        let pack = std::mem::take(&mut self.hero.pack);
                        let mut battle = Battle::new(&self.hero, monster, pack);
                        battle.log.insert(0, opener);
                        self.screen = Screen::Battle(battle);
                    }
                }
            }
            Message::LeaveCamp => {
                if matches!(self.screen, Screen::Camp) {
                    self.screen = Screen::World;
                }
            }
            Message::Act(action) => {
                if let Screen::Battle(battle) = &mut self.screen {
                    battle.take_turn(&mut self.hero, action);
                    self.now = Instant::now();
                    self.popups.add_hits(&battle.hits, self.now);
                }
            }
            Message::Continue => {
                if let Screen::Battle(battle) = &mut self.screen {
                    if battle.outcome == Some(Outcome::Won) {
                        let found = std::mem::take(&mut battle.loot);
                        let names: Vec<String> = found.iter().map(|item| item.name().to_string()).collect();
                        self.world_log.push(format!(
                            "Defeated the {}: +{} XP, +{} gold. Found {}.",
                            battle.monster.name,
                            battle.monster.xp,
                            battle.gold,
                            names.join(" and ")
                        ));
                        self.hero.bag.extend(found);
                        for level in self.hero.gain_xp(battle.monster.xp) {
                            self.world_log.push(format!("Level up! You reached level {level} (+{HP_PER_LEVEL} max HP, +{STRENGTH_PER_LEVEL} ATK)."));
                        }
                        self.hero.gold += battle.gold;
                        self.hero.pack = std::mem::take(&mut battle.pack); // unused supplies come along
                        self.wins += 1;
                        self.screen = Screen::World;
                        self.popups.clear();
                    }
                }
            }
            Message::Equip(index) => self.hero.equip_from_bag(index),
            Message::Unequip(slot) => self.hero.unequip(slot),
            Message::Sell(index) => {
                self.hero.sell_from_bag(index);
            }
            Message::Buy(supply) => self.hero.buy(supply),
            Message::NewGame => *self = Game::default(),
            Message::Tick(now) => {
                self.now = now;
                self.popups.tick(now);
            }
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let animation = if self.popups.is_active() {
            time::every(Duration::from_millis(30)).map(Message::Tick)
        } else {
            Subscription::none()
        };
        let movement = if matches!(self.screen, Screen::World) {
            keyboard::listen().filter_map(movement_key)
        } else {
            Subscription::none()
        };
        Subscription::batch([animation, movement])
    }

    pub fn view(&self) -> Element<'_, Message> {
        let content = match &self.screen {
            Screen::World => world_view(&self.hero, &self.world, &self.world_log),
            Screen::Camp => camp_view(&self.hero, self.wins),
            Screen::Battle(battle) => battle_view(&self.hero, battle, self.wins, &self.popups, self.now),
        };
        container(content).padding(24).width(Fill).height(Fill).into()
    }
}

// ============================================================================
// World
// ============================================================================

/// Arrow keys and WASD walk around the map.
fn movement_key(event: keyboard::Event) -> Option<Message> {
    let keyboard::Event::KeyPressed { key, .. } = event else {
        return None;
    };
    let dir = match key.as_ref() {
        Key::Named(Named::ArrowUp) | Key::Character("w" | "W") => Dir::Up,
        Key::Named(Named::ArrowDown) | Key::Character("s" | "S") => Dir::Down,
        Key::Named(Named::ArrowLeft) | Key::Character("a" | "A") => Dir::Left,
        Key::Named(Named::ArrowRight) | Key::Character("d" | "D") => Dir::Right,
        _ => return None,
    };
    Some(Message::Move(dir))
}

fn world_view<'a>(hero: &'a Hero, world: &World, log: &'a [String]) -> Element<'a, Message> {
    let danger: Element<'_, Message> = match world.region() {
        Some(region) => {
            let color = match region.danger() {
                0 => Color::from_rgb8(0x3f, 0xb9, 0x50),
                1..=3 => Color::from_rgb8(0xf5, 0xc5, 0x18),
                4..=6 => Color::from_rgb8(0xf9, 0x73, 0x16),
                _ => Color::from_rgb8(0xef, 0x44, 0x44),
            };
            text(region.danger_label()).size(14).color(color).into()
        }
        None => text("Safe").size(14).color(Color::from_rgb8(0x9a, 0x9a, 0x9a)).into(),
    };
    let ratio = hero.hp as f32 / hero.max_hp as f32;
    let hp_style: fn(&Theme) -> progress_bar::Style = if ratio > 0.5 {
        progress_bar::success
    } else if ratio > 0.2 {
        progress_bar::warning
    } else {
        progress_bar::danger
    };
    let header = row![
        column![text(world.place_name()).size(26), danger].spacing(2),
        space::horizontal(),
        column![
            text(format!("Lv. {} · HP {}/{}", hero.level, hero.hp, hero.max_hp)).size(14),
            progress_bar(0.0..=hero.max_hp as f32, hero.hp as f32).girth(8).length(160).style(hp_style),
        ]
        .spacing(4)
        .align_x(iced::Right),
        gold_text(hero.gold, 16),
    ]
    .spacing(18)
    .align_y(Center);

    let map = container(MapView::new(world, sprites::hero(hero)).view()).width(Fill).center_x(Fill);

    let lines = log.iter().rev().take(WORLD_LOG_LINES_SHOWN).rev().map(|line| text(line).size(13).into());
    let log = container(Column::with_children(lines).spacing(2)).padding(10).width(Fill).style(container::bordered_box);

    let hint = text(
        "Arrow keys or WASD to move. Walk into a monster to fight it, and watch out: nearby monsters give chase. \
         Roads are safe. Return to the tent to heal, change gear and shop.",
    )
    .size(12);

    column![header, map, log, hint].spacing(12).into()
}

// ============================================================================
// Camp
// ============================================================================

fn camp_view<'a>(hero: &'a Hero, wins: u32) -> Element<'a, Message> {
    let header = row![
        text("Camp").size(30),
        space::horizontal(),
        gold_text(hero.gold, 16),
        text(format!("Battles won: {wins}")).size(16),
        button(text("Leave camp").size(18)).padding([10, 24]).on_press(Message::LeaveCamp),
    ]
    .spacing(16)
    .align_y(Center);

    let mut page = column![header].spacing(18);
    page = page.push(text("You rest by the fire and recover all your HP.").size(14));

    let xp_needed = hero.xp_to_next_level();
    page = page.push(panel(row![
        sprites::hero(hero).view(SPRITE_SCALE),
        column![
            text(format!("Hero · Level {}", hero.level)).size(18),
            stats_line(hero.max_hp, &hero.stats()),
            row![
                progress_bar(0.0..=xp_needed as f32, hero.xp as f32).girth(8).style(progress_bar::primary),
                text(format!("XP {}/{xp_needed}", hero.xp)).size(12),
            ]
            .spacing(10)
            .align_y(Center),
        ]
        .spacing(8),
    ]
    .spacing(14)
    .align_y(Center)));

    let equipped = [Slot::Weapon, Slot::Armor, Slot::Helmet].map(|slot| {
        let details: Element<'_, Message> = match hero.equipped(slot) {
            Some(item) => column![item_name(&item, 15), text(item.summary()).size(12)].spacing(2).into(),
            None => text("(empty)").size(14).into(),
        };
        row![
            text(slot.name()).size(14).width(70),
            container(details).width(Fill),
            button(text("Unequip").size(12)).on_press_maybe(hero.equipped(slot).is_some().then_some(Message::Unequip(slot))),
        ]
        .spacing(10)
        .align_y(Center)
        .into()
    });
    page = page.push(panel(column![text("Equipped").size(18), Column::with_children(equipped).spacing(10)].spacing(8)));

    let current = hero.stats();
    let bag_rows: Vec<Element<'_, Message>> = hero
        .bag
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let change = stat_changes(&current, &hero.stats_if_equipped(item));
            row![
                column![
                    item_name(item, 15),
                    text(format!("{} · {}", item.slot().name(), item.summary())).size(12),
                    text(change).size(12),
                ]
                .spacing(2)
                .width(Fill),
                button(text("Equip").size(12)).on_press(Message::Equip(i)),
                button(text(format!("Sell {}g", sell_price(item))).size(12)).style(button::secondary).on_press(Message::Sell(i)),
            ]
            .spacing(8)
            .align_y(Center)
            .into()
        })
        .collect();

    let bag_title = text(format!("Bag ({})", hero.bag.len())).size(18);
    let bag = if bag_rows.is_empty() {
        column![bag_title, text("Empty. Win battles to find loot.").size(14)]
    } else {
        column![bag_title, Column::with_children(bag_rows).spacing(12)]
    };
    page = page.push(panel(bag.spacing(8)));
    page = page.push(shop_panel(hero));

    scrollable(page.padding(iced::Padding::ZERO.right(12))).height(Fill).into()
}

/// Supplies to use mid-fight, bought with gold.
fn shop_panel<'a>(hero: &Hero) -> Element<'a, Message> {
    let rows = Supply::ALL.map(|supply| {
        let label = if hero.pack.has_room_for(supply) { format!("Buy {}g", supply.price()) } else { "Full".to_string() };
        row![
            column![text(supply.name()).size(15), text(supply.description()).size(12)].spacing(2).width(Fill),
            text(format!("Have {}/{MAX_CARRY}", hero.pack.count(supply))).size(12),
            button(text(label).size(12)).on_press_maybe(hero.can_buy(supply).then_some(Message::Buy(supply))),
        ]
        .spacing(10)
        .align_y(Center)
        .into()
    });
    panel(
        column![
            row![text("Shop").size(18), space::horizontal(), gold_text(hero.gold, 15)].align_y(Center),
            Column::with_children(rows).spacing(10),
            text("Supplies stay in your pack until used. Using one in battle takes your turn, but always goes first.").size(12),
        ]
        .spacing(8),
    )
}

/// "ATK +6  SPD -4 ..." for the stats that would change.
fn stat_changes(current: &Stats, new: &Stats) -> String {
    let mut parts = Vec::new();
    let diff = |a: i64, b: i64| if b >= a { format!("+{}", b - a) } else { format!("{}", b - a) };
    if new.attack != current.attack {
        parts.push(format!("ATK {}", diff(current.attack as i64, new.attack as i64)));
    }
    if new.speed != current.speed {
        parts.push(format!("SPD {}", diff(current.speed as i64, new.speed as i64)));
    }
    if new.protection != current.protection {
        parts.push(format!("PROT {:+}", new.protection - current.protection));
    }
    if new.dodge != current.dodge {
        let (a, b) = ((current.dodge * 100.0).round() as i64, (new.dodge * 100.0).round() as i64);
        parts.push(format!("DODGE {}%", diff(a, b)));
    }
    if parts.is_empty() {
        "If equipped: no change".to_string()
    } else {
        format!("If equipped: {}", parts.join("  "))
    }
}

// ============================================================================
// Battle
// ============================================================================

fn battle_view<'a>(hero: &'a Hero, battle: &'a Battle, wins: u32, popups: &Popups, now: Instant) -> Element<'a, Message> {
    let monster = &battle.monster;
    let mut monster_info = format!("Battle {} · {} XP\n{}", wins + 1, monster.xp, monster.quirk.description());
    if monster.enraged {
        monster_info += "\nENRAGED: hits harder, more heavy attacks";
    }
    let statuses = monster.statuses.labels();
    if !statuses.is_empty() {
        monster_info += &format!("\n{}", statuses.join(" · "));
    }
    let monster_sprite = sprites::monster(&monster.name).map(|sprite| {
        let sprite = if monster.enraged { sprite.tint(Color::from_rgb8(0xdc, 0x26, 0x26), 0.35) } else { sprite };
        animated_sprite(sprite, Target::Monster, popups, now)
    });
    let monster_panel = combatant_panel(monster.name.clone(), monster_info, monster.hp, monster.max_hp, monster_sprite, true);
    let monster_side: Element<'_, Message> = if battle.outcome.is_none() {
        let color = match battle.intent {
            _ if monster.statuses.stunned => Color::from_rgb8(0x3f, 0xb9, 0x50),
            Intent::Light | Intent::Advance => Color::from_rgb8(0x9a, 0x9a, 0x9a),
            Intent::Steal => Color::from_rgb8(0xf5, 0x9e, 0x0b),
            Intent::Heavy | Intent::Pounce => Color::from_rgb8(0xef, 0x44, 0x44),
        };
        let intent = text(format!("Next: {}", monster.telegraph(battle.intent))).size(15).color(color);
        let intent = column![intent, distance_line(hero, battle)].spacing(4);
        column![monster_panel, intent].spacing(6).width(COMBATANT_WIDTH).into()
    } else {
        monster_panel
    };

    let weapon = hero.weapon.as_ref().map_or("Unarmed".to_string(), |w| w.name.clone());
    let hero_name = format!("You · Lv. {}", hero.level);
    let pips: String = (0..MAX_STAMINA).map(|i| if i < battle.stamina { '●' } else { '○' }).collect();
    let mut hero_info = format!("{weapon}\nStamina {pips} {}/{MAX_STAMINA}", battle.stamina);
    if battle.braced {
        hero_info += &format!("\nBraced: next strike +{:.0}%", (BRACE_BONUS - 1.0) * 100.0);
    }
    let buffs: Vec<&str> = [(battle.sharpened, Supply::Whetstone), (battle.fortified, Supply::IronbarkTonic)]
        .into_iter()
        .filter_map(|(active, supply)| active.then_some(supply.name()))
        .collect();
    if !buffs.is_empty() {
        hero_info += &format!("\n{}", buffs.join(" · "));
    }
    let hero_panel = combatant_panel(hero_name, hero_info, hero.hp, hero.max_hp, Some(animated_sprite(sprites::hero(hero), Target::Hero, popups, now)), false);

    let log_lines = battle.log.iter().rev().take(LOG_LINES_SHOWN).rev().map(|line| text(line).size(14).into());
    let log = container(Column::with_children(log_lines).spacing(2))
        .padding(12)
        .width(Fill)
        .height(210)
        .style(container::bordered_box);

    let controls: Element<'_, Message> = match battle.outcome {
        None => {
            let action = |label: &'a str, hint: String, msg: Option<Message>| {
                button(column![text(label).size(16), text(hint).size(11)].spacing(2))
                    .padding(10)
                    .width(Fill)
                    .on_press_maybe(msg)
            };
            let attack = battle.strike_power(hero);
            let in_reach = battle.can_attack(hero);
            let attack_hint = if !in_reach {
                "Out of reach. Advance or wait".to_string()
            } else if battle.point_blank(hero) {
                format!("~{:.0} dmg (point blank) · 95% hit · +{ATTACK_STAMINA_GAIN} stamina", attack)
            } else {
                format!("~{:.0} dmg · 95% hit · +{ATTACK_STAMINA_GAIN} stamina", attack)
            };
            let defend_hint = match battle.intent {
                _ if battle.distance > 0 => "Catch your breath",
                Intent::Light | Intent::Advance | Intent::Pounce => "Half damage, then riposte",
                Intent::Heavy => "Quarter damage, next strike x2",
                Intent::Steal => "Guard your potions, then riposte",
            };
            let defend_hint = format!("{defend_hint} · +{DEFEND_STAMINA_GAIN} stamina");
            column![
                row![
                    action("Attack", attack_hint, in_reach.then_some(Message::Act(Action::Attack))),
                    action(
                        "Power Attack",
                        format!(
                            "~{:.0} dmg · {POWER_ATTACK_ACCURACY}% hit · costs {POWER_ATTACK_COST} stamina",
                            attack * POWER_ATTACK_MULTIPLIER
                        ),
                        (in_reach && battle.can_power_attack()).then_some(Message::Act(Action::PowerAttack))
                    ),
                    action(
                        "Potion",
                        format!("{} left", battle.potions_left()),
                        battle.can_use_potion(hero).then_some(Message::Act(Action::Potion))
                    ),
                ]
                .spacing(10),
                row![
                    action("Defend", defend_hint, Some(Message::Act(Action::Defend))),
                    action("Advance", "Step closer".to_string(), battle.can_advance().then_some(Message::Act(Action::Advance))),
                    action(
                        "Retreat",
                        format!("Step back · costs {RETREAT_COST} stamina"),
                        battle.can_retreat().then_some(Message::Act(Action::Retreat))
                    ),
                ]
                .spacing(10),
                row(Supply::USABLE.map(|supply| {
                    let count = battle.pack.count(supply);
                    let hint = match supply {
                        _ if count == 0 => "None. Buy at camp".to_string(),
                        Supply::Whetstone if battle.sharpened => "Already sharpened".to_string(),
                        Supply::IronbarkTonic if battle.fortified => "Already active".to_string(),
                        Supply::StaminaDraught if battle.stamina == MAX_STAMINA => "Stamina is full".to_string(),
                        Supply::Whetstone => format!("+{:.0}% dmg rest of fight", (WHETSTONE_BONUS - 1.0) * 100.0),
                        Supply::IronbarkTonic => format!("-{:.0}% dmg taken rest of fight", (1.0 - TONIC_DAMAGE_TAKEN) * 100.0),
                        _ => "Refill stamina".to_string(),
                    };
                    let label = format!("{} ({count})", supply.name());
                    button(column![text(label).size(14), text(hint).size(11)].spacing(2))
                        .padding(8)
                        .width(Fill)
                        .style(button::secondary)
                        .on_press_maybe(battle.can_use(hero, supply).then_some(Message::Act(Action::Use(supply))))
                        .into()
                }))
                .spacing(10),
            ]
            .spacing(10)
            .into()
        }
        Some(Outcome::Won) => {
            let loot = battle.loot.iter().map(|item| item_name(item, 15).into());
            column![
                text("Victory!").size(28),
                text(format!("+{} XP · +{} gold · You found:", battle.monster.xp, battle.gold)).size(14),
                Column::with_children(loot).spacing(4).align_x(Center),
                button("Continue").padding(10).on_press(Message::Continue),
            ]
            .spacing(10)
            .align_x(Center)
            .width(Fill)
            .into()
        }
        Some(Outcome::Lost) => column![
            text("Defeated...").size(28),
            text(format!("You won {wins} battle(s) before falling.")).size(14),
            button("Start a new hero").padding(10).on_press(Message::NewGame),
        ]
        .spacing(10)
        .align_x(Center)
        .width(Fill)
        .into(),
    };

    column![
        row![space::horizontal(), monster_side],
        row![hero_panel, space::horizontal()],
        log,
        controls,
    ]
    .spacing(14)
    .into()
}

/// Name, info and HP bar, with an optional sprite beside them. The hero's sprite goes on the
/// right and the monster's on the left, so they face each other across the screen.
/// "Distance 2 · You o----o Goblin · in bow range"
fn distance_line<'a>(hero: &Hero, battle: &Battle) -> Element<'a, Message> {
    let gap = if battle.distance == 0 { "x".to_string() } else { "-".repeat(battle.distance as usize * 3) };
    let status = if battle.distance == 0 {
        "melee"
    } else if battle.can_attack(hero) {
        "in bow range"
    } else {
        "out of reach"
    };
    text(format!("Distance {} · You {gap} {} · {status}", battle.distance, battle.monster.name)).size(13).into()
}

fn combatant_panel<'a>(
    name: String,
    subtitle: String,
    hp: u32,
    max_hp: u32,
    sprite: Option<Element<'a, Message>>,
    sprite_on_left: bool,
) -> Element<'a, Message> {
    let ratio = hp as f32 / max_hp as f32;
    let bar_style: fn(&Theme) -> progress_bar::Style = if ratio > 0.5 {
        progress_bar::success
    } else if ratio > 0.2 {
        progress_bar::warning
    } else {
        progress_bar::danger
    };

    let content = column![
        text(name).size(20),
        text(subtitle).size(12),
        progress_bar(0.0..=max_hp as f32, hp as f32).girth(10).style(bar_style),
        text(format!("HP {hp}/{max_hp}")).size(14),
    ]
    .spacing(6)
    .width(Fill);

    let content: Element<'a, Message> = match sprite {
        Some(sprite) if sprite_on_left => row![sprite, content].spacing(12).align_y(Center).into(),
        Some(sprite) => row![content, sprite].spacing(12).align_y(Center).into(),
        None => content.into(),
    };
    container(content).padding(12).width(COMBATANT_WIDTH).style(container::rounded_box).into()
}

// ============================================================================
// Shared pieces
// ============================================================================

/// A battle sprite with its hit flash and floating damage numbers on top.
fn animated_sprite<'a>(sprite: Sprite, target: Target, popups: &Popups, now: Instant) -> Element<'a, Message> {
    let sprite = if popups.flashing(target, now) { sprite.tint(Color::WHITE, 0.85) } else { sprite };
    stack![sprite.view(SPRITE_SCALE), popups.view(target, now, SIZE as f32 * SPRITE_SCALE)].into()
}

const GOLD: Color = Color::from_rgb8(0xf5, 0xc5, 0x18);

fn gold_text<'a>(gold: u32, size: u32) -> Element<'a, Message> {
    text(format!("{gold} gold")).size(size).color(GOLD).into()
}

fn panel<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content).padding(14).width(Fill).style(container::rounded_box).into()
}

fn stats_line<'a>(max_hp: u32, stats: &Stats) -> Element<'a, Message> {
    text(format!(
        "HP {max_hp}   ATK {}   SPD {}   PROT {}   DODGE {}%",
        stats.attack,
        stats.speed,
        stats.protection,
        (stats.dodge * 100.0).round()
    ))
    .size(14)
    .into()
}

/// An item's name, colored by rarity, with the rarity next to it.
fn item_name<'a>(item: &Item, size: u32) -> Element<'a, Message> {
    text(format!("{} [{}]", item.name(), item.rarity().name()))
        .size(size)
        .color(rarity_color(item.rarity()))
        .into()
}

pub fn rarity_color(rarity: Rarity) -> Color {
    match rarity {
        Rarity::Common => Color::from_rgb8(0x9a, 0x9a, 0x9a),
        Rarity::Uncommon => Color::from_rgb8(0x3f, 0xb9, 0x50),
        Rarity::Rare => Color::from_rgb8(0x3b, 0x82, 0xf6),
        Rarity::Legendary => Color::from_rgb8(0xf5, 0x9e, 0x0b),
        Rarity::Mythic => Color::from_rgb8(0xa8, 0x55, 0xf7),
    }
}
