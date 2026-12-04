use iced::keyboard::{self, key::Named, Key};
use iced::time::{self, Duration, Instant};
use iced::widget::{button, column, container, progress_bar, row, scrollable, space, text, Column};
use iced::widget::{opaque, responsive, sensor, stack};
use iced::{Center, Color, Element, Fill, Subscription, Theme};

use crate::arena;
use crate::battle::{
    Action, Battle, Outcome, ATTACK_STAMINA_GAIN, BRACE_BONUS, DEFEND_STAMINA_GAIN, HEX_WEAKEN, MAX_STAMINA, POWER_ATTACK_ACCURACY,
    POWER_ATTACK_COST, POWER_ATTACK_MULTIPLIER, RETREAT_COST,
};
use crate::dialogue::Dialogue;
use crate::gear::{Item, Rarity, Slot};
use crate::hero::{Blessing, GearSpot, Gender, Hero, Stats, BLESSING_BATTLES, HP_PER_LEVEL, POISON_STEP, STRENGTH_PER_LEVEL};
use crate::monster::{self, Intent, HEART};
use crate::notices::Notices;
use crate::popups::Popups;
use crate::save::{format_playtime, Playtime, SaveData, SaveStore, SlotState, SLOT_COUNT};
use crate::shop::{sell_price, temper_price, Supply, MAX_CARRY, SALVE_PRICE, SALVE_STEPS, TONIC_DAMAGE_TAKEN, WHETSTONE_BONUS};
use crate::sprites;
use crate::stage::BattleStage;
use crate::tiles::{tiles_in_view, visible_tiles, MapView, Minimap, WorldMap};
use crate::walk::{Walk, MAX_SPRINT_ENERGY};
use crate::world::{Building, Dir, Event, World, WorldSave, Zone};

const LOG_LINES_SHOWN: usize = 7;
/// Screen pixels per sprite pixel.
const SPRITE_SCALE: f32 = 5.0;
/// How often the overworld ticks autonomous monster roaming while the hero is out on the map.
const ROAM_TICK: Duration = Duration::from_millis(50);
/// Brief breathing room (ms) after finishing a battle before nearby monsters resume moving.
const POST_BATTLE_GRACE_MS: u32 = 750;
/// Longer breathing room (ms) after fleeing a battle so the hero can reposition safely.
const POST_FLEE_GRACE_MS: u32 = 1500;

#[derive(Debug, Clone)]
pub enum Message {
    /// A direction key went down: start walking that way on the world map.
    Walk(Dir),
    /// A direction key came back up.
    StopWalking(Dir),
    /// Shift key held or released on the world map to sprint.
    Sprint(bool),
    /// Press the action button: interact with whatever the hero is facing.
    Interact,
    /// Step back out of the inn or shop.
    Leave,
    /// Look in the bag and change gear while out in the world.
    OpenBag,
    CloseBag,
    /// Show or hide the controls.
    OpenHelp,
    CloseHelp,
    /// Look at the world map.
    OpenMap,
    CloseMap,
    /// Move the waystone choice on the world map up or down.
    MapCursor(Dir),
    /// Travel to the chosen waystone.
    TravelSelected,
    Travel(Zone),
    Act(Action),
    /// After a win or escape: collect any rewards and head back out into the world.
    Continue,
    /// Space/Enter after a battle ends: continues after a win/escape, or climbs out of the Pit.
    BattleConfirm,
    Equip(usize),
    Unequip(Slot),
    /// Sell a bag item to the shop.
    Sell(usize),
    Buy(Supply),
    /// Pay the forge to temper a piece of gear one rarity higher.
    Temper(GearSpot),
    /// Buy and rub on a cooling salve in Emberhold.
    BuySalve,
    /// Step down into the Pit for the next wave.
    ArenaFight,
    /// After going down in the Pit: get hauled out, battered but alive.
    ArenaYield,
    /// Put gold in the Deepcoin Vault, or take it out. `u32::MAX` means all of it.
    Deposit(u32),
    Withdraw(u32),
    /// Close the ending screen and carry on playing.
    KeepExploring,
    /// Study the old map of Greenhollow in the Roost Library, learning the secret of its still pool.
    StudyOldMap,
    NewGame,
    /// Open the character creator to start a fresh hero in `slot`.
    OpenNewHero {
        slot: usize,
        carry_bank: u32,
    },
    /// Pick Male or Female on the character creator.
    SelectGender(Gender),
    /// Pick which save slot a brand-new adventure writes to.
    SelectNewSlot(usize),
    /// Begin playing with the chosen hero gender in the chosen slot.
    StartNewHero,
    /// Return to the title / save select screen.
    BackToTitle,
    /// Open or close the in-game pause & save menu.
    OpenMenu,
    CloseMenu,
    /// Save the current adventure to `slot`, or quick-save to the active slot.
    SaveToSlot(usize),
    QuickSave,
    /// Load the adventure stored in `slot`.
    LoadSlot(usize),
    /// Ask to confirm deleting a save slot, cancel, or confirm deletion.
    AskDeleteSlot(usize),
    CancelDeleteSlot,
    DeleteSlot(usize),
    /// The map on screen appeared or changed size.
    MapResized(iced::Size),
    /// Animation clock, only running while hit flashes, damage numbers or a step on the map are showing.
    Tick(Instant),
    /// Autonomous monster roaming clock, active while out on the map in a wild zone.
    RoamTick(Instant),
}

pub enum Screen {
    /// Start screen showing the save slots.
    Title {
        confirm_delete: Option<usize>,
    },
    /// Character creation: pick Male or Female before entering Eldmere.
    NewHero {
        slot: usize,
        gender: Gender,
        carry_bank: u32,
        can_go_back: bool,
    },
    /// Walking around the map.
    World,
    /// Pause, save, and load menu opened with Escape.
    Menu {
        confirm_delete: Option<usize>,
        status: Option<(String, bool)>,
    },
    /// Inside the inn or the shop.
    Inside(Building),
    /// Looking through the bag while out in the world.
    Bag,
    /// Looking at the world map. `travel` is true when the hero is at a waystone and can travel;
    /// `cursor` is which lit waystone is chosen.
    Map {
        travel: bool,
        cursor: usize,
    },
    /// Reading the controls. `from_menu` returns to the pause menu on close.
    Help {
        from_menu: bool,
    },
    /// A villager is talking, or the hero is looking at something. The map stays on screen.
    Talking(Dialogue),
    Battle(Box<Battle>),
    /// The Crater's Heart has fallen.
    Ending,
}

/// Warm fantasy RPG theme used across all screens.
pub fn theme(_: &Game) -> Theme {
    Theme::custom(
        "Eldmere",
        iced::theme::Palette {
            background: Color::from_rgb8(0x14, 0x11, 0x10),
            text: Color::from_rgb8(0xf3, 0xea, 0xd8),
            primary: Color::from_rgb8(0xb4, 0x7b, 0x2b),
            success: Color::from_rgb8(0x2e, 0xa0, 0x43),
            warning: Color::from_rgb8(0xd9, 0x77, 0x06),
            danger: Color::from_rgb8(0xc9, 0x3b, 0x3b),
        },
    )
}

pub struct Game {
    hero: Hero,
    wins: u32,
    world: World,
    /// Brief messages over the map about what just happened: fights won, level ups, and so on.
    notices: Notices,
    screen: Screen,
    /// Hit flashes and floating damage numbers.
    popups: Popups,
    /// Gliding between tiles on the map, and which direction keys are held.
    walk: Walk,
    /// When the game started, used to drive continuous overworld tile & weather animations.
    started_at: Instant,
    now: Instant,
    /// When autonomous roaming last ticked, so elapsed time stays smooth across pauses.
    last_roam_tick: Instant,
    /// Gold in the Deepcoin Vault. It outlives the hero: a new hero can draw on it.
    bank: u32,
    /// How long this adventure has been played, and when it was beaten. Saved with it.
    playtime: Playtime,
    /// When the playtime clock last ticked.
    last_play_tick: Instant,
    /// Waves of the Pit beaten in the current run. Leaving the Pit ends the run.
    arena_streak: u32,
    /// Where save slots live on disk, and the latest snapshot of each slot.
    saves: SaveStore,
    slots: [SlotState; SLOT_COUNT],
    /// Which save slot the active adventure is linked to.
    active_slot: usize,
}

impl Default for Game {
    fn default() -> Self {
        let now = Instant::now();
        let mut rng = rand::rng();
        let world = World::new(&mut rng);
        let saves = SaveStore::new();
        let slots = saves.load_all();
        let has_any_save = slots.iter().any(|slot| !matches!(slot, SlotState::Empty));
        let screen = if has_any_save {
            Screen::Title { confirm_delete: None }
        } else {
            Screen::NewHero { slot: 0, gender: Gender::Male, carry_bank: 0, can_go_back: false }
        };
        Game {
            hero: Hero::new(&mut rng),
            wins: 0,
            notices: Notices::default(),
            screen,
            popups: Popups::default(),
            walk: Walk::new(&world, now),
            world,
            started_at: now,
            now,
            last_roam_tick: now,
            bank: 0,
            playtime: Playtime::default(),
            last_play_tick: now,
            arena_streak: 0,
            saves,
            slots,
            active_slot: 0,
        }
    }
}

