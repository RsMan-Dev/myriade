//! The rule `GIVE`: a player gives the entity an item it accepts; it heals, cures, or both. One rule for "an item that heals" (iron golem
//! ingot) and "an item that cures under an effect" (golden apple on a zombie villager under Weakness). Nothing here is about one species.
use crate::behaviours::convert_timer::{self, Converting};
use crate::cow::*;
use crate::effects::{self, Kind};
use crate::goals::*;
use crate::rules::{no_attrs, params, Rule};
use bevy_ecs::prelude::*;

/// A deferred conversion started by the item: the entity becomes `into` after `base + nextInt(spread)` ticks.
#[derive(Clone, Copy, Debug)]
pub struct Cure {
    pub into: &'static str,
    pub base: i32,
    pub spread: i32,
    /// The effect granted for the duration of the cure (level 0), and the entity event sent at the start.
    pub grants: Option<Kind>,
    pub event: u8,
}
#[derive(Clone, Copy, Debug)]
pub struct GiveParams {
    /// Accepted items: names or `#tags` (`items::is`).
    pub items: &'static [&'static str],
    /// The entity must carry this effect; it is removed by the gift.
    pub needs: Option<Kind>,
    /// When the item matches but `needs` is not met: the click is handled without consuming (vanilla `CONSUME`) instead of ignored.
    pub swallow: bool,
    /// Health given, and whether the gift is refused at full health.
    pub heal: f32,
    pub only_hurt: bool,
    pub cure: Option<Cure>,
    pub sound: Option<&'static str>,
    /// The sound's pitch is `1 + (a - b) * spread` with a, b in [0, 1).
    pub pitch_spread: f32,
}
impl GiveParams {
    pub const NONE: Self = Self { items: &[], needs: None, swallow: false, heal: 0.0, only_hurt: false, cure: None, sound: None, pitch_spread: 0.0 };
    /// `IronGolem.mobInteract`: an iron ingot heals 25 of an injured golem.
    pub const IRON_REPAIR: Self = Self { items: &["minecraft:iron_ingot"], heal: 25.0, only_hurt: true, sound: Some("minecraft:entity.iron_golem.repair"), pitch_spread: 0.2, ..Self::NONE };
    /// `ZombieVillager.mobInteract`: a golden apple under Weakness starts the cure (3600 + nextInt(2401) ticks, Strength meanwhile).
    pub const VILLAGER_CURE: Self = Self {
        items: &["minecraft:golden_apple"],
        needs: Some(Kind::Weakness),
        swallow: true,
        cure: Some(Cure { into: crate::species::lists::VILLAGER, base: 3600, spread: 2401, grants: Some(Kind::Strength), event: 16 }),
        ..Self::NONE
    };
}
/// The cure under way (rare: only while it lasts), with its count in `Converting`; `starter` is the player's uuid (`ConversionPlayer`).
#[derive(Component, Clone, Copy, Debug)]
#[component(storage = "SparseSet")]
pub struct Curing {
    pub into: &'static str,
    pub starter: Option<u128>,
}
pub static GIVE: Rule = Rule { name: "give_item", equip, attrs: no_attrs, interact };
/// A cure makes its entity a zombie villager: `ZombieVillagerData` is set at creation, as the vanilla constructor gives it (plains, and a
/// profession drawn among the registry's, `none` included: `initializeZombieVillagerData`, level 1). A read `VillagerData` replaces it.
fn equip(w: &mut World, e: Entity, p: &'static (dyn std::any::Any + Sync)) {
    if params::<GiveParams>(p).cure.is_none() || w.get::<crate::bridge::sync_a::ZombieVillagerData>(e).is_some() {
        return;
    }
    let job = w.get_mut::<crate::cow::Rng>(e).map_or(0, |mut r| r.next_int(crate::bridge::sync_a::PROFESSION_IDS.len() as i32));
    w.entity_mut(e).insert(crate::bridge::sync_a::ZombieVillagerData([2, job, 1]));
}