impl Game {
    pub fn update(&mut self, message: Message) {
        let was_world = matches!(self.screen, Screen::World);
        match message {
            Message::Walk(dir) => {
                if matches!(self.screen, Screen::World) {
                    if let Some(dir) = self.walk.press(dir, Instant::now()) {
                        self.take_step(dir);
                    }
                }
            }
            Message::StopWalking(dir) => self.walk.release(dir),
            Message::Sprint(held) => {
                if matches!(self.screen, Screen::World) {
                    self.walk.set_sprint(held, Instant::now());
                }
            }
            Message::Interact => match &mut self.screen {
                Screen::World => {
                    let event = self.world.interact();
                    self.handle_world_event(event);
                }
                Screen::Talking(talk) => {
                    self.now = Instant::now();
                    if !talk.advance(self.now) {
                        self.screen = Screen::World;
                    }
                }
                _ => {}
            },
            Message::Leave => {
                if matches!(self.screen, Screen::Inside(_)) {
                    if matches!(self.screen, Screen::Inside(Building::Arena)) && self.arena_streak > 0 {
                        self.notices.push(
                            format!("You leave the Pit after {} waves to the cheers of the crowd.", self.arena_streak),
                            Instant::now(),
                        );
                    }
                    self.arena_streak = 0;
                    self.screen = Screen::World;
                    self.autosave();
                }
            }
            Message::OpenBag => {
                if matches!(self.screen, Screen::World) {
                    self.screen = Screen::Bag;
                }
            }
            Message::CloseBag => {
                if matches!(self.screen, Screen::Bag) {
                    self.screen = Screen::World;
                    self.autosave();
                }
            }
            Message::OpenHelp => match self.screen {
                Screen::World => self.screen = Screen::Help { from_menu: false },
                Screen::Menu { .. } => self.screen = Screen::Help { from_menu: true },
                _ => {}
            },
            Message::CloseHelp => {
                if let Screen::Help { from_menu } = self.screen {
                    self.screen = if from_menu {
                        self.refresh_slots();
                        Screen::Menu { confirm_delete: None, status: None }
                    } else {
                        Screen::World
                    };
                }
            }
            Message::OpenMap => {
                if matches!(self.screen, Screen::World) {
                    self.open_map();
                }
            }
            Message::CloseMap => {
                if matches!(self.screen, Screen::Map { .. }) {
                    self.screen = Screen::World;
                }
            }
            Message::MapCursor(dir) => {
                if let Screen::Map { travel: true, cursor } = &mut self.screen {
                    let count = self.world.lit_waystones().len();
                    *cursor = match dir {
                        Dir::Up | Dir::Left => (*cursor + count - 1) % count,
                        Dir::Down | Dir::Right => (*cursor + 1) % count,
                    };
                }
            }
            Message::TravelSelected => {
                if let Screen::Map { travel: true, cursor } = self.screen {
                    if let Some(&zone) = self.world.lit_waystones().get(cursor) {
                        self.update(Message::Travel(zone));
                    }
                }
            }
            Message::Travel(zone) => {
                if !matches!(self.screen, Screen::Map { travel: true, .. }) {
                    return;
                }
                if zone == self.world.zone {
                    self.screen = Screen::World;
                } else if self.world.travel(zone, &mut rand::rng()) {
                    let now = Instant::now();
                    self.walk.snap(&self.world, now);
                    self.last_roam_tick = now;
                    self.notices.push(format!("The waystone's light folds around you, and you step out in {}.", zone.name()), now);
                    self.screen = Screen::World;
                    self.autosave();
                }
            }
            Message::Act(action) => {
                if let Screen::Battle(battle) = &mut self.screen {
                    let prev_distance = battle.distance;
                    battle.take_turn(&mut self.hero, action);
                    self.now = Instant::now();
                    let ended = matches!(battle.outcome, Some(Outcome::Won | Outcome::Lost));
                    self.popups.on_turn(&battle.hits, prev_distance, battle.distance, ended, self.now);
                }
            }
            Message::BattleConfirm => {
                let outcome = match &self.screen {
                    Screen::Battle(battle) => (battle.outcome, battle.arena.is_some()),
                    _ => return,
                };
                match outcome {
                    (Some(Outcome::Won | Outcome::Fled), _) => self.update(Message::Continue),
                    (Some(Outcome::Lost), true) => self.update(Message::ArenaYield),
                    _ => {}
                }
            }
            Message::Continue => {
                if let Screen::Battle(battle) = &mut self.screen {
                    match battle.outcome {
                        Some(Outcome::Won) => {
                            let arena_wave = battle.arena;
                            let (boss_zone, boss_name) = (battle.boss, battle.monster.name.clone());
                            let found = std::mem::take(&mut battle.loot);
                            let names: Vec<String> = found.iter().map(|item| item.name().to_string()).collect();
                            let found_line = if names.is_empty() { String::new() } else { format!(" Found {}.", names.join(" and ")) };
                            self.notices.push(
                                format!(
                                    "Defeated the {}: +{} XP, +{} gold.{found_line}",
                                    battle.monster.name, battle.monster.xp, battle.gold
                                ),
                                Instant::now(),
                            );
                            self.hero.bag.extend(found);
                            if self.hero.record_defeat(&battle.monster) {
                                self.notices.push(format!("New bestiary entry: {}.", battle.monster.name), Instant::now());
                            }
                            for level in self.hero.gain_xp(battle.monster.xp) {
                                self.notices.push(
                                    format!("Level up! You reached level {level} (+{HP_PER_LEVEL} max HP, +{STRENGTH_PER_LEVEL} ATK)."),
                                    Instant::now(),
                                );
                            }
                            self.hero.gold += battle.gold;
                            self.hero.pack = std::mem::take(&mut battle.pack); // unused supplies come along
                            self.hero.tick_blessing();
                            self.wins += 1;
                            self.popups.clear();
                            match (arena_wave, boss_zone) {
                                (Some(wave), _) => self.arena_won(wave),
                                (None, Some(zone)) => {
                                    self.boss_won(zone, &boss_name);
                                    if matches!(self.screen, Screen::World) {
                                        let now = Instant::now();
                                        self.world.pause_roamers(POST_BATTLE_GRACE_MS);
                                        self.walk.snap(&self.world, now);
                                    }
                                }
                                (None, None) => {
                                    let now = Instant::now();
                                    self.world.pause_roamers(POST_BATTLE_GRACE_MS);
                                    self.walk.snap(&self.world, now);
                                    self.screen = Screen::World;
                                }
                            }
                            self.autosave();
                        }
                        Some(Outcome::Fled) => {
                            let now = Instant::now();
                            let name = battle.monster.name.clone();
                            self.hero.pack = std::mem::take(&mut battle.pack); // unused supplies come along
                            self.hero.tick_blessing();
                            self.popups.clear();
                            self.world.calm_roamers(POST_FLEE_GRACE_MS);
                            self.walk.snap(&self.world, now);
                            self.notices.push(format!("You escaped from the {name}."), now);
                            self.screen = Screen::World;
                            self.autosave();
                        }
                        _ => {}
                    }
                }
            }
            Message::Equip(index) => self.hero.equip_from_bag(index),
            Message::Unequip(slot) => self.hero.unequip(slot),
            Message::Sell(index) => {
                self.hero.sell_from_bag(index);
            }
            Message::Buy(supply) => self.hero.buy(supply),
            Message::Temper(spot) => {
                self.hero.temper(spot);
            }
            Message::BuySalve => self.hero.buy_salve(),
            Message::ArenaFight => {
                if matches!(self.screen, Screen::Inside(Building::Arena)) {
                    let wave = self.arena_streak + 1;
                    let monster = arena::contender(wave, &mut rand::rng());
                    let opener = format!("Wave {wave}! The crowd roars as a {} steps into the Pit.", monster.name);
                    let pack = std::mem::take(&mut self.hero.pack);
                    let mut battle = Battle::new(&self.hero, monster, pack);
                    battle.arena = Some(wave);
                    battle.log.insert(0, opener);
                    self.now = Instant::now();
                    self.popups.start_battle(battle.distance, self.now);
                    self.screen = Screen::Battle(Box::new(battle));
                }
            }
            Message::ArenaYield => {
                if let Screen::Battle(battle) = &mut self.screen {
                    if battle.outcome == Some(Outcome::Lost) && battle.arena.is_some() {
                        // Nobody dies in the Pit: the hero is hauled out with 1 HP, and the run is over.
                        self.hero.hp = 1;
                        self.hero.pack = std::mem::take(&mut battle.pack);
                        self.notices.push(
                            format!("You yield, and the crowd cheers you anyway. You beat {} waves this run.", self.arena_streak),
                            Instant::now(),
                        );
                        self.arena_streak = 0;
                        self.popups.clear();
                        self.screen = Screen::Inside(Building::Arena);
                        self.autosave();
                    }
                }
            }
            Message::StudyOldMap => {
                if matches!(self.screen, Screen::Inside(Building::Library)) && self.world.find_mirrormere() {
                    self.notices.push(
                        "The old map shows Greenhollow's pond, with a note in tiny writing: \"The still water is a door. Walk in.\"",
                        Instant::now(),
                    );
                    self.autosave();
                }
            }
            Message::KeepExploring => {
                if matches!(self.screen, Screen::Ending) {
                    self.screen = Screen::World;
                }
            }
            Message::Deposit(amount) => {
                let amount = amount.min(self.hero.gold);
                self.hero.gold -= amount;
                self.bank += amount;
            }
            Message::Withdraw(amount) => {
                let amount = amount.min(self.bank);
                self.bank -= amount;
                self.hero.gold += amount;
            }
            Message::NewGame => {
                self.popups.clear();
                self.arena_streak = 0;
                self.refresh_slots();
                self.screen =
                    Screen::NewHero { slot: self.active_slot, gender: self.hero.gender, carry_bank: self.bank, can_go_back: true };
            }
            Message::OpenNewHero { slot, carry_bank } => {
                self.screen = Screen::NewHero { slot: slot.min(SLOT_COUNT - 1), gender: Gender::Male, carry_bank, can_go_back: true };
            }
            Message::SelectGender(gender) => {
                if let Screen::NewHero { gender: chosen, .. } = &mut self.screen {
                    *chosen = gender;
                }
            }
            Message::SelectNewSlot(slot) => {
                if let Screen::NewHero { slot: chosen, .. } = &mut self.screen {
                    *chosen = slot.min(SLOT_COUNT - 1);
                }
            }
            Message::StartNewHero => {
                if let Screen::NewHero { slot, gender, carry_bank, .. } = self.screen {
                    self.begin_new_adventure(slot, gender, carry_bank);
                }
            }
            Message::BackToTitle => {
                if matches!(self.screen, Screen::NewHero { can_go_back: false, .. }) {
                    return;
                }
                if matches!(self.screen, Screen::Menu { .. }) {
                    self.autosave();
                }
                self.popups.clear();
                self.arena_streak = 0;
                self.refresh_slots();
                self.screen = Screen::Title { confirm_delete: None };
            }
            Message::OpenMenu => {
                if matches!(self.screen, Screen::World) {
                    self.refresh_slots();
                    self.screen = Screen::Menu { confirm_delete: None, status: None };
                }
            }
            Message::CloseMenu => {
                if matches!(self.screen, Screen::Menu { .. }) {
                    self.screen = Screen::World;
                }
            }
            Message::SaveToSlot(slot) => {
                let result = self.save_to(slot);
                if let Screen::Menu { confirm_delete, status } = &mut self.screen {
                    *confirm_delete = None;
                    *status = Some(match result {
                        Ok(()) => (format!("Saved to Slot {}.", slot + 1), false),
                        Err(err) => (err, true),
                    });
                }
            }
            Message::QuickSave => {
                if matches!(self.screen, Screen::World) {
                    let slot = self.active_slot;
                    match self.save_to(slot) {
                        Ok(()) => self.notices.push(format!("Game saved to Slot {}.", slot + 1), Instant::now()),
                        Err(err) => self.notices.push(format!("Save failed: {err}"), Instant::now()),
                    }
                }
            }
            Message::LoadSlot(slot) => {
                self.load_from(slot);
            }
            Message::AskDeleteSlot(slot) => match &mut self.screen {
                Screen::Title { confirm_delete } | Screen::Menu { confirm_delete, .. } => {
                    *confirm_delete = Some(slot);
                }
                _ => {}
            },
            Message::CancelDeleteSlot => match &mut self.screen {
                Screen::Title { confirm_delete } | Screen::Menu { confirm_delete, .. } => {
                    *confirm_delete = None;
                }
                _ => {}
            },
            Message::DeleteSlot(slot) => {
                let res = self.saves.delete(slot);
                self.refresh_slots();
                match &mut self.screen {
                    Screen::Title { confirm_delete } => *confirm_delete = None,
                    Screen::Menu { confirm_delete, status } => {
                        *confirm_delete = None;
                        *status = Some(match res {
                            Ok(()) => (format!("Deleted Slot {}.", slot + 1), false),
                            Err(err) => (err, true),
                        });
                    }
                    _ => {}
                }
            }
            Message::MapResized(size) => self.world.set_view(tiles_in_view(size)),
            Message::Tick(now) => {
                // Only time spent in an adventure counts: not the title screen, character creation, or the pause menu.
                if !matches!(self.screen, Screen::Title { .. } | Screen::NewHero { .. } | Screen::Menu { .. }) {
                    self.playtime.add(now.saturating_duration_since(self.last_play_tick));
                }
                self.last_play_tick = now;
                self.now = now;
                self.popups.tick(now);
                if matches!(self.screen, Screen::World) {
                    if let Some(dir) = self.walk.next_step(now) {
                        self.take_step(dir);
                    }
                }
            }
            Message::RoamTick(now) => {
                if matches!(self.screen, Screen::World) {
                    self.now = now;
                    let elapsed_ms = now.saturating_duration_since(self.last_roam_tick).min(Duration::from_millis(200)).as_millis() as u32;
                    self.last_roam_tick = now;
                    let sprinting = self.walk.is_sprinting(now);
                    let event = self.world.tick_roamers(elapsed_ms, self.hero.level, sprinting, &mut rand::rng());
                    self.walk.sync_roamers(&self.world, now);
                    if let Some(event) = event {
                        self.handle_world_event(event);
                    }
                }
            }
        }
        // Once something else is on screen, key releases stop arriving, so don't keep walking afterwards.
        if !matches!(self.screen, Screen::World) {
            self.walk.let_go();
        } else if !was_world {
            self.last_roam_tick = Instant::now();
        }
    }

    /// Takes one step on the map and starts gliding there.
    fn take_step(&mut self, dir: Dir) {
        self.now = Instant::now();
        let (zone, hero) = (self.world.zone, self.world.hero);
        let event = self.world.step(dir, &mut rand::rng());
        if (self.world.zone, self.world.hero) != (zone, hero) {
            if self.world.scorching() {
                self.hero.scorch();
            }
            let was_poisoned = self.hero.poison > 0;
            self.hero.poison_tick(POISON_STEP);
            if was_poisoned && self.hero.poison == 0 {
                self.notices.push("The poison has worn off.", Instant::now());
            }
        }
        self.walk.start_hero(hero, self.world.zone != zone, &self.world, self.now);
        self.handle_world_event(event);
    }

    /// Reacts to whatever happened out on the map.
    fn handle_world_event(&mut self, event: Event) {
        match event {
            Event::Blocked | Event::Moved => {}
            Event::Mirage => self.notices.push("The waystone ahead wavers and melts into the heat haze. It was a mirage!", Instant::now()),
            Event::Plate => self.notices.push(
                if self.world.gates_swapped() {
                    "Clunk! The plate sinks underfoot, and all across the works, gates grind open and shut."
                } else {
                    "Clunk! The plate sinks underfoot, and every gate grinds back the way it was built."
                },
                Instant::now(),
            ),
            Event::Gust(dir) => self.notices.push(format!("A gust {} shoves you a step {}!", wind_from(dir), compass(dir)), Instant::now()),
            Event::Talk { speaker, line } => {
                self.now = Instant::now();
                self.screen = Screen::Talking(Dialogue::new(speaker, line, self.now));
            }
            Event::Arrived(zone) => {
                let line = match zone {
                    Zone::Bramblewick => "You're back in Bramblewick.".to_string(),
                    Zone::Croakwater => "You reach Croakwater, a town of stilt-houses above the bog. Frogs peer at you from every porch.".to_string(),
                    Zone::Quillhaven => "You pass through the gate of Quillhaven. Chimney smoke curls over the palisade, and a porcupine salutes you.".to_string(),
                    Zone::Saltmarrow => "You walk into Saltmarrow. Gulls wheel over the harbor, and the air smells of salt and tar.".to_string(),
                    Zone::Highroost => "You climb onto the summit of Highroost. Wings beat overhead, and the clouds are below you.".to_string(),
                    Zone::Mirrormere => "You rise out of a still pool onto the moonlit shore of Mirrormere. It's night here, whatever the hour. Danger: dire.".to_string(),
                    Zone::GlowcapHollow => "You drop into Glowcap Hollow. It's pitch dark beyond your own light, and only the glowcaps shine. Danger: high.".to_string(),
                    Zone::Emberhold => "You cross into Emberhold. Lava glows between the basalt walls, and the lizardfolk barely look up from their work.".to_string(),
                    _ => format!("You enter {}. {}.", zone.name(), zone.danger_label()),
                };
                self.notices.push(line, Instant::now());
                if let Some(boss) = self.world.boss_here().filter(|boss| !boss.is_heart()) {
                    self.notices.push(format!("The {} guards this place.", boss.name), Instant::now());
                }
                self.autosave();
            }
            Event::Waystone { newly_lit } => {
                if newly_lit {
                    self.notices.push(
                        "You touch the waystone and its runes flare blue. From any lit waystone, you can now travel here.".to_string(),
                        Instant::now(),
                    );
                    self.autosave();
                }
                self.open_map();
            }
            Event::Enter(building) => {
                if building == Building::Inn {
                    self.hero.rest();
                    self.autosave();
                }
                self.screen = Screen::Inside(building);
            }
            Event::Encounter { monster, ambush, surprised, boss } => {
                let opener = if boss {
                    format!("The {} rises to meet you!", monster.name)
                } else if monster.elite && ambush {
                    format!("A shimmering {} ambushes you!", monster.name)
                } else if monster.elite && surprised {
                    format!("You catch a shimmering {} off guard!", monster.name)
                } else if monster.elite {
                    format!("A shimmering {} steps forward to fight!", monster.name)
                } else if ambush {
                    format!("The {} ambushes you!", monster.name)
                } else if surprised {
                    format!("You catch the {} off guard!", monster.name)
                } else {
                    format!("You charge at the {}!", monster.name)
                };
                let pack = std::mem::take(&mut self.hero.pack);
                let mut battle = Battle::new(&self.hero, monster, pack);
                if ambush {
                    battle.start_ambushed();
                } else if surprised {
                    battle.start_surprised();
                }
                battle.boss = boss.then_some(self.world.zone);
                battle.log.insert(0, opener);
                self.now = Instant::now();
                self.popups.start_battle(battle.distance, self.now);
                self.screen = Screen::Battle(Box::new(battle));
            }
            Event::OpenChest { item, gold, supply } => {
                let now = Instant::now();
                let item_label = format!("{} [{}]", item.name(), item.rarity().name());
                self.hero.bag.push(item);
                self.hero.gold += gold;
                let extra = if self.hero.pack.has_room_for(supply) {
                    self.hero.pack.add(supply);
                    format!(" and a {}", supply.name())
                } else {
                    String::new()
                };
                self.notices.push(format!("Treasure chest! Found {item_label}, +{gold} gold{extra}."), now);
                self.autosave();
            }
            Event::UseShrine(blessing) => {
                let now = Instant::now();
                self.hero.grant_blessing(blessing);
                self.notices.push(format!("{}! {} ({BLESSING_BATTLES} battles).", blessing.name(), blessing.description()), now);
                self.autosave();
            }
        }
    }

    /// After beating a zone's boss: mark it beaten, and see whether that opens the crater, or ends the game.
    fn boss_won(&mut self, zone: Zone, name: &str) {
        let opened = self.world.defeat_boss(zone);
        if zone == Zone::StarfallCrater {
            self.playtime.clear();
            self.screen = Screen::Ending;
            return;
        }
        let left = self.world.bosses_left();
        self.notices.push(
            match left {
                0 => format!("The {name} falls! That was the last of them."),
                1 => format!("The {name} falls! One mini boss remains."),
                _ => format!("The {name} falls! {left} mini bosses remain."),
            },
            Instant::now(),
        );
        if opened {
            self.notices.push(
                "Far away, a waystone you've never touched wakes in a blaze of starlight. Starfall Crater is open to travel.",
                Instant::now(),
            );
        }
        self.screen = Screen::World;
    }

    /// After winning a wave of the Pit: pay the purse, count the wave, and head back to the Pit's edge.
    fn arena_won(&mut self, wave: u32) {
        let purse = arena::prize(wave);
        self.hero.gold += purse;
        self.arena_streak = wave;
        self.notices.push(format!("Wave {wave} beaten! The Pit pays a purse of {purse} gold."), Instant::now());
        if wave > self.hero.arena_best {
            let before = arena::title(self.hero.arena_best);
            self.hero.arena_best = wave;
            if let Some(title) = arena::title(wave).filter(|&title| Some(title) != before) {
                self.notices.push(format!("The crowd chants your new name: {title}!"), Instant::now());
            }
        }
        self.screen = Screen::Inside(Building::Arena);
    }

    /// Shows the world map, ready to travel if the hero is at a waystone.
    fn open_map(&mut self) {
        let travel = self.world.at_waystone();
        let cursor = self.world.lit_waystones().iter().position(|&zone| zone == self.world.zone).unwrap_or(0);
        self.screen = Screen::Map { travel, cursor };
    }

    /// Starts a fresh hero of `gender` in `slot`, carrying over `carry_bank` gold in the vault.
    fn begin_new_adventure(&mut self, slot: usize, gender: Gender, carry_bank: u32) {
        let view = self.world.view();
        let now = Instant::now();
        let mut rng = rand::rng();
        let mut world = World::new(&mut rng);
        world.set_view(view);
        self.hero = Hero::with_gender(gender, &mut rng);
        self.wins = 0;
        self.bank = carry_bank;
        self.playtime = Playtime::default();
        self.last_play_tick = now;
        self.arena_streak = 0;
        self.popups.clear();
        self.walk = Walk::new(&world, now);
        self.world = world;
        self.now = now;
        self.last_roam_tick = now;
        self.active_slot = slot;
        self.notices = Notices::default();
        self.notices.push("You stumble through an old stone arch and land on cobbles. The air smells of woodsmoke and pine.", now);
        self.notices.push("This is Bramblewick, in the land of Eldmere, and the beasts here can talk. Someone should explain.", now);
        self.notices.push("Press H for controls, or Esc to open the save menu.", now);
        if carry_bank > 0 {
            self.notices.push(format!("{carry_bank} gold waits for you in the Deepcoin Vault, deep in Burrowdeep."), now);
        }
        self.screen = Screen::World;
        self.autosave();
    }

    fn refresh_slots(&mut self) {
        self.slots = self.saves.load_all();
    }

    fn save_to(&mut self, slot: usize) -> Result<(), String> {
        let data = SaveData::capture(&self.hero, self.wins, self.bank, self.playtime, &self.world);
        self.saves.save(slot, &data)?;
        self.active_slot = slot;
        self.slots[slot] = SlotState::Occupied(Box::new(data));
        Ok(())
    }

    fn autosave(&mut self) {
        if let Err(err) = self.save_to(self.active_slot) {
            self.notices.push(format!("Autosave failed: {err}"), Instant::now());
        }
    }

    fn load_from(&mut self, slot: usize) {
        let state = self.saves.load(slot);
        let SlotState::Occupied(data) = state else {
            self.refresh_slots();
            return;
        };
        let view = self.world.view();
        let now = Instant::now();
        let mut rng = rand::rng();
        let mut world = World::from_save(&data.world, &mut rng);
        world.set_view(view);
        self.hero = data.hero.clone();
        self.wins = data.wins;
        self.bank = data.bank;
        self.playtime = data.playtime();
        self.last_play_tick = now;
        self.arena_streak = 0;
        self.popups.clear();
        self.walk = Walk::new(&world, now);
        self.world = world;
        self.now = now;
        self.last_roam_tick = now;
        self.active_slot = slot;
        self.slots[slot] = SlotState::Occupied(data);
        self.notices = Notices::default();
        self.notices.push(format!("Loaded Slot {} ({}).", slot + 1, self.world.place_name()), now);
        self.screen = Screen::World;
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let now = Instant::now();
        let walking = matches!(self.screen, Screen::World) && self.walk.busy(now);
        let in_battle = matches!(self.screen, Screen::Battle(_));
        let typing = matches!(&self.screen, Screen::Talking(talk) if !talk.typed(now));
        let fading = !in_battle && !matches!(self.screen, Screen::Title { .. } | Screen::NewHero { .. }) && self.notices.active(now);
        let animation = if in_battle || self.popups.is_active() || walking || typing || fading {
            // About 60 frames a second while actively animating.
            time::every(Duration::from_millis(16)).map(Message::Tick)
        } else {
            // Smooth 30fps ambient overworld clock for rippling water, lava, weather, glows & breathing.
            time::every(Duration::from_millis(33)).map(Message::Tick)
        };
        let roaming = if matches!(self.screen, Screen::World) && self.world.zone.population() > 0 {
            time::every(ROAM_TICK).map(Message::RoamTick)
        } else {
            Subscription::none()
        };
        let movement = match self.screen {
            Screen::World => keyboard::listen().filter_map(movement_key),
            Screen::NewHero { .. } => keyboard::listen().filter_map(new_hero_key),
            Screen::Menu { .. } => keyboard::listen().filter_map(menu_key),
            Screen::Map { .. } => keyboard::listen().filter_map(map_key),
            Screen::Bag => keyboard::listen().filter_map(bag_key),
            Screen::Help { .. } => keyboard::listen().filter_map(help_key),
            Screen::Inside(_) => keyboard::listen().filter_map(building_key),
            Screen::Talking(_) => keyboard::listen().filter_map(talk_key),
            Screen::Battle(_) => keyboard::listen().filter_map(battle_key),
            _ => Subscription::none(),
        };
        Subscription::batch([animation, roaming, movement])
    }

    pub fn view(&self) -> Element<'_, Message> {
        // Menus opened from the world (the bag, the inn, the shop, the world map) float over it rather than replacing it.
        let menu = match &self.screen {
            Screen::Title { confirm_delete } => Some((title_view(&self.slots, *confirm_delete), MENU_WIDTH)),
            Screen::NewHero { slot, gender, carry_bank, can_go_back } => {
                Some((new_hero_view(*slot, *gender, *carry_bank, *can_go_back, &self.slots), MENU_WIDTH))
            }
            Screen::Menu { confirm_delete, status } => Some((
                pause_menu_view(&self.hero, self.world.zone, self.active_slot, &self.slots, *confirm_delete, status.as_ref()),
                MENU_WIDTH,
            )),
            Screen::Bag => Some((bag_view(&self.hero, self.wins), MENU_WIDTH)),
            Screen::Help { .. } => Some((help_view(), MENU_WIDTH)),
            Screen::Inside(Building::Inn) => Some((inn_view(self.world.zone, &self.hero, self.wins), MENU_WIDTH)),
            Screen::Inside(Building::Shop) => Some((shop_view(self.world.zone, &self.hero), MENU_WIDTH)),
            Screen::Inside(Building::Forge) => Some((forge_view(self.world.zone, &self.hero), MENU_WIDTH)),
            Screen::Inside(Building::Arena) => Some((arena_view(self.world.zone, &self.hero, self.arena_streak), MENU_WIDTH)),
            Screen::Inside(Building::Bank) => Some((bank_view(self.world.zone, &self.hero, self.bank), MENU_WIDTH)),
            Screen::Inside(Building::Library) => {
                Some((library_view(self.world.zone, &self.hero, self.world.mirrormere_found()), MENU_WIDTH))
            }
            Screen::Ending => Some((ending_view(&self.hero, self.wins, self.bank, self.playtime), MENU_WIDTH)),
            Screen::Map { travel, cursor } => Some((map_view(&self.world, *travel, *cursor), MAP_MENU_WIDTH)),
            _ => None,
        };
        let show_hud = !matches!(self.screen, Screen::Title { .. } | Screen::NewHero { .. });
        let content = match &self.screen {
            Screen::Battle(battle) => battle_view(self, battle),
            Screen::Talking(talk) => world_view(self, Some(talk), true),
            _ => world_view(self, None, show_hud),
        };
        // The world map runs right to the edges of the window; other screens get a margin.
        let padding = if matches!(self.screen, Screen::Battle(_)) { 20 } else { 0 };
        let page = container(content)
            .padding(padding)
            .width(Fill)
            .height(Fill)
            .style(|_| container::Style { background: Some(Color::from_rgb8(0x12, 0x0f, 0x11).into()), ..container::Style::default() });
        match menu {
            Some((menu, max_width)) => stack![page, overlay(menu, max_width)].into(),
            None => page.into(),
        }
    }
}

// ============================================================================
// World
// ============================================================================

/// Arrow keys and WASD walk around the map; hold Shift to sprint; space is the action button; M shows the world map; I opens the bag.
/// Holding a direction keeps walking that way.
fn movement_key(event: keyboard::Event) -> Option<Message> {
    match event {
        keyboard::Event::ModifiersChanged(modifiers) => Some(Message::Sprint(modifiers.shift())),
        keyboard::Event::KeyReleased { key, .. } => match key.as_ref() {
            Key::Named(Named::Shift) => Some(Message::Sprint(false)),
            _ => direction(&key).map(Message::StopWalking),
        },
        // Held keys are tracked by press and release, so the operating system's key repeat isn't needed.
        keyboard::Event::KeyPressed { repeat: true, .. } => None,
        keyboard::Event::KeyPressed { key, .. } => match key.as_ref() {
            Key::Named(Named::Shift) => Some(Message::Sprint(true)),
            Key::Named(Named::Space) => Some(Message::Interact),
            Key::Named(Named::Escape) => Some(Message::OpenMenu),
            Key::Named(Named::F5) => Some(Message::QuickSave),
            Key::Character("m" | "M") => Some(Message::OpenMap),
            Key::Character("i" | "I") => Some(Message::OpenBag),
            Key::Character("h" | "H" | "?") => Some(Message::OpenHelp),
            _ => direction(&key).map(Message::Walk),
        },
    }
}

/// Arrow keys and WASD.
fn direction(key: &Key) -> Option<Dir> {
    match key.as_ref() {
        Key::Named(Named::ArrowUp) | Key::Character("w" | "W") => Some(Dir::Up),
        Key::Named(Named::ArrowDown) | Key::Character("s" | "S") => Some(Dir::Down),
        Key::Named(Named::ArrowLeft) | Key::Character("a" | "A") => Some(Dir::Left),
        Key::Named(Named::ArrowRight) | Key::Character("d" | "D") => Some(Dir::Right),
        _ => None,
    }
}

/// On the world map: M or Escape closes it; up and down choose a waystone; space or enter travels.
fn map_key(event: keyboard::Event) -> Option<Message> {
    let keyboard::Event::KeyPressed { key, .. } = event else {
        return None;
    };
    match key.as_ref() {
        Key::Character("m" | "M") | Key::Named(Named::Escape) => Some(Message::CloseMap),
        Key::Named(Named::ArrowUp) | Key::Character("w" | "W") => Some(Message::MapCursor(Dir::Up)),
        Key::Named(Named::ArrowDown) | Key::Character("s" | "S") => Some(Message::MapCursor(Dir::Down)),
        Key::Named(Named::Space | Named::Enter) => Some(Message::TravelSelected),
        _ => None,
    }
}