fn interact(w: &mut World, e: Entity, p: &'static (dyn std::any::Any + Sync), i: &crate::behaviours::Interaction) -> bool {
    let p = *params::<GiveParams>(p);
    if i.item == 0 || !p.items.iter().any(|n| crate::items::is(n, i.item)) {
        return false;
    }
    if w.get::<Curing>(e).is_some() {
        take_from_hand(w, i);
        return true;
    }
    if p.needs.is_some_and(|k| !effects::has(w, e, k)) {
        return p.swallow;
    }
    if p.only_hurt {
        let (Some(h), m) = (w.get::<Health>(e).map(|h| h.0), max_health(w, e)) else { return false };
        if h >= m {
            return false;
        }
    }
    if p.heal > 0.0 {
        let max = max_health(w, e);
        if let Some(mut h) = w.get_mut::<Health>(e) {
            h.0 = crate::rules::regen::healed(h.0, p.heal, max);
        }
        crate::bridge::view::mark(w, e);
    }
    if let Some(k) = p.needs {
        effects::remove(w, e, k);
    }
    if let Some(c) = p.cure {
        let ticks = c.base + with_rng(w, e, |r| r.next_int(c.spread)) as i32;
        let starter = crate::player_uuids::uuid_of(w, i.player);
        start_cure(w, e, c, ticks, starter);
    }
    if let Some(s) = p.sound {
        let (a, b) = with_rng(w, e, |r| (r.next_int(1000), r.next_int(1000)));
        let at = w.get::<Pos>(e).map_or([0.0; 3], |q| [q.0.x, q.0.y, q.0.z]);
        w.resource_mut::<Events>().host.sound(s, at, 1.0, 1.0 + (a - b) as f32 / 1000.0 * p.pitch_spread);
    }
    take_from_hand(w, i);
    true
}
/// `ZombieVillager.startConverting`: the count runs from `ticks`, Weakness goes, Strength lasts as long, the client shakes (event 16).
pub fn start_cure(w: &mut World, e: Entity, c: Cure, ticks: i32, starter: Option<u128>) {
    effects::remove(w, e, Kind::Weakness);
    if let Some(k) = c.grants {
        effects::add(w, e, k, (effects::difficulty(w) as i32 - 1).min(0), ticks);
    }
    let until = crate::cow::now_of(w, e) + ticks as u64;
    w.entity_mut(e).insert((Converting { until }, Curing { into: c.into, starter }));
    after(w, e, 1, cure_tick);
    w.resource_mut::<Events>().host.entity_event(e, c.event);
}
/// `ZombieVillager.tick`: the count drops by `getConversionProgress` each tick. `until` moves by `1 - progress`, so that `until - now` is
/// the count left, as in vanilla.
fn cure_tick(w: &mut World, e: Entity) {
    let Some(c) = w.get::<Converting>(e).copied() else { return };
    if w.get::<Curing>(e).is_none() {
        return;
    }
    let progress = convert_timer::cure_progress(w, e);
    let until = (c.until + 1).saturating_sub(progress as u64);
    if crate::rules::convert_timer::count_over(crate::cow::now_of(w, e), until) {
        finish_cure(w, e);
    } else {
        if let Some(mut t) = w.get_mut::<Converting>(e) {
            t.until = until;
        }
        after(w, e, 1, cure_tick);
    }
}
/// `ZombieVillager.finishConversion`: the villager keeps the type, profession, level and finalized flag of the zombie, and the equipment;
/// it is nauseous for 200 ticks, the level event 1027 sounds unless the zombie is silent, and the starter gets the cure criterion
/// (host event) and the reputation (`ZOMBIE_VILLAGER_CURED`: major +20, minor +25).
fn finish_cure(w: &mut World, e: Entity) {
    let Some(c) = w.get::<Curing>(e).copied() else { return };
    w.entity_mut(e).remove::<(Converting, Curing)>();
    let carried = crate::nbt_fields::creatures::carried_villager(w, e);
    let finalized = w.get::<crate::bridge::sync_a::VillagerFinalized>(e).is_some();
    let silent = w.get::<crate::behaviours::elder_curse::Silent>(e).is_some();
    let at = w.get::<Pos>(e).map(|p| [p.0.x.floor() as i32, p.0.y.floor() as i32, p.0.z.floor() as i32]);
    let Some(n) = crate::conversion::convert(w, e, c.into, crate::conversion::ConvertKeep::ALL) else { return };
    if let Some((variant, profession, level)) = carried
        && let Some(mut m) = w.get_mut::<crate::behaviours::trade_offers::Merchant>(n)
    {
        (m.variant, m.profession, m.level) = (variant, profession, level);
    }
    if finalized {
        w.entity_mut(n).insert(crate::bridge::sync_a::VillagerFinalized);
    }
    // `ZombieVillager.finishConversion`: `Villager.refreshBrain` after the profession is given.
    crate::brain::refresh(w, n);
    effects::add(w, n, Kind::Nausea, 0, 200);
    if let Some(at) = at.filter(|_| !silent) {
        w.resource_mut::<Events>().host.level_event(1027, at, 0);
    }
    if let Some(player) = c.starter.and_then(|u| crate::player_uuids::id_of(w, u)) {
        w.resource_mut::<Events>().host.cured_zombie_villager(n, player);
        crate::behaviours::gossip::add(w, n, player, crate::rules::gossip::Kind::MajorPositive, 20);
        crate::behaviours::gossip::add(w, n, player, crate::rules::gossip::Kind::MinorPositive, 25);
    }
}
/// One item leaves the player's hand: in the mirror (`Online`), and on the host by `HostEvent::HeldUsed`.
pub fn take_from_hand(w: &mut World, i: &crate::behaviours::Interaction) {
    if let Some(pl) = w.resource::<Online>().get(i.player) {
        let main = pl.main == i.item;
        let hand = Player { main: if main { 0 } else { pl.main }, off: if !main && pl.off == i.item { 0 } else { pl.off }, ..pl };
        w.resource_mut::<Online>().set(hand);
    }
    w.resource_mut::<Events>().host.held_used(i.player, i.item);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cow::Herd;
    use crate::goals::{Online, Player};
    use horizon_core::nbt::{Compound, JavaString, Tag};

    /// A zombie villager of a flat slab, awake, the player 1 holding a golden apple in hand.
    fn world() -> Option<(Herd, Entity)> {
        std::env::var_os("HORIZON_TEST_RESOURCES")?;
        let mut h = Herd::with_slab_awake(60, true, false);
        crate::goals::set_lazy_look(&mut h.world, false);
        let table = h.world.resource::<SpeciesTable>().0.clone();
        let sp = *table.iter().find(|s| s.name == "minecraft:zombie_villager").unwrap();
        let e = spawn_species(&mut h.world, &sp, 0.5, 0.5, 31);
        h.world.get_mut::<ActiveUntil>(e).unwrap().0 = u64::MAX;
        h.tick();
        crate::player_uuids::join(&mut h.world, 1, 7);
        let apple = crate::items::item_id("minecraft:golden_apple");
        h.world.resource_mut::<Online>().set(Player { id: 1, main: apple, ..Default::default() });
        Some((h, e))
    }

    /// A golden apple given by player 1 to a zombie villager under Weakness: the cure runs and its count is saved.
    #[test]
    fn golden_apple_under_weakness_starts_a_saved_cure() {
        let Some((mut h, e)) = world() else {
            eprintln!("skipped: HORIZON_TEST_RESOURCES unset");
            return;
        };
        crate::effects::add(&mut h.world, e, crate::effects::Kind::Weakness, 0, 6000);
        let apple = crate::items::item_id("minecraft:golden_apple");
        assert!(crate::goals::interact(&mut h.world, e, &crate::behaviours::Interaction { player: 1, item: apple }));
        let c = crate::nbt::save(&h.world, e).expect("saved");
        let Some(Tag::Int(left)) = c.get(&JavaString::from("ConversionTime")) else { panic!("ConversionTime absent") };
        assert!((3600..=6000).contains(left), "count {left}");
    }

    /// `ConversionTime:20` read from the NBT: the zombie villager becomes a villager within 25 ticks.
    #[test]
    fn a_saved_count_converts_within_25_ticks() {
        let Some((mut h, e)) = world() else {
            eprintln!("skipped: HORIZON_TEST_RESOURCES unset");
            return;
        };
        let mut patch = Compound::new();
        patch.insert("ConversionTime".into(), Tag::Int(20));
        assert!(crate::nbt::merge(&mut h.world, e, &patch));
        for _ in 0..25 {
            h.tick();
        }
        assert!(h.world.get_entity(e).is_err(), "the zombie villager is still there");
    }

    /// The trade registries of the vanilla data, as the host installs them (`TradeData`): the professions' names need them.
    fn trade_data(h: &mut Herd) {
        let root = std::path::PathBuf::from(std::env::var_os("HORIZON_TEST_RESOURCES").expect("HORIZON_TEST_RESOURCES"));
        let items = h.world.resource::<Level>().mw.0.items.expect("items");
        let defaults = horizon_world::item_defaults::read(&root).expect("item defaults");
        let enchantments: &'static horizon_items::enchant::Enchantments = Box::leak(Box::new(horizon_items::enchant::Enchantments::load(&root, &defaults).expect("enchantments")));
        let trades = myriade_engine_lib::merchant::Trades::load(&root, &horizon_world::loot::PackOverlay::NONE);
        h.world.insert_resource(crate::behaviours::trade_offers::TradeData { trades, items, enchantments, seed: 0x5EED, sequences: Default::default() });
    }

    /// A cured farmer is a farmer at the tick it converts (`finishConversion` copies the zombie's data), never a nitwit.
    #[test]
    fn a_cured_farmer_is_a_farmer_at_the_conversion_tick() {
        let Some((mut h, e)) = world() else {
            eprintln!("skipped: HORIZON_TEST_RESOURCES unset");
            return;
        };
        trade_data(&mut h);
        h.world.entity_mut(e).insert(crate::bridge::sync_a::ZombieVillagerData([2, 5, 1]));
        let mut patch = Compound::new();
        patch.insert("ConversionTime".into(), Tag::Int(20));
        assert!(crate::nbt::merge(&mut h.world, e, &patch));
        for _ in 0..25 {
            h.tick();
            if h.world.get_entity(e).is_err() {
                break;
            }
        }
        assert!(h.world.get_entity(e).is_err(), "the zombie villager is still there");
        let profs: Vec<u8> = h.world.query::<&crate::behaviours::trade_offers::Merchant>().iter(&h.world).map(|m| m.profession).collect();
        let names: Vec<String> = profs.iter().map(|&p| crate::behaviours::trade_offers::profession_name(&h.world, p)).collect();
        assert_eq!(names, ["minecraft:farmer"], "professions {profs:?} at the conversion tick");
    }

    /// A cured armorer under NoAI is an armorer 400 ticks later: no brain runs, the profession is kept (`finishConversion`).
    #[test]
    fn a_cured_armorer_stays_an_armorer() {
        let Some((mut h, e)) = world() else {
            eprintln!("skipped: HORIZON_TEST_RESOURCES unset");
            return;
        };
        trade_data(&mut h);
        h.world.entity_mut(e).insert((crate::bridge::sync_a::ZombieVillagerData([2, 1, 1]), crate::dragon::flight::NoAi));
        let mut patch = Compound::new();
        patch.insert("ConversionTime".into(), Tag::Int(20));
        assert!(crate::nbt::merge(&mut h.world, e, &patch));
        assert!(crate::nbt_fields::creatures::carried_villager(&h.world, e).is_some(), "carried profession unreadable");
        for _ in 0..400 {
            h.tick();
        }
        let profs: Vec<u8> = h.world.query::<&crate::behaviours::trade_offers::Merchant>().iter(&h.world).map(|m| m.profession).collect();
        let names: Vec<String> = profs.iter().map(|&p| crate::behaviours::trade_offers::profession_name(&h.world, p)).collect();
        assert!(names.iter().any(|n| n == "minecraft:armorer"), "professions {profs:?} named {names:?}");
    }

    /// `/summon zombie_villager` with a farmer `VillagerData`: the profession holds after ticks, and the save writes it back, with `Xp` 0.
    #[test]
    fn a_summoned_farmer_stays_a_farmer_and_saves_as_one() {
        let Some((mut h, _)) = world() else {
            eprintln!("skipped: HORIZON_TEST_RESOURCES unset");
            return;
        };
        trade_data(&mut h);
        let table = h.world.resource::<SpeciesTable>().0.clone();
        let sp = *table.iter().find(|s| s.name == "minecraft:zombie_villager").unwrap();
        let e = spawn_species(&mut h.world, &sp, 4.5, 4.5, 37);
        h.world.get_mut::<ActiveUntil>(e).unwrap().0 = u64::MAX;
        let mut data = Compound::new();
        data.insert("type".into(), Tag::String(JavaString::from("minecraft:plains")));
        data.insert("profession".into(), Tag::String(JavaString::from("minecraft:farmer")));
        data.insert("level".into(), Tag::Int(1));
        let mut patch = Compound::new();
        patch.insert("VillagerData".into(), Tag::Compound(data));
        assert!(crate::nbt::merge(&mut h.world, e, &patch));
        for _ in 0..5 {
            h.tick();
        }
        let d = h.world.get::<crate::bridge::sync_a::ZombieVillagerData>(e).expect("a zombie villager").0;
        assert_eq!(crate::bridge::sync_a::PROFESSION_IDS[d[1] as usize], "farmer", "profession after the ticks");
        let saved = crate::nbt::save(&h.world, e).expect("saved");
        let Some(Tag::Compound(v)) = saved.get(&JavaString::from("VillagerData")) else { panic!("no VillagerData in the save") };
        assert_eq!(v.get(&JavaString::from("profession")), Some(&Tag::String(JavaString::from("minecraft:farmer"))));
        assert_eq!(saved.get(&JavaString::from("Xp")), Some(&Tag::Int(0)));
    }

    #[test]
    fn a_summoned_zombie_villager_keeps_its_xp_into_the_cure() {
        let Some((mut h, e)) = world() else {
            eprintln!("skipped: HORIZON_TEST_RESOURCES unset");
            return;
        };
        trade_data(&mut h);
        h.world.entity_mut(e).insert(crate::bridge::sync_a::ZombieVillagerData([2, 5, 1]));
        let mut patch = Compound::new();
        patch.insert("ConversionTime".into(), Tag::Int(20));
        patch.insert("Xp".into(), Tag::Int(37));
        assert!(crate::nbt::merge(&mut h.world, e, &patch));
        let saved = crate::nbt::save(&h.world, e).expect("saved");
        assert_eq!(saved.get(&JavaString::from("Xp")), Some(&Tag::Int(37)), "saved experience");
        for _ in 0..25 {
            h.tick();
            if h.world.get_entity(e).is_err() {
                break;
            }
        }
        assert!(h.world.get_entity(e).is_err(), "the zombie villager is still there");
        let xp: Vec<i32> = h.world.query::<&crate::behaviours::trade_offers::Merchant>().iter(&h.world).map(|m| m.trade.xp).collect();
        assert_eq!(xp, [37], "the cured villager's experience");
    }
}