/// On the help screen: H or Escape closes it.
fn help_key(event: keyboard::Event) -> Option<Message> {
    let keyboard::Event::KeyPressed { key, .. } = event else {
        return None;
    };
    match key.as_ref() {
        Key::Character("h" | "H" | "?") | Key::Named(Named::Escape) => Some(Message::CloseHelp),
        _ => None,
    }
}

/// In the bag: I or Escape closes it.
fn bag_key(event: keyboard::Event) -> Option<Message> {
    let keyboard::Event::KeyPressed { key, .. } = event else {
        return None;
    };
    match key.as_ref() {
        Key::Character("i" | "I") | Key::Named(Named::Escape) => Some(Message::CloseBag),
        _ => None,
    }
}

/// While someone's talking: space or enter finishes the page, turns to the next one, or closes the box.
fn talk_key(event: keyboard::Event) -> Option<Message> {
    let keyboard::Event::KeyPressed { key, repeat: false, .. } = event else {
        return None;
    };
    matches!(key.as_ref(), Key::Named(Named::Space | Named::Enter)).then_some(Message::Interact)
}

/// On the hero creation screen: left/right switches Male or Female, enter/space begins, Esc goes back.
fn new_hero_key(event: keyboard::Event) -> Option<Message> {
    let keyboard::Event::KeyPressed { key, repeat: false, .. } = event else {
        return None;
    };
    match key.as_ref() {
        Key::Named(Named::ArrowLeft) | Key::Character("a" | "A") => Some(Message::SelectGender(Gender::Male)),
        Key::Named(Named::ArrowRight) | Key::Character("d" | "D") => Some(Message::SelectGender(Gender::Female)),
        Key::Named(Named::Enter | Named::Space) => Some(Message::StartNewHero),
        Key::Named(Named::Escape) => Some(Message::BackToTitle),
        _ => None,
    }
}

/// In the pause & save menu: Escape resumes the game.
fn menu_key(event: keyboard::Event) -> Option<Message> {
    let keyboard::Event::KeyPressed { key, .. } = event else {
        return None;
    };
    matches!(key.as_ref(), Key::Named(Named::Escape)).then_some(Message::CloseMenu)
}

/// Inside the inn or shop: Escape steps back out.
fn building_key(event: keyboard::Event) -> Option<Message> {
    let keyboard::Event::KeyPressed { key, .. } = event else {
        return None;
    };
    matches!(key.as_ref(), Key::Named(Named::Escape)).then_some(Message::Leave)
}

/// In battle: Q/W/E/R/T/Y trigger combat actions, 1-5 trigger potions and supplies,
/// and Space/Enter continues once the fight is over.
fn battle_key(event: keyboard::Event) -> Option<Message> {
    let keyboard::Event::KeyPressed { key, repeat: false, .. } = event else {
        return None;
    };
    match key.as_ref() {
        Key::Character("q" | "Q") => Some(Message::Act(Action::Attack)),
        Key::Character("w" | "W") => Some(Message::Act(Action::PowerAttack)),
        Key::Character("e" | "E") => Some(Message::Act(Action::Defend)),
        Key::Character("r" | "R") => Some(Message::Act(Action::Advance)),
        Key::Character("t" | "T") => Some(Message::Act(Action::Retreat)),
        Key::Character("y" | "Y") => Some(Message::Act(Action::Flee)),
        Key::Character("1") => Some(Message::Act(Action::Potion)),
        Key::Character("2") => Some(Message::Act(Action::Use(Supply::Whetstone))),
        Key::Character("3") => Some(Message::Act(Action::Use(Supply::IronbarkTonic))),
        Key::Character("4") => Some(Message::Act(Action::Use(Supply::StaminaDraught))),
        Key::Character("5") => Some(Message::Act(Action::Use(Supply::Antidote))),
        Key::Named(Named::Space | Named::Enter) => Some(Message::BattleConfirm),
        _ => None,
    }
}

/// Floats a menu over the world: the map dims behind a see-through card, and clicks don't reach it.
/// How wide the menu cards get. The world map scales to fill its card, so it gets a wider one.
const MENU_WIDTH: f32 = 760.0;
const MAP_MENU_WIDTH: f32 = 1100.0;

fn overlay<'a>(menu: Element<'a, Message>, max_width: f32) -> Element<'a, Message> {
    let card = container(menu).padding(22).max_width(max_width).height(Fill).style(|_| container::Style {
        background: Some(Color { a: 0.92, ..Color::from_rgb8(0x1a, 0x16, 0x14) }.into()),
        text_color: Some(Color::from_rgb8(0xf3, 0xea, 0xd8)),
        border: iced::Border { color: Color::from_rgb8(0x8c, 0x6f, 0x47), width: 2.0, radius: 10.0.into() },
        ..container::Style::default()
    });
    let scrim = container(card)
        .padding(40)
        .width(Fill)
        .height(Fill)
        .center_x(Fill)
        .style(|_| container::Style { background: Some(Color { a: 0.45, ..Color::BLACK }.into()), ..container::Style::default() });
    opaque(scrim)
}

/// The map with the HUD over it (place, vitals, minimap, notices), or with a villager's speech box
/// when `talk` is set. Without `show_hud`, just the map, as behind the title screen.
fn world_view<'a>(game: &'a Game, talk: Option<&'a Dialogue>, show_hud: bool) -> Element<'a, Message> {
    let (hero, world, notices, walk, now) = (&game.hero, &game.world, &game.notices, &game.walk, game.now);
    let elapsed = now.saturating_duration_since(game.started_at).as_secs_f32();
    if !show_hud {
        let map = MapView::gliding(
            world,
            sprites::hero_facing(hero, world.facing),
            walk.hero(world, now),
            false,
            walk.roamers(world, now),
            elapsed,
        )
        .view();
        return sensor(map).on_show(Message::MapResized).on_resize(Message::MapResized).into();
    }
    let danger: Element<'_, Message> = match world.wilds() {
        Some(zone) => {
            let color = match zone.danger() {
                0 => Color::from_rgb8(0x3f, 0xb9, 0x50),
                1..=3 => Color::from_rgb8(0xf5, 0xc5, 0x18),
                4..=6 => Color::from_rgb8(0xf9, 0x73, 0x16),
                _ => Color::from_rgb8(0xef, 0x44, 0x44),
            };
            text(zone.danger_label()).size(14).color(color).into()
        }
        None => text("Safe").size(14).color(Color::from_rgb8(0x9a, 0x9a, 0x9a)).into(),
    };
    let ratio = hero.hp as f32 / hero.max_hp as f32;
    let hp_color = hp_bar_color(ratio);
    let mut place = column![text(world.place_name()).size(22).color(Color::WHITE), danger].spacing(2);
    if world.mired() {
        place =
            place.push(text("Wading through bog: slow going while monsters close in").size(12).color(Color::from_rgb8(0xc0, 0x8a, 0x4a)));
    }
    if world.scorching() {
        place = place
            .push(text("Scorching ash: every step burns you. The cinder road is cool.").size(12).color(Color::from_rgb8(0xf9, 0x73, 0x16)));
    }
    if world.on_mirror() {
        place = place.push(
            text("Mirror glass: left and right are swapped while you stand on it.").size(12).color(Color::from_rgb8(0xc7, 0xd2, 0xfe)),
        );
    }
    if world.in_quicksand() {
        place = place.push(
            text("Quicksand: it drags you toward the middle. Keep walking to get out.").size(12).color(Color::from_rgb8(0xd9, 0xa5, 0x5c)),
        );
    }
    if hero.poison > 0 {
        place = place.push(
            text(format!("Poisoned: {} more steps. Rest at an inn to cure it.", hero.poison))
                .size(12)
                .color(Color::from_rgb8(0x84, 0xcc, 0x16)),
        );
    }
    if hero.cooled > 0 && world.scorching() {
        place = place.push(
            text(format!("Cooling salve: the ash can't burn you ({} steps left).", hero.cooled))
                .size(12)
                .color(Color::from_rgb8(0x7d, 0xd3, 0xfc)),
        );
    }
    if let Some((blessing, left)) = hero.blessing {
        let color = match blessing {
            Blessing::Mending => Color::from_rgb8(0x34, 0xd3, 0x99),
            Blessing::Keenness => Color::from_rgb8(0xfb, 0x92, 0x3c),
            Blessing::Ward => Color::from_rgb8(0x60, 0xa5, 0xfa),
            Blessing::Wind => Color::from_rgb8(0x38, 0xbd, 0xf8),
        };
        let fights = if left == 1 { "1 battle" } else { &format!("{left} battles") };
        place = place
            .push(text(format!("Blessing of {}: {} ({fights} left)", blessing.short_name(), blessing.description())).size(12).color(color));
    }
    if world.zone.windy() {
        let (steps, dir) = world.next_gust();
        let when = if steps == 1 { "next step".to_string() } else { format!("{steps} steps") };
        place = place.push(
            text(format!("Wind: a gust {} in {when}. Put rock or scrub at your back to shelter from it.", wind_from(dir)))
                .size(12)
                .color(Color::from_rgb8(0xfe, 0xd7, 0xaa)),
        );
    }
    if world.tidal() {
        let turns = world.tide_turns_in();
        let steps = if turns == 1 { "step".to_string() } else { format!("{turns} steps") };
        let tide = if world.high_tide() {
            format!("High tide: the flats are flooded. It goes out in {steps}.")
        } else {
            format!("Low tide: the flats are walkable. It comes in in {steps}.")
        };
        place = place.push(text(tide).size(12).color(Color::from_rgb8(0x7d, 0xd3, 0xfc)));
    }
    let xp_needed = hero.xp_to_next_level();
    let sprint_energy = walk.sprint_energy(now);
    let sprint_exhausted = walk.sprint_exhausted(now);
    let sprint_label = if sprint_exhausted {
        "Winded..."
    } else if walk.is_sprinting(now) {
        "Sprinting!"
    } else {
        "Sprint (Shift)"
    };
    let sprint_color = if sprint_exhausted { Color::from_rgb8(0xef, 0x44, 0x44) } else { Color::from_rgb8(0xf5, 0x9e, 0x0b) };
    let vitals = column![
        row![text(format!("Lv. {} · HP {}/{}", hero.level, hero.hp, hero.max_hp)).size(14).color(Color::WHITE), gold_text(hero.gold, 14)]
            .spacing(12),
        progress_bar(0.0..=hero.max_hp as f32, hero.hp as f32).girth(8).length(180).style(rpg_bar(hp_color)),
        text(format!("XP {}/{xp_needed}", hero.xp)).size(12).color(Color::from_rgb8(0xe2, 0xd9, 0xc8)),
        progress_bar(0.0..=xp_needed as f32, hero.xp as f32).girth(6).length(180).style(rpg_bar(Color::from_rgb8(0x3b, 0x82, 0xf6))),
        text(sprint_label).size(11).color(if sprint_exhausted {
            Color::from_rgb8(0xf8, 0x71, 0x71)
        } else {
            Color::from_rgb8(0xfd, 0xe6, 0x8a)
        }),
        progress_bar(0.0..=MAX_SPRINT_ENERGY, sprint_energy).girth(5).length(180).style(rpg_bar(sprint_color)),
    ]
    .spacing(4)
    .align_x(iced::Right);

    // The minimap outlines what's on screen, which depends on how big the map is drawn, so it's built once that's known.
    // Layers of a stack are given the map's size.
    let minimap = responsive(move |size| {
        let visible = visible_tiles(world.map(), walk.hero(world, now), size);
        let minimap = container(Minimap::new(world, visible).view()).padding(4).style(hud_box);
        container(minimap).padding(8).width(Fill).align_right(Fill).into()
    });
    // What just happened shows briefly in the top-left corner.
    let notices = Column::with_children(notices.shown(now).into_iter().map(|(line, alpha)| notice(line, alpha))).spacing(6);
    let mut map = stack![
        MapView::gliding(
            world,
            sprites::hero_facing(hero, world.facing),
            walk.hero(world, now),
            walk.is_sprinting(now),
            walk.roamers(world, now),
            elapsed
        )
        .view(),
        minimap,
        container(notices).padding(8),
    ];
    // While someone's talking, their speech box takes the bottom of the map. Otherwise the place name sits in the
    // bottom-left corner and the hero's level, HP, gold and XP in the bottom-right.
    map = match talk {
        Some(talk) => map.push(container(speech_box(talk, now)).padding(16).width(Fill).height(Fill).center_x(Fill).align_bottom(Fill)),
        None => map
            .push(
                container(container(place).padding([6, 10]).style(hud_box))
                    .padding(8)
                    .width(Fill)
                    .height(Fill)
                    .align_left(Fill)
                    .align_bottom(Fill),
            )
            .push(
                container(container(vitals).padding([6, 10]).style(hud_box))
                    .padding(8)
                    .width(Fill)
                    .height(Fill)
                    .align_right(Fill)
                    .align_bottom(Fill),
            ),
    };
    // Exploring reveals whatever's on screen, so the world needs to know how much fits.
    let map = sensor(map).on_show(Message::MapResized).on_resize(Message::MapResized);

    map.into()
}

/// A notice over the map, faded to `alpha` as it goes.
fn notice<'a>(line: &'a str, alpha: f32) -> Element<'a, Message> {
    container(text(line).size(14).color(Color { a: alpha, ..Color::WHITE }))
        .padding([6, 10])
        .max_width(460)
        .style(move |theme| {
            let style = hud_box(theme);
            let fade = |color: Color| Color { a: color.a * alpha, ..color };
            container::Style {
                background: style.background.map(|background| match background {
                    iced::Background::Color(color) => fade(color).into(),
                    other => other,
                }),
                border: iced::Border { color: fade(style.border.color), ..style.border },
                ..style
            }
        })
        .into()
}

/// What a villager is saying, typing out a page at a time, with their name on top. An arrow in the corner
/// shows when the page is done: pointing down when there's more to come, a square on the last page.
fn speech_box<'a>(talk: &'a Dialogue, now: Instant) -> Element<'a, Message> {
    let mut body = Column::new().spacing(6);
    if let Some(name) = talk.speaker {
        body = body.push(text(name).size(15).color(GOLD));
    }
    let marker = match (talk.typed(now), talk.more()) {
        (false, _) => "",
        (true, true) => "▼",
        (true, false) => "■",
    };
    body = body
        .push(text(talk.shown(now)).size(18).color(Color::WHITE).line_height(1.35).width(Fill).height(Fill))
        .push(row![space::horizontal(), text(marker).size(14).color(GOLD)]);
    container(body)
        .padding([12, 18])
        .max_width(720)
        .height(150)
        .style(|_| container::Style {
            background: Some(Color { a: 0.92, ..Color::from_rgb8(0x10, 0x0e, 0x0c) }.into()),
            border: iced::Border { color: Color::from_rgb8(0xd8, 0xcf, 0xbf), width: 3.0, radius: 8.0.into() },
            ..container::Style::default()
        })
        .into()
}

/// A dark, warm-framed box for HUD elements drawn over the map.
fn hud_box(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Color { a: 0.82, ..Color::from_rgb8(0x14, 0x11, 0x0f) }.into()),
        text_color: Some(Color::from_rgb8(0xf3, 0xea, 0xd8)),
        border: iced::Border { color: Color::from_rgb8(0x78, 0x63, 0x49), width: 2.0, radius: 6.0.into() },
        ..container::Style::default()
    }
}

// ============================================================================
// Title, Hero creation, and Save menu
// ============================================================================

fn title_view<'a>(slots: &'a [SlotState; SLOT_COUNT], confirm_delete: Option<usize>) -> Element<'a, Message> {
    let header =
        column![text("Eldmere").size(34), text("Choose a save slot to continue your journey, or start a new adventure.").size(14),]
            .spacing(4);

    let cards = (0..SLOT_COUNT).map(|slot| slot_card(slot, &slots[slot], SlotCardMode::Title, false, confirm_delete == Some(slot)));
    let page = column![header, Column::with_children(cards).spacing(12)].spacing(18);
    scrollable(page.padding(iced::Padding::ZERO.right(12))).height(Fill).into()
}

fn new_hero_view<'a>(
    slot: usize,
    selected: Gender,
    carry_bank: u32,
    can_go_back: bool,
    slots: &'a [SlotState; SLOT_COUNT],
) -> Element<'a, Message> {
    let mut header = row![text("Choose Your Hero").size(30), space::horizontal()].align_y(Center);
    if can_go_back {
        header = header.push(button(text("Back (Esc)").size(16)).padding([8, 20]).on_press(Message::BackToTitle));
    }

    let gender_card = |gender: Gender| -> Element<'a, Message> {
        let is_chosen = gender == selected;
        let sprites = row![sprites::hero_preview(gender, Dir::Down).view(6.0), sprites::hero_preview(gender, Dir::Right).view(6.0),]
            .spacing(12)
            .align_y(Center);
        let badge = if is_chosen {
            text("Selected").size(13).color(GOLD)
        } else {
            text("Click to choose").size(13).color(Color::from_rgb8(0x9a, 0x9a, 0x9a))
        };
        let card = column![sprites, text(gender.name()).size(20), badge].spacing(10).align_x(Center).width(Fill);
        button(container(card).padding([18, 14]).width(Fill))
            .width(Fill)
            .style(move |theme: &Theme, status| {
                let palette = theme.extended_palette();
                let (border_color, border_width, alpha) = if is_chosen {
                    (GOLD, 3.0, 0.88)
                } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                    (Color::from_rgb8(0xa8, 0xa2, 0x9e), 2.0, 0.82)
                } else {
                    (Color::from_rgb8(0x57, 0x52, 0x4c), 1.5, 0.68)
                };
                button::Style {
                    background: Some(Color { a: alpha, ..palette.background.weak.color }.into()),
                    text_color: palette.background.weak.text,
                    border: iced::Border { color: border_color, width: border_width, radius: 8.0.into() },
                    ..button::Style::default()
                }
            })
            .on_press(Message::SelectGender(gender))
            .into()
    };

    let slot_picker = row((0..SLOT_COUNT).map(|i| -> Element<'a, Message> {
        let label = match &slots[i] {
            SlotState::Empty => format!("Slot {}", i + 1),
            SlotState::Occupied(_) => format!("Slot {} (overwrite)", i + 1),
            SlotState::Corrupted(_) => format!("Slot {} (clear)", i + 1),
        };
        let style = if i == slot { button::primary } else { button::secondary };
        button(text(label).size(13)).padding([6, 12]).style(style).on_press(Message::SelectNewSlot(i)).into()
    }))
    .spacing(8);

    let mut page = column![
        header,
        text("Pick your hero before stepping through the Waking Door into Bramblewick.").size(14),
        row(Gender::ALL.map(gender_card)).spacing(16),
    ]
    .spacing(16);

    if carry_bank > 0 {
        page = page.push(panel(
            text(format!("{carry_bank} gold from the Deepcoin Vault will wait for your new hero in Burrowdeep.")).size(14).color(GOLD),
        ));
    }

    let start_label = if slots[slot].is_occupied() {
        format!("Overwrite Slot {} & Begin", slot + 1)
    } else {
        format!("Begin Adventure (Slot {})", slot + 1)
    };
    page = page.push(panel(row![text("Save Slot").size(15), space::horizontal(), slot_picker].spacing(12).align_y(Center))).push(
        row![
            text("Use Left / Right arrows or click to choose, then press Enter to begin.").size(12),
            space::horizontal(),
            button(text(start_label).size(16)).padding([10, 24]).on_press(Message::StartNewHero),
        ]
        .spacing(12)
        .align_y(Center),
    );

    scrollable(page.padding(iced::Padding::ZERO.right(12))).height(Fill).into()
}

fn pause_menu_view<'a>(
    hero: &'a Hero,
    zone: Zone,
    active_slot: usize,
    slots: &'a [SlotState; SLOT_COUNT],
    confirm_delete: Option<usize>,
    status: Option<&'a (String, bool)>,
) -> Element<'a, Message> {
    let header = row![
        text("Game Menu").size(30),
        space::horizontal(),
        button(text("Resume (Esc)").size(16)).padding([8, 20]).on_press(Message::CloseMenu),
    ]
    .align_y(Center);

    let actions = panel(
        column![
            row![
                text(format!("Active: Slot {} · {} · Lv. {} · {}", active_slot + 1, hero.gender.name(), hero.level, zone.name())).size(15),
                space::horizontal(),
                gold_text(hero.gold, 15),
            ]
            .align_y(Center),
            row![
                button(text(format!("Save to Slot {}", active_slot + 1)).size(14))
                    .padding([8, 16])
                    .on_press(Message::SaveToSlot(active_slot)),
                button(text("How to Play (H)").size(14)).padding([8, 16]).style(button::secondary).on_press(Message::OpenHelp),
                space::horizontal(),
                button(text("Title Screen").size(14)).padding([8, 16]).style(button::secondary).on_press(Message::BackToTitle),
            ]
            .spacing(10)
            .align_y(Center),
            text("Progress autosaves at towns, inns, waystones, and after battles. Press F5 in the world to quick save.").size(12),
        ]
        .spacing(10),
    );

    let mut page = column![header, actions].spacing(14);
    if let Some((msg, is_error)) = status {
        let color = if *is_error { Color::from_rgb8(0xef, 0x44, 0x44) } else { Color::from_rgb8(0x3f, 0xb9, 0x50) };
        page = page.push(text(msg).size(14).color(color));
    }

    let cards =
        (0..SLOT_COUNT).map(|slot| slot_card(slot, &slots[slot], SlotCardMode::InGame, slot == active_slot, confirm_delete == Some(slot)));
    page = page.push(text("Save Slots").size(18)).push(Column::with_children(cards).spacing(12));
    scrollable(page.padding(iced::Padding::ZERO.right(12))).height(Fill).into()
}

#[derive(Clone, Copy)]
enum SlotCardMode {
    Title,
    InGame,
}

fn slot_card<'a>(slot: usize, state: &'a SlotState, mode: SlotCardMode, is_active: bool, confirming_delete: bool) -> Element<'a, Message> {
    let slot_tag = if is_active { format!("Slot {} (current)", slot + 1) } else { format!("Slot {}", slot + 1) };
    match state {
        SlotState::Empty => {
            let action: Element<'a, Message> = match mode {
                SlotCardMode::Title => {
                    button(text("New Game").size(14)).padding([8, 18]).on_press(Message::OpenNewHero { slot, carry_bank: 0 }).into()
                }
                SlotCardMode::InGame => {
                    button(text("Save here").size(13)).padding([8, 14]).style(button::secondary).on_press(Message::SaveToSlot(slot)).into()
                }
            };
            panel(
                row![
                    column![text(slot_tag).size(17), text("Empty slot").size(13).color(Color::from_rgb8(0x9a, 0x9a, 0x9a))]
                        .spacing(3)
                        .width(Fill),
                    action,
                ]
                .spacing(12)
                .align_y(Center),
            )
        }
        SlotState::Corrupted(err) => {
            let mut controls = row![].spacing(8).align_y(Center);
            if matches!(mode, SlotCardMode::InGame) {
                controls = controls.push(button(text("Overwrite").size(13)).padding([8, 14]).on_press(Message::SaveToSlot(slot)));
            }
            controls =
                controls.push(button(text("Clear").size(13)).padding([8, 14]).style(button::danger).on_press(Message::DeleteSlot(slot)));
            panel(
                row![
                    column![
                        text(format!("{slot_tag} · Unreadable save")).size(17).color(Color::from_rgb8(0xef, 0x44, 0x44)),
                        text(err).size(12),
                    ]
                    .spacing(3)
                    .width(Fill),
                    controls,
                ]
                .spacing(12)
                .align_y(Center),
            )
        }
        SlotState::Occupied(save) => {
            let title = arena::title(save.hero.arena_best).map_or(String::new(), |t| format!(" · {t}"));
            let bosses = if save.world.heart_beaten() {
                "Crater's Heart defeated".to_string()
            } else {
                format!("{}/{} bosses", save.world.mini_bosses_beaten(), WorldSave::total_mini_bosses())
            };
            let vault = if save.bank > 0 { format!(" · {}g in vault", save.bank) } else { String::new() };
            let playtime = save.playtime();
            let played = match playtime.cleared {
                Some(cleared) => format!("{} played, beaten in {}", format_playtime(playtime.played), format_playtime(cleared)),
                None => format!("{} played", format_playtime(playtime.played)),
            };
            let details = column![
                text(format!("{slot_tag} · Level {} · {}{title}", save.hero.level, save.hero.gender.name())).size(16),
                text(format!("{} · {} battle(s) won · {bosses}", save.world.zone.name(), save.wins)).size(13),
                text(format!("HP {}/{} · {}g{vault} · {played}", save.hero.hp, save.hero.max_hp, save.hero.gold)).size(12).color(GOLD),
            ]
            .spacing(3)
            .width(Fill);

            let actions: Element<'a, Message> = if confirming_delete {
                row![
                    button(text("Confirm delete").size(13)).padding([8, 12]).style(button::danger).on_press(Message::DeleteSlot(slot)),
                    button(text("Cancel").size(13)).padding([8, 12]).style(button::secondary).on_press(Message::CancelDeleteSlot),
                ]
                .spacing(8)
                .align_y(Center)
                .into()
            } else {
                match mode {
                    SlotCardMode::Title => row![
                        button(text("Continue").size(14)).padding([8, 18]).on_press(Message::LoadSlot(slot)),
                        button(text("Delete").size(13)).padding([8, 12]).style(button::secondary).on_press(Message::AskDeleteSlot(slot)),
                    ]
                    .spacing(8)
                    .align_y(Center)
                    .into(),
                    SlotCardMode::InGame => row![
                        button(text("Save").size(13)).padding([8, 12]).on_press(Message::SaveToSlot(slot)),
                        button(text("Load").size(13)).padding([8, 12]).style(button::secondary).on_press(Message::LoadSlot(slot)),
                        button(text("Delete").size(13)).padding([8, 12]).style(button::secondary).on_press(Message::AskDeleteSlot(slot)),
                    ]
                    .spacing(8)
                    .align_y(Center)
                    .into(),
                }
            };

            panel(row![sprites::hero_facing(&save.hero, Dir::Down).view(3.5), details, actions].spacing(12).align_y(Center))
        }
    }
}

// ============================================================================
// World map
// ============================================================================

fn map_view<'a>(world: &World, travel: bool, cursor: usize) -> Element<'a, Message> {
    let header = row![
        text("Map of Eldmere").size(26),
        space::horizontal(),
        button(text("Close (M)").size(16)).padding([8, 20]).on_press(Message::CloseMap),
    ]
    .align_y(Center);

    let lit = world.lit_waystones();
    let stones = Zone::ALL.map(|zone| -> Element<'a, Message> {
        let Some(index) = lit.iter().position(|&z| z == zone) else {
            return text("(not yet found)").size(14).color(Color::from_rgb8(0x8a, 0x84, 0x7a)).into();
        };
        let note = if zone == world.zone { "you are here" } else { zone.danger_label() };
        let label = row![text(zone.name()).size(15), space::horizontal(), text(note).size(12)].align_y(Center).spacing(10);
        let style = if travel && index == cursor { button::primary } else { button::secondary };
        button(label).width(Fill).padding([6, 10]).style(style).on_press_maybe(travel.then_some(Message::Travel(zone))).into()
    });
    let how = if travel {
        "Choose a waystone with the arrow keys and press space, or click one."
    } else {
        "To travel, stand at a waystone and press space. You can only travel to waystones you've lit."
    };
    let total = Zone::ALL.iter().filter(|&&zone| zone != Zone::StarfallCrater && zone.boss().is_some()).count();
    let bosses = match world.bosses_left() {
        0 => "Every mini boss has fallen. Starfall Crater's waystone is awake.".to_string(),
        left => format!("Mini bosses beaten: {} of {total}. Beat them all to wake a hidden waystone.", total - left),
    };
    let side = column![
        text("Waystones").size(18),
        Column::with_children(stones).spacing(6),
        text(how).size(12),
        text(bosses).size(12).color(Color::from_rgb8(0xfa, 0xcc, 0x15)),
    ]
    .spacing(10)
    .width(260);

    column![header, row![WorldMap::new(world).view(), side].spacing(18)].spacing(14).into()
}

// ============================================================================
// Help
// ============================================================================

/// The controls, and the rules of the world that aren't obvious from looking at it.
fn help_view<'a>() -> Element<'a, Message> {
    let header = row![
        text("How to Play").size(26),
        space::horizontal(),
        button(text("Close (H)").size(16)).padding([8, 20]).on_press(Message::CloseHelp),
    ]
    .align_y(Center);

    let controls = [
        ("Arrow keys / WASD", "Walk. Hold a direction to keep going."),
        ("Shift", "Hold while walking to sprint (uses Sprint energy, which recharges when you slow down)."),
        ("Space", "Talk to whoever you're facing, look at things, or light a waystone. In a conversation or after a battle, carry on."),
        ("M", "World map. At a lit waystone, pick another with the arrow keys and press space to travel there."),
        ("I", "Your bag: equip gear and check your supplies."),
        ("H", "This help screen."),
        ("F5", "Quick save to your current save slot. Progress also autosaves as you play."),
        ("Esc", "Open the pause & save menu, close a menu, or step back out of a building."),
        ("Q / W / E", "In battle: Attack, Power Attack, Defend."),
        ("R / T / Y", "In battle: Advance, Retreat, Flee."),
        ("1 – 5", "In battle: Potion, Whetstone, Ironbark Tonic, Stamina Draught, Antidote."),
    ]
    .map(|(keys, what)| -> Element<'a, Message> {
        row![container(keycap(keys)).width(170), text(what).size(14).width(Fill)].spacing(12).align_y(Center).into()
    });

    let tips = [
        "Walk into doors to go inside. Rest at an inn to heal fully. HP carries over between fights.",
        "Monsters roam the wilds on their own. When one spots you (!), it gives chase — if you slip out of sight, it checks your last known spot (?). Catch an unalerted one for +1 stamina; getting caught starts in melee.",
        "Different beasts hunt differently: Dire Wolves spot you from farther away, Bog Wraiths phase through trees and ponds, and outmatched Goblins bolt (!!) when they see you.",
        "Sprinting (Shift) lets you outrun chasers and cross bog faster, though loud footsteps attract monsters from a tile farther.",
        "Explore off-road corners for Treasure Chests (gold, supplies, and guaranteed Rare+ gear) and glowing Shrines (3-battle blessings). Unopened chests and active shrines mark your minimap once explored.",
        "Watch for shimmering Rare Elite roamers outlined in violet — they're tougher than normal beasts, but guarantee Rare+ gear and extra rewards.",
        "Roads, bridges and towns are safe: monsters never set foot on them and break off pursuit.",
        "Follow a road off the edge of the map to reach the next area. Each is tougher than the last.",
        "Light the waystone in each area to travel between them.",
        "Bog is slow going: your steps take longer while nearby monsters keep closing in.",
        "Ice is slippery: step onto it and you slide until something stops you.",
        "Ash is scorching: each step burns a little HP, though it never takes your last point. The cinder road is cool.",
        "In battle, click an action or use Q/W/E/R/T/Y and 1–5. Defending, moving, fleeing, potions and supplies always go first.",
        "Fleeing is easier from a distance (guaranteed at distance 3 or while the monster is stunned), but isn't allowed in the Pit.",
    ]
    .map(|tip| -> Element<'a, Message> { row![text("•").size(14), text(tip).size(14).width(Fill)].spacing(8).into() });

    let body = column![
        panel(column![text("Controls").size(18), Column::with_children(controls).spacing(8)].spacing(10)),
        panel(column![text("Out in the world").size(18), Column::with_children(tips).spacing(6)].spacing(10)),
    ]
    .spacing(12);
    column![header, scrollable(body)].spacing(14).into()
}

/// A key name drawn like a tactile fantasy keycap.
fn keycap<'a>(keys: &'a str) -> Element<'a, Message> {
    container(text(keys).size(12).color(Color::from_rgb8(0xfd, 0xf3, 0xd8)))
        .padding([2, 7])
        .style(|_| container::Style {
            background: Some(Color::from_rgb8(0x2b, 0x23, 0x1c).into()),
            border: iced::Border { color: Color::from_rgb8(0x8c, 0x73, 0x55), width: 1.0, radius: 4.0.into() },
            ..container::Style::default()
        })
        .into()
}

// ============================================================================
// Inn and shop
// ============================================================================

/// Title, gold, and a way back out.
fn building_header<'a>(building: Building, zone: Zone, hero: &Hero) -> Element<'a, Message> {
    row![
        text(building.name(zone)).size(30),
        space::horizontal(),
        gold_text(hero.gold, 16),
        button(text("Leave (Esc)").size(18)).padding([10, 24]).on_press(Message::Leave),
    ]
    .spacing(16)
    .align_y(Center)
    .into()
}

fn inn_view<'a>(zone: Zone, hero: &'a Hero, wins: u32) -> Element<'a, Message> {
    let page = column![
        building_header(Building::Inn, zone, hero),
        text(Building::Inn.welcome(zone)).size(14),
        hero_panel(hero, wins),
        equipped_panel(hero),
        bag_panel(hero, BagMode::Equip),
    ]
    .spacing(18);
    scrollable(page.padding(iced::Padding::ZERO.right(12))).height(Fill).into()
}

fn shop_view<'a>(zone: Zone, hero: &'a Hero) -> Element<'a, Message> {
    let mut page = column![building_header(Building::Shop, zone, hero), text(Building::Shop.welcome(zone)).size(14), supplies_panel(hero),];
    if zone == Zone::Emberhold {
        page = page.push(salve_panel(hero));
    }
    let page = page.push(bag_panel(hero, BagMode::Sell)).spacing(18);
    scrollable(page.padding(iced::Padding::ZERO.right(12))).height(Fill).into()
}

fn ending_view<'a>(hero: &'a Hero, wins: u32, bank: u32, playtime: Playtime) -> Element<'a, Message> {
    let title = arena::title(hero.arena_best).map_or(String::new(), |title| format!(", {title}"));
    let stats = [
        format!("Beaten in {}", format_playtime(playtime.cleared.unwrap_or(playtime.played))),
        format!("Level {}{title}", hero.level),
        format!("{wins} battles won"),
        format!("{} gold in hand, {bank} in the Deepcoin Vault", hero.gold),
        format!("Best run in the Pit: {} waves", hero.arena_best),
    ];
    let page = column![
        text("The Crater's Heart falls").size(30),
        text("Its light gutters and goes out, and a deep stillness settles over the crater. You've done it.").size(14),
        panel(column(stats.map(|line| text(line).size(15).into())).spacing(6)),
        text("Eldmere is still out there: the Pit, the zones you haven't finished, and whatever else you find.").size(12),
        button(text("Keep exploring").size(16)).padding([10, 24]).on_press(Message::KeepExploring),
    ]
    .spacing(18);
    scrollable(page.padding(iced::Padding::ZERO.right(12))).height(Fill).into()
}

fn arena_view<'a>(zone: Zone, hero: &'a Hero, streak: u32) -> Element<'a, Message> {
    let wave = streak + 1;
    let record = match arena::title(hero.arena_best) {
        _ if hero.arena_best == 0 => "You haven't beaten a wave yet.".to_string(),
        Some(title) => format!("Best: {} waves. The crowd knows you as {title}.", hero.arena_best),
        None => format!("Best: {} waves.", hero.arena_best),
    };
    let next = match arena::next_title(hero.arena_best) {
        Some((waves, title)) => format!("Beat {waves} waves in one run to be hailed as {title}."),
        None => "There's no higher title to earn. The Pit is yours.".to_string(),
    };
    let run = if streak == 0 {
        "A fresh run: wave 1 is next.".to_string()
    } else {
        format!("Waves beaten this run: {streak}. Your wounds carry over: HP {}/{}.", hero.hp, hero.max_hp)
    };
    let page = column![
        building_header(Building::Arena, zone, hero),
        text(Building::Arena.welcome(zone)).size(14),
        panel(column![text("Your record").size(18), text(record).size(14), text(next).size(12)].spacing(6)),
        panel(
            column![
                text("This run").size(18),
                text(run).size(14),
                button(text(format!("Fight wave {wave} · purse {}g", arena::prize(wave))).size(14))
                    .padding([10, 20])
                    .on_press(Message::ArenaFight),
                text("Each wave is tougher than the last. Lose a bout and you yield with 1 HP. Leave the Pit and the run ends.").size(12),
            ]
            .spacing(8),
        ),
    ]
    .spacing(18);
    scrollable(page.padding(iced::Padding::ZERO.right(12))).height(Fill).into()
}

/// Where a wind blowing `dir` comes from: "from the west" for a wind blowing east, and so on.
fn wind_from(dir: Dir) -> &'static str {
    match dir {
        Dir::Right => "from the west",
        Dir::Left => "from the east",
        Dir::Down => "from the north",
        Dir::Up => "from the south",
    }
}

/// The compass direction `dir` points.
fn compass(dir: Dir) -> &'static str {
    match dir {
        Dir::Right => "east",
        Dir::Left => "west",
        Dir::Down => "south",
        Dir::Up => "north",
    }
}

/// Beat a creature this many times and the bestiary records its full strength.
const BESTIARY_STATS_AFTER: u32 = 5;

/// The Roost Library: a page for every monster and boss, filled in as the hero beats them.
fn library_view<'a>(zone: Zone, hero: &'a Hero, mirrormere_found: bool) -> Element<'a, Message> {
    let habitat = |name: &str| -> String {
        let zones: Vec<&str> = Zone::ALL.iter().filter(|z| z.monsters().contains(&name)).map(|z| z.name()).collect();
        zones.join(", ")
    };
    let creatures: Vec<Element<'a, Message>> = monster::bestiary()
        .iter()
        .filter(|kind| kind.name != HEART)
        .map(|kind| {
            let beaten = hero.defeats(kind.name);
            let mut lines = Vec::new();
            if beaten == 0 {
                lines.push(format!("Not yet recorded. Said to roam: {}.", habitat(kind.name)));
            } else {
                lines.push(kind.quirk.description().to_string());
                lines.push(format!("Lives in: {} · Beaten {beaten} times", habitat(kind.name)));
                if beaten >= BESTIARY_STATS_AFTER {
                    lines.push(format!(
                        "HP {} · ATK {} · Armor {} · Speed {} (before its land makes it tougher) · Moves: {}, {}",
                        kind.hp, kind.attack, kind.armor, kind.speed, kind.attack_name, kind.heavy_name
                    ));
                } else {
                    lines.push(format!("Beat {} more to learn its full strength.", BESTIARY_STATS_AFTER - beaten));
                }
            }
            let title = if beaten > 0 { kind.name } else { "???" };
            bestiary_entry(sprites::monster(kind.name), beaten > 0, title, lines)
        })
        .collect();
    let bosses: Vec<Element<'a, Message>> = Zone::ALL
        .iter()
        .filter_map(|&zone| zone.boss().map(|boss| (zone, boss)))
        .map(|(zone, boss)| {
            let beaten = hero.defeats(boss.name);
            let lines = if beaten == 0 {
                vec![format!("Not yet recorded. Something crowned is said to wait in {}.", zone.name())]
            } else {
                let kind = monster::bestiary().iter().find(|kind| kind.name == boss.species).expect("bosses are bestiary monsters");
                let note = if boss.is_heart() {
                    "Fights in three phases, borrowing tricks from all over Eldmere"
                } else {
                    kind.quirk.description()
                };
                vec![note.to_string(), format!("Guards: {} · Beaten {beaten} times", zone.name())]
            };
            let title = if beaten > 0 { boss.name } else { "???" };
            bestiary_entry(sprites::boss(boss.species), beaten > 0, title, lines)
        })
        .collect();
    let recorded = monster::bestiary().iter().filter(|kind| kind.name != HEART && hero.defeats(kind.name) > 0).count()
        + Zone::ALL.iter().filter_map(|zone| zone.boss()).filter(|boss| hero.defeats(boss.name) > 0).count();
    let total = creatures.len() + bosses.len();
    let page = column![
        building_header(Building::Library, zone, hero),
        text(Building::Library.welcome(zone)).size(14),
        old_maps_panel(mirrormere_found),
        text(format!("Pages filled: {recorded} of {total}")).size(16).color(GOLD),
        panel(column![text("Creatures").size(18), Column::with_children(creatures).spacing(12)].spacing(10)),
        panel(column![text("Crowned beasts").size(18), Column::with_children(bosses).spacing(12)].spacing(10)),
    ]
    .spacing(18);
    scrollable(page.padding(iced::Padding::ZERO.right(12))).height(Fill).into()
}

/// The library's old maps: one of them hides the way to Mirrormere.
fn old_maps_panel<'a>(mirrormere_found: bool) -> Element<'a, Message> {
    let map: Element<'a, Message> = if mirrormere_found {
        text("A faded map of Greenhollow. Beside the pond, in tiny writing: \"The still water is a door. Walk in.\" You know the way to Mirrormere now.")
            .size(12)
            .into()
    } else {
        row![
            text("A faded map of Greenhollow, with something written beside the pond in very small letters.").size(12).width(Fill),
            button(text("Study it").size(12)).on_press(Message::StudyOldMap),
        ]
        .spacing(10)
        .align_y(Center)
        .into()
    };
    panel(column![text("Old maps").size(18), map].spacing(8))
}

/// One bestiary page: the creature's picture (a dark outline until it's been beaten) and notes.
fn bestiary_entry<'a>(sprite: Option<sprites::Sprite>, seen: bool, title: &str, lines: Vec<String>) -> Element<'a, Message> {
    let picture: Element<'a, Message> = match sprite {
        Some(sprite) => (if seen { sprite } else { sprite.silhouette() }).view(3.0),
        None => space::horizontal().width(54).into(),
    };
    let notes = Column::with_children(lines.into_iter().map(|line| text(line).size(12).into())).spacing(2);
    row![picture, column![text(title.to_string()).size(15), notes].spacing(3).width(Fill)].spacing(12).align_y(Center).into()
}

fn bank_view<'a>(zone: Zone, hero: &'a Hero, bank: u32) -> Element<'a, Message> {
    let amounts = |make: fn(u32) -> Message, have: u32| -> Element<'a, Message> {
        row([10, 100].map(|n| -> Element<'a, Message> {
            button(text(format!("{n}g")).size(12)).on_press_maybe((have >= n).then_some(make(n))).into()
        }))
        .push(button(text("All").size(12)).on_press_maybe((have > 0).then_some(make(u32::MAX))))
        .spacing(8)
        .into()
    };
    let page = column![
        building_header(Building::Bank, zone, hero),
        text(Building::Bank.welcome(zone)).size(14),
        panel(
            column![
                row![text("In the vault").size(18), space::horizontal(), gold_text(bank, 18)].align_y(Center),
                text("Gold in the vault is safe from anything, even death: whoever comes after you can draw on it here.").size(12),
                row![text("Deposit").size(14).width(80), amounts(Message::Deposit, hero.gold)].spacing(10).align_y(Center),
                row![text("Withdraw").size(14).width(80), amounts(Message::Withdraw, bank)].spacing(10).align_y(Center),
            ]
            .spacing(10),
        ),
    ]
    .spacing(18);
    scrollable(page.padding(iced::Padding::ZERO.right(12))).height(Fill).into()
}

fn forge_view<'a>(zone: Zone, hero: &'a Hero) -> Element<'a, Message> {
    let worn: Vec<Element<'_, Message>> =
        [Slot::Weapon, Slot::Armor, Slot::Helmet].into_iter().filter_map(|slot| temper_row(hero, GearSpot::Worn(slot))).collect();
    let bag: Vec<Element<'_, Message>> = (0..hero.bag.len()).filter_map(|i| temper_row(hero, GearSpot::Bag(i))).collect();
    let section = |title: &str, rows: Vec<Element<'a, Message>>, empty: &str| -> Element<'a, Message> {
        let rows: Element<'a, Message> =
            if rows.is_empty() { text(empty.to_string()).size(14).into() } else { Column::with_children(rows).spacing(12).into() };
        panel(column![text(title.to_string()).size(18), rows].spacing(8))
    };
    let page = column![
        building_header(Building::Forge, zone, hero),
        text(Building::Forge.welcome(zone)).size(14),
        section("Worn", worn, "You're not wearing anything."),
        section(&format!("Bag ({})", hero.bag.len()), bag, "Empty. Win battles to find loot."),
        text("Tempering raises a piece of gear one rarity, up to Mythic. Weapons hit harder; armor protects better and lets you move more freely.")
            .size(12),
    ]
    .spacing(18);
    scrollable(page.padding(iced::Padding::ZERO.right(12))).height(Fill).into()
}

/// One piece of gear at the forge: what it is, what tempering would make it, and the price.
fn temper_row<'a>(hero: &Hero, spot: GearSpot) -> Option<Element<'a, Message>> {
    let item = hero.gear_at(spot)?;
    let (after, action): (Element<'a, Message>, Element<'a, Message>) = match (item.tempered(), temper_price(&item)) {
        (Some(better), Some(price)) => (
            text(format!("Tempered: {} · {}", better.rarity().name(), better.summary()))
                .size(12)
                .color(rarity_color(better.rarity()))
                .into(),
            button(text(format!("Temper {price}g")).size(12)).on_press_maybe(hero.can_temper(spot).then_some(Message::Temper(spot))).into(),
        ),
        _ => (text("Already Mythic. Nothing left to improve.").size(12).into(), space::horizontal().width(0).into()),
    };
    Some(
        row![
            column![item_name(&item, 15), text(format!("{} · {}", item.slot().name(), item.summary())).size(12), after]
                .spacing(2)
                .width(Fill),
            action,
        ]
        .spacing(8)
        .align_y(Center)
        .into(),
    )
}

/// The hero's sprite, level, stats and XP.
fn hero_panel<'a>(hero: &'a Hero, wins: u32) -> Element<'a, Message> {
    let xp_needed = hero.xp_to_next_level();
    panel(
        row![
            sprites::hero(hero).view(SPRITE_SCALE),
            column![
                text(format!(
                    "Hero ({}) · Level {} · {wins} battles won{}",
                    hero.gender.name(),
                    hero.level,
                    arena::title(hero.arena_best).map_or(String::new(), |title| format!(" · {title}"))
                ))
                .size(18),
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
        .align_y(Center),
    )
}

/// What the hero is wearing, with a button to take each piece off.
fn equipped_panel<'a>(hero: &'a Hero) -> Element<'a, Message> {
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
    panel(column![text("Equipped").size(18), Column::with_children(equipped).spacing(10)].spacing(8))
}

/// The supplies the hero is carrying into the next fight.
fn pack_panel<'a>(hero: &Hero) -> Element<'a, Message> {
    let rows = Supply::ALL.map(|supply| {
        row![
            column![text(supply.name()).size(15), text(supply.description()).size(12)].spacing(2).width(Fill),
            text(format!("{}/{MAX_CARRY}", hero.pack.count(supply))).size(14),
        ]
        .spacing(10)
        .align_y(Center)
        .into()
    });
    panel(column![text("Supplies").size(18), Column::with_children(rows).spacing(10)].spacing(8))
}

fn bag_view<'a>(hero: &'a Hero, wins: u32) -> Element<'a, Message> {
    let header = row![
        text("Bag").size(30),
        space::horizontal(),
        gold_text(hero.gold, 16),
        button(text("Close (I)").size(16)).padding([8, 20]).on_press(Message::CloseBag),
    ]
    .spacing(16)
    .align_y(Center);
    let page = column![header, hero_panel(hero, wins), equipped_panel(hero), bag_panel(hero, BagMode::Equip), pack_panel(hero)].spacing(18);
    scrollable(page.padding(iced::Padding::ZERO.right(12))).height(Fill).into()
}

/// What the bag's buttons do.
#[derive(Clone, Copy)]
enum BagMode {
    Equip,
    Sell,
}

/// The hero's spare gear, to equip or to sell at the shop.
fn bag_panel<'a>(hero: &'a Hero, mode: BagMode) -> Element<'a, Message> {
    let current = hero.stats();
    let bag_rows: Vec<Element<'_, Message>> = hero
        .bag
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let action: Element<'_, Message> = match mode {
                BagMode::Equip => button(text("Equip").size(12)).on_press(Message::Equip(i)).into(),
                BagMode::Sell => {
                    button(text(format!("Sell {}g", sell_price(item))).size(12)).style(button::secondary).on_press(Message::Sell(i)).into()
                }
            };
            row![
                column![
                    item_name(item, 15),
                    text(format!("{} · {}", item.slot().name(), item.summary())).size(12),
                    text(stat_changes(&current, &hero.stats_if_equipped(item))).size(12),
                ]
                .spacing(2)
                .width(Fill),
                action,
            ]
            .spacing(8)
            .align_y(Center)
            .into()
        })
        .collect();

    let title = match mode {
        BagMode::Equip => format!("Bag ({})", hero.bag.len()),
        BagMode::Sell => format!("Sell gear ({})", hero.bag.len()),
    };
    let bag = if bag_rows.is_empty() {
        column![text(title).size(18), text("Empty. Win battles to find loot.").size(14)]
    } else {
        column![text(title).size(18), Column::with_children(bag_rows).spacing(12)]
    };
    panel(bag.spacing(8))
}

/// Emberhold's cooling salve, rubbed on in the shop.
fn salve_panel<'a>(hero: &Hero) -> Element<'a, Message> {
    let status = if hero.cooled > 0 { format!("Protected for {} more steps", hero.cooled) } else { "Not protected".to_string() };
    panel(
        row![
            column![
                text("Cooling Salve").size(15),
                text(format!("Rub it on here: the ash can't burn you for {SALVE_STEPS} steps across it")).size(12),
            ]
            .spacing(2)
            .width(Fill),
            text(status).size(12),
            button(text(format!("Apply {SALVE_PRICE}g")).size(12)).on_press_maybe(hero.can_buy_salve().then_some(Message::BuySalve)),
        ]
        .spacing(10)
        .align_y(Center),
    )
}

/// Supplies to use mid-fight, bought with gold.
fn supplies_panel<'a>(hero: &Hero) -> Element<'a, Message> {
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
            text("Supplies").size(18),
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

fn battle_view<'a>(game: &'a Game, battle: &'a Battle) -> Element<'a, Message> {
    let (zone, hero, wins, popups, now, active_slot) = (game.world.zone, &game.hero, game.wins, &game.popups, game.now, game.active_slot);
    let can_load_save = game.slots[active_slot].is_occupied();
    let stage = BattleStage::new(zone, hero, battle, popups, now).view();

    let weapon = hero.weapon.as_ref().map_or("Unarmed".to_string(), |w| w.name.clone());
    let hero_name = format!("You · Lv. {}", hero.level);
    let pips: String = (0..MAX_STAMINA).map(|i| if i < battle.stamina { '●' } else { '○' }).collect();
    let mut hero_info = format!("{weapon} · Stamina {pips} {}/{MAX_STAMINA}", battle.stamina);
    if battle.braced {
        hero_info += &format!("\nBraced: next strike +{:.0}%", (BRACE_BONUS - 1.0) * 100.0);
    }
    if hero.poison > 0 {
        hero_info += &format!("\nPOISONED: {} turns left", hero.poison);
    }
    if battle.entranced {
        hero_info += "\nENTRANCED: you'll lose your next turn";
    }
    if battle.hexed > 0 {
        hero_info += &format!("\nHEXED: your blows are {:.0}% weaker", HEX_WEAKEN * battle.hexed as f32 * 100.0);
    }
    let buffs: Vec<&str> = [(battle.sharpened, Supply::Whetstone), (battle.fortified, Supply::IronbarkTonic)]
        .into_iter()
        .filter_map(|(active, supply)| active.then_some(supply.name()))
        .collect();
    if !buffs.is_empty() {
        hero_info += &format!("\n{}", buffs.join(" · "));
    }
    if let Some((blessing, left)) = hero.blessing {
        hero_info += &format!("\nBlessing of {} ({left} left): {}", blessing.short_name(), blessing.description());
    }
    let hero_hud = combatant_hud(hero_name, hero_info, hero.hp, hero.max_hp, None);

    let monster = &battle.monster;
    let mut monster_info = format!("Battle {} · {} XP · {}", wins + 1, monster.xp, monster.quirk_summary());
    if monster.elite {
        monster_info += "\nRARE ELITE: tougher foe · guaranteed Rare+ loot";
    }
    if monster.enraged {
        monster_info += "\nENRAGED: hits harder, more heavy attacks";
    }
    let statuses = monster.statuses.labels();
    if !statuses.is_empty() {
        monster_info += &format!("\n{}", statuses.join(" · "));
    }
    let monster_intent = if battle.outcome.is_none() {
        let color = match battle.intent {
            _ if monster.statuses.stunned => Color::from_rgb8(0x3f, 0xb9, 0x50),
            Intent::Light | Intent::Advance => Color::from_rgb8(0x9a, 0x9a, 0x9a),
            Intent::Steal | Intent::Song => Color::from_rgb8(0xf5, 0x9e, 0x0b),
            Intent::Shell | Intent::Burrow => Color::from_rgb8(0x60, 0xa5, 0xfa),
            Intent::Erupt => Color::from_rgb8(0xef, 0x44, 0x44),
            Intent::Warp => Color::from_rgb8(0xa7, 0x8b, 0xfa),
            Intent::Charge => Color::from_rgb8(0xfa, 0xcc, 0x15),
            Intent::Lightning => Color::from_rgb8(0xef, 0x44, 0x44),
            Intent::Heavy | Intent::Pounce => Color::from_rgb8(0xef, 0x44, 0x44),
        };
        Some(text(format!("Next: {}", monster.telegraph(battle.intent))).size(13).color(color).into())
    } else {
        None
    };
    let monster_hud = combatant_hud(monster.name.clone(), monster_info, monster.hp, monster.max_hp, monster_intent);

    let log_lines = battle.log.iter().rev().take(LOG_LINES_SHOWN).rev().map(|line| text(line).size(13).into());
    let log =
        container(Column::with_children(log_lines).spacing(2)).padding([10, 12]).width(Fill).height(155).style(|_| container::Style {
            background: Some(Color::from_rgb8(0x17, 0x13, 0x11).into()),
            text_color: Some(Color::from_rgb8(0xe8, 0xdf, 0xce)),
            border: iced::Border { color: Color::from_rgb8(0x5c, 0x4b, 0x3a), width: 1.5, radius: 6.0.into() },
            ..container::Style::default()
        });

    let controls: Element<'_, Message> = match battle.outcome {
        None => {
            let action = |tone: ActionTone, key: &'a str, label: &'a str, hint: String, msg: Option<Message>| {
                button(
                    column![
                        row![keycap(key), text(label).size(15)].spacing(6).align_y(Center),
                        text(hint).size(11).color(Color::from_rgb8(0xd6, 0xcc, 0xbc)),
                    ]
                    .spacing(3),
                )
                .padding([8, 10])
                .width(Fill)
                .style(rpg_action_button(tone))
                .on_press_maybe(msg)
            };
            let attack = battle.strike_power(hero);
            let in_reach = battle.can_attack(hero);
            let attack_hint = if !in_reach {
                "Out of reach. Advance or wait".to_string()
            } else if battle.shelled() && battle.intent == Intent::Burrow {
                format!("It's underground: blows hit sand · +{ATTACK_STAMINA_GAIN} stamina")
            } else if battle.shelled() {
                format!("It's in its shell: blows glance off · +{ATTACK_STAMINA_GAIN} stamina")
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
                Intent::Shell => "Nothing to block: get your breath back",
                Intent::Song => "Resist the song",
                Intent::Burrow => "Nothing to hit: brace for the eruption",
                Intent::Erupt => "Quarter damage, next strike x2",
                Intent::Warp => "Hold steady: keep your stamina",
                Intent::Charge => "It's only gathering: a free turn to strike",
                Intent::Lightning => "Ground the lightning: no damage at all",
            };
            let defend_hint = format!("{defend_hint} · +{DEFEND_STAMINA_GAIN} stamina");
            let flee_chance = battle.flee_chance(hero);
            let flee_hint = if !battle.can_flee() {
                "Can't flee the Pit".to_string()
            } else if flee_chance >= 100 {
                "100% chance · clear path!".to_string()
            } else {
                format!("{flee_chance}% chance · higher from a distance")
            };
            let supply_btn = |key: &'a str, label: String, hint: String, msg: Option<Message>| -> Element<'a, Message> {
                button(
                    column![
                        row![keycap(key), text(label).size(13)].spacing(5).align_y(Center),
                        text(hint).size(11).color(Color::from_rgb8(0xc7, 0xd2, 0xcc)),
                    ]
                    .spacing(3),
                )
                .padding([7, 8])
                .width(Fill)
                .style(rpg_action_button(ActionTone::Supply))
                .on_press_maybe(msg)
                .into()
            };
            let potion_hint = if battle.potions_left() == 0 {
                "None left".to_string()
            } else if hero.hp >= hero.max_hp {
                "HP is full".to_string()
            } else {
                "Restore HP".to_string()
            };
            let mut supplies_row = vec![supply_btn(
                "1",
                format!("Potion ({})", battle.potions_left()),
                potion_hint,
                battle.can_use_potion(hero).then_some(Message::Act(Action::Potion)),
            )];
            for (key, supply) in ["2", "3", "4", "5"].into_iter().zip(Supply::USABLE) {
                let count = battle.pack.count(supply);
                let hint = match supply {
                    _ if count == 0 => "None. Buy in town".to_string(),
                    Supply::Whetstone if battle.sharpened => "Already sharpened".to_string(),
                    Supply::IronbarkTonic if battle.fortified => "Already active".to_string(),
                    Supply::StaminaDraught if battle.stamina == MAX_STAMINA => "Stamina is full".to_string(),
                    Supply::Antidote if hero.poison == 0 => "Not poisoned".to_string(),
                    Supply::Antidote => "Cure poison".to_string(),
                    Supply::Whetstone => format!("+{:.0}% dmg rest of fight", (WHETSTONE_BONUS - 1.0) * 100.0),
                    Supply::IronbarkTonic => format!("-{:.0}% dmg taken rest of fight", (1.0 - TONIC_DAMAGE_TAKEN) * 100.0),
                    _ => "Refill stamina".to_string(),
                };
                supplies_row.push(supply_btn(
                    key,
                    format!("{} ({count})", supply.name()),
                    hint,
                    battle.can_use(hero, supply).then_some(Message::Act(Action::Use(supply))),
                ));
            }
            column![
                row![
                    action(ActionTone::Strike, "Q", "Attack", attack_hint, in_reach.then_some(Message::Act(Action::Attack))),
                    action(
                        ActionTone::Strike,
                        "W",
                        "Power Attack",
                        format!(
                            "~{:.0} dmg · {POWER_ATTACK_ACCURACY}% hit · costs {POWER_ATTACK_COST} stamina",
                            attack * POWER_ATTACK_MULTIPLIER
                        ),
                        (in_reach && battle.can_power_attack()).then_some(Message::Act(Action::PowerAttack))
                    ),
                    action(ActionTone::Guard, "E", "Defend", defend_hint, Some(Message::Act(Action::Defend))),
                ]
                .spacing(10),
                row![
                    action(
                        ActionTone::Move,
                        "R",
                        "Advance",
                        "Step closer".to_string(),
                        battle.can_advance().then_some(Message::Act(Action::Advance))
                    ),
                    action(
                        ActionTone::Move,
                        "T",
                        "Retreat",
                        format!("Step back · costs {RETREAT_COST} stamina"),
                        battle.can_retreat().then_some(Message::Act(Action::Retreat))
                    ),
                    action(ActionTone::Move, "Y", "Flee", flee_hint, battle.can_flee().then_some(Message::Act(Action::Flee))),
                ]
                .spacing(10),
                row(supplies_row).spacing(8),
            ]
            .spacing(10)
            .into()
        }
        Some(Outcome::Won) => {
            let loot = battle.loot.iter().map(|item| item_name(item, 15));
            column![
                text("Victory!").size(28),
                text(if battle.loot.is_empty() {
                    format!("+{} XP · +{} gold", battle.monster.xp, battle.gold)
                } else {
                    format!("+{} XP · +{} gold · You found:", battle.monster.xp, battle.gold)
                })
                .size(14),
                text(
                    battle
                        .arena
                        .map_or(String::new(), |wave| format!("Wave {wave} beaten: the Pit pays a purse of {} gold", arena::prize(wave)))
                )
                .size(14),
                Column::with_children(loot).spacing(4).align_x(Center),
                button("Continue (Space)").padding(10).on_press(Message::Continue),
            ]
            .spacing(10)
            .align_x(Center)
            .width(Fill)
            .into()
        }
        Some(Outcome::Fled) => column![
            text("Escaped!").size(28),
            text(format!("You slip away from the {} and catch your breath.", battle.monster.name)).size(14),
            button("Return to map (Space)").padding(10).on_press(Message::Continue),
        ]
        .spacing(10)
        .align_x(Center)
        .width(Fill)
        .into(),
        // Nobody dies in the Pit.
        Some(Outcome::Lost) if battle.arena.is_some() => column![
            text("You yield!").size(28),
            text("The crowd groans, then cheers you anyway. A pair of burly moles haul you out of the Pit.").size(14),
            button("Climb out (Space)").padding(10).on_press(Message::ArenaYield),
        ]
        .spacing(10)
        .align_x(Center)
        .width(Fill)
        .into(),
        Some(Outcome::Lost) => {
            let mut choices = row![].spacing(12).align_y(Center);
            if can_load_save {
                choices = choices.push(
                    button(text(format!("Load last save (Slot {})", active_slot + 1)).size(15))
                        .padding([10, 18])
                        .on_press(Message::LoadSlot(active_slot)),
                );
            }
            let new_hero_style = if can_load_save { button::secondary } else { button::primary };
            choices =
                choices.push(button(text("Start a new hero").size(15)).padding([10, 18]).style(new_hero_style).on_press(Message::NewGame));
            column![text("Defeated...").size(28), text(format!("You won {wins} battle(s) before falling.")).size(14), choices,]
                .spacing(10)
                .align_x(Center)
                .width(Fill)
                .into()
        }
    };

    column![stage, row![hero_hud, monster_hud].spacing(12), log, controls,].spacing(12).into()
}

/// Compact battle HUD card for either the hero or the monster, framing the battle stage.
fn combatant_hud<'a>(name: String, subtitle: String, hp: u32, max_hp: u32, footer: Option<Element<'a, Message>>) -> Element<'a, Message> {
    let ratio = hp as f32 / max_hp as f32;
    let bar_color = hp_bar_color(ratio);

    let header = row![text(name).size(17), space::horizontal(), text(format!("HP {hp}/{max_hp}")).size(13)].align_y(Center);
    let mut content = column![
        header,
        progress_bar(0.0..=max_hp as f32, hp as f32).girth(9).style(rpg_bar(bar_color)),
        text(subtitle).size(12).color(Color::from_rgb8(0xd9, 0xcf, 0xbf)),
    ]
    .spacing(5)
    .width(Fill);
    if let Some(footer) = footer {
        content = content.push(footer);
    }
    panel(content)
}

// ============================================================================
// Shared pieces
// ============================================================================

const GOLD: Color = Color::from_rgb8(0xf5, 0xc5, 0x18);

fn gold_text<'a>(gold: u32, size: u32) -> Element<'a, Message> {
    text(format!("{gold} gold")).size(size).color(GOLD).into()
}

#[derive(Clone, Copy)]
enum ActionTone {
    Strike,
    Guard,
    Move,
    Supply,
}

fn rpg_action_button(tone: ActionTone) -> impl Fn(&Theme, button::Status) -> button::Style {
    let (base, hover, border) = match tone {
        ActionTone::Strike => (Color::from_rgb8(0x3a, 0x1a, 0x1d), Color::from_rgb8(0x52, 0x22, 0x27), Color::from_rgb8(0xb9, 0x43, 0x43)),
        ActionTone::Guard => (Color::from_rgb8(0x18, 0x29, 0x3d), Color::from_rgb8(0x21, 0x3a, 0x56), Color::from_rgb8(0x4f, 0x86, 0xbd)),
        ActionTone::Move => (Color::from_rgb8(0x31, 0x25, 0x17), Color::from_rgb8(0x47, 0x35, 0x20), Color::from_rgb8(0xa6, 0x7c, 0x3e)),
        ActionTone::Supply => (Color::from_rgb8(0x17, 0x2b, 0x26), Color::from_rgb8(0x20, 0x3d, 0x36), Color::from_rgb8(0x3e, 0x8c, 0x76)),
    };
    move |_: &Theme, status| match status {
        button::Status::Disabled => button::Style {
            background: Some(Color::from_rgb8(0x1b, 0x18, 0x16).into()),
            text_color: Color::from_rgb8(0x70, 0x67, 0x5d),
            border: iced::Border { color: Color::from_rgb8(0x3a, 0x33, 0x2c), width: 1.2, radius: 6.0.into() },
            ..button::Style::default()
        },
        button::Status::Hovered | button::Status::Pressed => button::Style {
            background: Some(hover.into()),
            text_color: Color::from_rgb8(0xff, 0xfa, 0xf0),
            border: iced::Border { color: border, width: 2.0, radius: 6.0.into() },
            ..button::Style::default()
        },
        button::Status::Active => button::Style {
            background: Some(base.into()),
            text_color: Color::from_rgb8(0xf3, 0xea, 0xd8),
            border: iced::Border { color: border, width: 1.5, radius: 6.0.into() },
            ..button::Style::default()
        },
    }
}

fn hp_bar_color(ratio: f32) -> Color {
    if ratio > 0.5 {
        Color::from_rgb8(0x2e, 0xb8, 0x57)
    } else if ratio > 0.2 {
        Color::from_rgb8(0xf5, 0x9e, 0x0b)
    } else {
        Color::from_rgb8(0xef, 0x44, 0x44)
    }
}

fn rpg_bar(fill: Color) -> impl Fn(&Theme) -> progress_bar::Style {
    move |_: &Theme| progress_bar::Style {
        background: Color::from_rgb8(0x12, 0x0f, 0x0d).into(),
        bar: fill.into(),
        border: iced::Border { color: Color::from_rgb8(0x4d, 0x40, 0x33), width: 1.0, radius: 4.0.into() },
    }
}

fn panel<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    // Warm dark-stone card with subtle bronze framing so panels look cohesive over maps and menus.
    container(content)
        .padding(14)
        .width(Fill)
        .style(|_| container::Style {
            background: Some(Color { a: 0.88, ..Color::from_rgb8(0x22, 0x1d, 0x19) }.into()),
            text_color: Some(Color::from_rgb8(0xf3, 0xea, 0xd8)),
            border: iced::Border { color: Color::from_rgb8(0x57, 0x47, 0x37), width: 1.5, radius: 7.0.into() },
            ..container::Style::default()
        })
        .into()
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
    text(format!("{} [{}]", item.name(), item.rarity().name())).size(size).color(rarity_color(item.rarity())).into()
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

#[cfg(test)]
mod tests {
    use super::*;
    use iced::keyboard::{Location, Modifiers};

    fn key_press(key: Key) -> keyboard::Event {
        keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
            location: Location::Standard,
            modifiers: Modifiers::empty(),
            text: None,
            repeat: false,
        }
    }

    #[test]
    fn battle_shortcuts_map_qwerty_and_numbers() {
        let cases = [
            ("q", Action::Attack),
            ("Q", Action::Attack),
            ("w", Action::PowerAttack),
            ("e", Action::Defend),
            ("r", Action::Advance),
            ("t", Action::Retreat),
            ("y", Action::Flee),
            ("1", Action::Potion),
            ("2", Action::Use(Supply::Whetstone)),
            ("3", Action::Use(Supply::IronbarkTonic)),
            ("4", Action::Use(Supply::StaminaDraught)),
            ("5", Action::Use(Supply::Antidote)),
        ];
        for (ch, expected) in cases {
            let msg = battle_key(key_press(Key::Character(ch.into())));
            assert!(matches!(msg, Some(Message::Act(act)) if act == expected), "key {ch:?}");
        }
        assert!(matches!(battle_key(key_press(Key::Named(Named::Space))), Some(Message::BattleConfirm)));
        assert!(matches!(battle_key(key_press(Key::Named(Named::Enter))), Some(Message::BattleConfirm)));
    }
}
