//! The keys of the common state of every living entity (`Entity.saveWithoutId`, `LivingEntity`, `Mob`). `Pos`, `Motion`, `Air`, `Health` and
//! `id` are in `nbt::COMMON`. `CREATORS`: a key whose presence poses its component (registered by `nbt::register_creators`). `FIELDS`: a key
//! that applies only to an entity holding its component. Times stored as a tick are written as the ticks left.
use crate::behaviours::breed::Love;
use crate::behaviours::convert_in_water::Trigger;
use crate::behaviours::follow_mommy::{Bred, EatingHaystack};
use crate::behaviours::elder_curse::Silent;
use crate::behaviours::hurt_by::PlayerCreated;
use crate::glowing::Glowing;
use crate::invulnerable::Invulnerable;
use crate::behaviours::neutral_anger::Anger;
use crate::cow::{tag, now_of, Burning, Frozen, HurtAt, LastHurtBy, Yaw};
use crate::custom_name::Johnny;
use crate::despawn::{FromBucket, Persistent};
use crate::effects::{self, Effects, Kind, AMBIENT, HIDDEN};
use crate::nbt::{accept, owner, Field};
use crate::behaviours::stare_freeze::StareFreeze;
use crate::bridge::host_creaking::HeartLink;
use crate::spots::Home;
use bevy_ecs::prelude::*;
use horizon_core::nbt::{Compound, JavaString, Tag};
use std::borrow::Cow;

/// The keys that apply to an entity holding their component.
pub const FIELDS: &[Field] = &[
    Field { key: Cow::Borrowed("HurtTime"), write: write_hurt_time, read: read_hurt_time, accepts: accept::short, owner: Some(owner::<HurtAt>) },
    Field { key: Cow::Borrowed("HurtByTimestamp"), write: write_hurt_by, read: read_hurt_by, accepts: accept::int, owner: Some(owner::<LastHurtBy>) },
    Field { key: Cow::Borrowed("anger_end_time"), write: write_anger_end, read: read_anger_end, accepts: accept::long, owner: Some(owner::<Anger>) },
    Field { key: Cow::Borrowed("angry_at"), write: write_angry_at, read: read_angry_at, accepts: is_int_array, owner: Some(owner::<Anger>) },
    Field { key: Cow::Borrowed("home_pos"), write: write_heart_pos, read: read_heart_pos, accepts: is_block_pos, owner: Some(owner::<HeartLink>) },
    Field { key: Cow::Borrowed("FreezingTime"), write: write_freezing, read: read_freezing, accepts: accept::int, owner: Some(owner::<crate::behaviours::convert_in_water::Soak>) },
    Field { key: Cow::Borrowed("StrayConversionTime"), write: write_stray_conversion, read: read_stray_conversion, accepts: accept::int, owner: Some(owner::<crate::behaviours::convert_in_water::Soak>) },
    Field { key: Cow::Borrowed("CanPickUpLoot"), write: write_pick_up, read: read_pick_up, accepts: is_byte, owner: Some(owner::<crate::behaviours::item_pickup::Pickup>) },
];

/// `CanPickUpLoot`: a byte, the `picks_up` of the creature's `Pickup` (`Mob.canPickUpLoot`).
fn write_pick_up(w: &World, e: Entity, c: &mut Compound) {
    if let Some(p) = w.get::<crate::behaviours::item_pickup::Pickup>(e) {
        c.insert("CanPickUpLoot".into(), Tag::Byte(i8::from(p.picks_up)));
    }
}

fn read_pick_up(w: &mut World, e: Entity, t: &Tag) -> bool {
    let Tag::Byte(v) = t else { return false };
    set_pick_up(w, e, *v != 0);
    true
}

/// `Mob.readAdditionalSaveData`: a load without `CanPickUpLoot` sets it to false (`getBooleanOr(.., false)`), for a mob. Called by `nbt::load`.
/// A creature whose `Pickup` has `on_load` (the pillager) is set to true whatever the key read.
pub fn load_pick_up(w: &mut World, e: Entity, c: &Compound) {
    if w.get::<crate::behaviours::item_pickup::Pickup>(e).is_some_and(|p| p.on_load) {
        set_pick_up(w, e, true);
    } else if c.get(&JavaString::from("CanPickUpLoot")).is_none() && w.get::<crate::goals::GoalSet>(e).is_some() {
        set_pick_up(w, e, false);
    }
}

fn set_pick_up(w: &mut World, e: Entity, on: bool) {
    use crate::behaviours::item_pickup::{Params, Pickup};
    if let Some(mut p) = w.get_mut::<Pickup>(e) {
        p.picks_up = on;
    } else {
        let d = Params::DEFAULT;
        w.entity_mut(e).insert(Pickup { reach: d.reach, whole_stack: d.whole_stack, picks_up: on, on_load: d.on_load });
    }
}

/// The keys whose presence poses their component (`nbt::register_creators`).
pub const CREATORS: &[Field] = &[
    Field { key: Cow::Borrowed("Fire"), write: write_fire, read: read_fire, accepts: accept::short, owner: Some(owner::<Burning>) },
    Field { key: Cow::Borrowed("TicksFrozen"), write: write_frozen, read: read_frozen, accepts: accept::int, owner: Some(owner::<Frozen>) },
    Field { key: Cow::Borrowed("InLove"), write: write_love, read: read_love, accepts: accept::int, owner: Some(owner::<Love>) },
    Field { key: Cow::Borrowed("InWaterTime"), write: write_in_water, read: read_in_water, accepts: accept::int, owner: Some(owner::<crate::behaviours::convert_in_water::Soak>) },
    Field { key: Cow::Borrowed("InWaterTime"), write: write_in_water, read: read_in_water, accepts: accept::int, owner: None },
    Field { key: Cow::Borrowed("DrownedConversionTime"), write: write_conversion, read: read_conversion, accepts: accept::int, owner: Some(owner::<crate::behaviours::convert_in_water::Soak>) },
    Field { key: Cow::Borrowed("PersistenceRequired"), write: write_persistent, read: read_persistent, accepts: is_byte, owner: None },
    Field { key: Cow::Borrowed("FromBucket"), write: write_from_bucket, read: read_from_bucket, accepts: is_byte, owner: None },
    Field { key: Cow::Borrowed("Rotation"), write: write_rotation, read: read_rotation, accepts: is_list, owner: Some(owner::<Yaw>) },
    Field { key: Cow::Borrowed("Silent"), write: write_silent, read: read_silent, accepts: is_byte, owner: Some(owner::<Silent>) },
    Field { key: Cow::Borrowed("Glowing"), write: write_glowing, read: read_glowing, accepts: is_byte, owner: Some(owner::<Glowing>) },
    Field { key: Cow::Borrowed("Invulnerable"), write: write_invulnerable, read: read_invulnerable, accepts: is_byte, owner: Some(owner::<Invulnerable>) },
    Field { key: Cow::Borrowed("PlayerCreated"), write: write_player_created, read: read_player_created, accepts: is_byte, owner: Some(owner::<PlayerCreated>) },
    Field { key: Cow::Borrowed("Johnny"), write: write_johnny, read: read_johnny, accepts: is_byte, owner: Some(owner::<Johnny>) },
    Field { key: Cow::Borrowed("Bred"), write: write_bred, read: read_bred, accepts: is_byte, owner: Some(owner::<Bred>) },
    Field { key: Cow::Borrowed("EatingHaystack"), write: write_eating_haystack, read: read_eating_haystack, accepts: is_byte, owner: Some(owner::<EatingHaystack>) },
    Field { key: Cow::Borrowed("home_pos"), write: write_home_pos, read: read_home_pos, accepts: is_block_pos, owner: Some(owner::<Home>) },
    Field { key: Cow::Borrowed("home_radius"), write: write_home_radius, read: read_home_radius, accepts: accept::int, owner: Some(owner::<Home>) },
    Field { key: Cow::Borrowed("active_effects"), write: write_effects, read: read_effects, accepts: is_list, owner: Some(owner::<Effects>) },
];

/// The free keys of common state whose default is the game's: loaded equal to it, they are dropped (`drop_default`).
pub const DEFAULTS: &[(&str, fn() -> Tag)] = &[
    ("Rotation", zero_rotation),
    ("OnGround", zero_byte),
    ("Invulnerable", zero_byte),
    ("PortalCooldown", zero_int),
    ("fall_distance", zero_double),
    ("Fire", zero_short),
];

/// What a living creature's save writes when its state is at the game's default (`LivingEntity` and `Mob.addAdditionalSaveData` write these
/// whatever their value): written only when no field of the entity gave the key. `NoGravity`, `Glowing` and `TicksFrozen` are not here:
/// `Entity.saveWithoutId` writes them only when set.
pub const LIVING_DEFAULTS: &[(&str, fn() -> Tag)] = &[
    ("AbsorptionAmount", zero_float),
    ("DeathTime", zero_short),
    ("HurtTime", zero_short),
    ("FallFlying", zero_byte),
    ("current_impulse_context_reset_grace_time", zero_int),
    ("attributes", empty_list),
    ("Brain", empty_brain),
];

/// What a `Mob` (a creature with goals) writes on top: `Mob.addAdditionalSaveData`.
pub const MOB_DEFAULTS: &[(&str, fn() -> Tag)] = &[("LeftHanded", zero_byte), ("CanPickUpLoot", zero_byte), ("PersistenceRequired", zero_byte)];

/// What a class of creature saves at the game's default, chosen by the class bits of its species (`cow::tag`), never by name: written only
/// when no field of the entity gave the key; a free key equal to it is dropped on load. `gate` lets a state the ecs does hold keep its place.
pub struct Tagged {
    pub tag: u32,
    pub key: &'static str,
    pub default: fn() -> Tag,
    pub gate: fn(&World, Entity) -> bool,
}

fn always(_: &World, _: Entity) -> bool {
    true
}
/// A horse without an owner (a tamed one saves its own `Tame`).
fn untamed(w: &World, e: Entity) -> bool {
    w.get::<crate::cow::SpeciesId>(e).is_none_or(|id| crate::cow::tags_of_id(*id) & tag::CAMEL == 0) && w.get::<crate::tame::Owner>(e).is_none_or(|o| o.0.is_none()) && w.get::<crate::spring_trap::Tamed>(e).is_none()
}

/// A fish whose whole `Variant` is held (`WholeVariant`, drawn) saves it through its field; one never drawn saves the default.
fn no_whole_variant(w: &World, e: Entity) -> bool {
    w.get::<crate::behaviours::spawn_draw::WholeVariant>(e).is_none()
}

pub const TAGGED_DEFAULTS: &[Tagged] = &[
    Tagged { tag: tag::AGEING, key: "Age", default: zero_int, gate: always },
    Tagged { tag: tag::AGEING, key: "AgeLocked", default: zero_byte, gate: always },
    Tagged { tag: tag::FORCED_AGE, key: "ForcedAge", default: zero_int, gate: always },
    Tagged { tag: tag::ANIMAL, key: "InLove", default: zero_int, gate: always },
    Tagged { tag: tag::EQUINE, key: "Tame", default: zero_byte, gate: untamed },
    Tagged { tag: tag::CAMEL, key: "Tame", default: one_byte, gate: always },
    Tagged { tag: tag::EQUINE, key: "Bred", default: zero_byte, gate: always },
    Tagged { tag: tag::EQUINE, key: "EatingHaystack", default: zero_byte, gate: always },
    Tagged { tag: tag::CHESTED, key: "ChestedHorse", default: zero_byte, gate: always },
    Tagged { tag: tag::ZOMBIE, key: "CanBreakDoors", default: zero_byte, gate: always },
    Tagged { tag: tag::ZOMBIE, key: "InWaterTime", default: minus_one, gate: always },
    Tagged { tag: tag::ZOMBIE, key: "DrownedConversionTime", default: minus_one, gate: always },
    Tagged { tag: tag::BABY_FLAG, key: "IsBaby", default: zero_byte, gate: always },
    Tagged { tag: tag::RAIDER, key: "CanJoinRaid", default: zero_byte, gate: always },
    Tagged { tag: tag::RAIDER, key: "PatrolLeader", default: zero_byte, gate: always },
    Tagged { tag: tag::RAIDER, key: "Patrolling", default: zero_byte, gate: always },
    Tagged { tag: tag::RAIDER, key: "Wave", default: zero_int, gate: always },
    Tagged { tag: tag::PICKS_UP, key: "CanPickUpLoot", default: one_byte, gate: always },
    Tagged { tag: tag::ANGER_ZERO, key: "anger_end_time", default: minus_one_long, gate: anger_end_unset },
    Tagged { tag: tag::ANGER_ZERO, key: "anger_end_time", default: zero_long, gate: always },
    Tagged { tag: tag::ANGER_UNSET, key: "anger_end_time", default: minus_one_long, gate: always },
    Tagged { tag: tag::TADPOLE, key: "FromBucket", default: one_byte, gate: always },
    Tagged { tag: tag::BUCKETABLE, key: "FromBucket", default: zero_byte, gate: always },
    Tagged { tag: tag::SCREAMER, key: "IsScreamingGoat", default: zero_byte, gate: always },
    Tagged { tag: tag::TROPICAL, key: "Variant", default: zero_int, gate: no_whole_variant },
];

/// The tagged defaults that apply to the entity (its species' class bits and the gate).
pub fn tagged_of(w: &World, e: Entity) -> impl Iterator<Item = &'static Tagged> + '_ {
    let bits = w.get::<crate::cow::SpeciesId>(e).map_or(0, |id| crate::cow::tags_of_id(*id));
    TAGGED_DEFAULTS.iter().filter(move |t| bits & t.tag != 0 && (t.gate)(w, e))
}

fn zero_long() -> Tag {
    Tag::Long(0)
}
fn minus_one_long() -> Tag {
    Tag::Long(-1)
}
fn one_byte() -> Tag {
    Tag::Byte(1)
}
fn minus_one() -> Tag {
    Tag::Int(-1)
}

fn zero_rotation() -> Tag {
    Tag::List(vec![Tag::Float(0.0f32.to_bits()), Tag::Float(0.0f32.to_bits())])
}

fn zero_short() -> Tag {
    Tag::Short(0)
}
fn empty_list() -> Tag {
    Tag::List(Vec::new())
}
fn empty_brain() -> Tag {
    Tag::compound([("memories", Tag::Compound(Default::default()))])
}
fn zero_byte() -> Tag {
    Tag::Byte(0)
}
fn zero_int() -> Tag {
    Tag::Int(0)
}
fn zero_double() -> Tag {
    Tag::Double(0.0f64.to_bits())
}
fn zero_float() -> Tag {
    Tag::Float(0.0f32.to_bits())
}

/// True when `key` has a default in `DEFAULTS` and `t` equals it.
pub fn drop_default(key: &str, t: &Tag) -> bool {
    DEFAULTS.iter().any(|(k, d)| *k == key && d() == *t)
}

/// True when `key` has a default that `e` writes (`DEFAULTS`, and the tables of a living creature or a mob when it is one) and `t` equals it:
/// the free key is then not kept, the save writes it again.
pub fn drop_default_of(w: &World, e: Entity, key: &str, t: &Tag) -> bool {
    // A key the species' class gives its own default is judged against that one only.
    if let Some(d) = tagged_of(w, e).find(|d| d.key == key) {
        return (d.default)() == *t;
    }
    let living = w.get::<crate::cow::Health>(e).is_some().then_some(LIVING_DEFAULTS);
    let mob = w.get::<crate::goals::GoalSet>(e).is_some().then_some(MOB_DEFAULTS);
    DEFAULTS.iter().chain(living.into_iter().flatten()).chain(mob.into_iter().flatten()).any(|(k, d)| *k == key && d() == *t)
}

fn is_byte(t: &Tag) -> bool {
    matches!(t, Tag::Byte(_))
}

fn is_list(t: &Tag) -> bool {
    matches!(t, Tag::List(_))
}

/// A block position: an int array of three.
fn is_block_pos(t: &Tag) -> bool {
    matches!(t, Tag::IntArray(v) if v.len() == 3)
}

fn is_int_array(t: &Tag) -> bool {
    matches!(t, Tag::IntArray(_))
}

/// `Fire`: the signed ticks left on fire (a short), from `Burning.until`; a negative count is kept as `until` before now.
fn write_fire(w: &World, e: Entity, c: &mut Compound) {
    let Some(b) = w.get::<Burning>(e) else { return };
    let left = b.until - now_of(w, e) as i64;
    c.insert("Fire".into(), Tag::Short(left.clamp(i16::MIN as i64, i16::MAX as i64) as i16));
}

/// Zero ticks: `Burning` goes. A negative count is an `until` already past (`Entity.clearFire` keeps it).
fn read_fire(w: &mut World, e: Entity, t: &Tag) -> bool {
    let Tag::Short(v) = t else { return false };
    if *v == 0 {
        w.entity_mut(e).remove::<Burning>();
    } else {
        let now = now_of(w, e);
        let already = w.get::<Burning>(e).is_some();
        w.entity_mut(e).insert(Burning { until: now as i64 + *v as i64 });
        // `Entity.baseTick` hurts on the ticks where the remaining fire is a multiple of 20: the burn is a deadline of the wheel.
        if !already {
            crate::cow::arm_at(w, e, now + if *v % 20 == 0 { 1 } else { 20 }, crate::cow::Due::Burn);
        }
    }
    true
}

fn write_frozen(w: &World, e: Entity, c: &mut Compound) {
    if let Some(f) = w.get::<Frozen>(e).filter(|f| f.0 > 0) {
        c.insert("TicksFrozen".into(), Tag::Int(f.0));
    }
}

fn read_frozen(w: &mut World, e: Entity, t: &Tag) -> bool {
    let Tag::Int(v) = t else { return false };
    if *v > 0 {
        w.entity_mut(e).insert((Frozen(*v), crate::cow::Thawing));
    } else {
        w.entity_mut(e).remove::<Frozen>();
    }
    true
}

/// `InLove`: the ticks left in love (an int), from `Love` (the tick it ends at).
fn write_love(w: &World, e: Entity, c: &mut Compound) {
    let Some(l) = w.get::<Love>(e) else { return };
    let left = l.0.saturating_sub(now_of(w, e));
    c.insert("InLove".into(), Tag::Int(i32::try_from(left).unwrap_or(i32::MAX)));
}

fn read_love(w: &mut World, e: Entity, t: &Tag) -> bool {
    let Tag::Int(v) = t else { return false };
    let left = u64::try_from(*v).unwrap_or(0);
    if left == 0 {
        w.entity_mut(e).remove::<Love>();
    } else {
        let until = now_of(w, e) + left;
        w.entity_mut(e).insert(Love(until));
    }
    true
}

/// `InWaterTime` / `DrownedConversionTime` (`Zombie`'s conversion tracker): a count in progress, from `convert_in_water::Soaking`. A zombie
/// with no count (a Drowned, whose tracker never ticks) saves no affliction (`convert_in_water::affliction_without_count`).
fn write_in_water(w: &World, e: Entity, c: &mut Compound) {
    let soaked = match crate::behaviours::convert_in_water::saved(w, e) {
        Some((soaked, _)) => soaked,
        None if w.get::<crate::cow::SpeciesId>(e).is_some_and(|id| crate::cow::tags_of_id(*id) & tag::ZOMBIE != 0) => {
            crate::behaviours::convert_in_water::affliction_without_count(w, e)
        }
        None => return,
    };
    c.insert("InWaterTime".into(), Tag::Int(soaked));
}
fn write_conversion(w: &World, e: Entity, c: &mut Compound) {
    if let Some((_, left)) = crate::behaviours::convert_in_water::saved(w, e) {
        c.insert("DrownedConversionTime".into(), Tag::Int(left));
    }
}
fn read_in_water(w: &mut World, e: Entity, t: &Tag) -> bool {
    let Tag::Int(v) = t else { return false };
    if *v > 0 && w.get::<crate::behaviours::convert_in_water::Soaking>(e).is_none() {
        crate::behaviours::convert_in_water::resume(w, e, false, *v);
    }
    true
}
fn read_conversion(w: &mut World, e: Entity, t: &Tag) -> bool {
    let Tag::Int(v) = t else { return false };
    if *v >= 0 {
        crate::behaviours::convert_in_water::resume(w, e, true, *v);
    }
    true
}

/// `FreezingTime` / `StrayConversionTime` (`Skeleton.freezingTracker`): the powder snow count, -1 when none runs; only a count of that trigger.
fn write_freezing(w: &World, e: Entity, c: &mut Compound) {
    if let Some((a, _)) = crate::behaviours::convert_in_water::tracker_saved(w, e, Trigger::Powder) {
        c.insert("FreezingTime".into(), Tag::Int(a));
    }
}
fn write_stray_conversion(w: &World, e: Entity, c: &mut Compound) {
    if let Some((_, b)) = crate::behaviours::convert_in_water::tracker_saved(w, e, Trigger::Powder) {
        c.insert("StrayConversionTime".into(), Tag::Int(b));
    }
}
fn read_freezing(w: &mut World, e: Entity, t: &Tag) -> bool {
    let Tag::Int(v) = t else { return false };
    crate::behaviours::convert_in_water::load_tracker(w, e, Trigger::Powder, false, *v);
    true
}
fn read_stray_conversion(w: &mut World, e: Entity, t: &Tag) -> bool {
    let Tag::Int(v) = t else { return false };
    crate::behaviours::convert_in_water::load_tracker(w, e, Trigger::Powder, true, *v);
    true
}

/// `PersistenceRequired`: a byte, written as 1 by a mob the world keeps (`Persistent`); 0 takes the marker away.
fn write_persistent(w: &World, e: Entity, c: &mut Compound) {
    if w.get::<Persistent>(e).is_some() {
        c.insert("PersistenceRequired".into(), Tag::Byte(1));
    }
}

fn read_persistent(w: &mut World, e: Entity, t: &Tag) -> bool {
    let Tag::Byte(v) = t else { return false };
    if *v == 0 {
        w.entity_mut(e).remove::<Persistent>();
    } else {
        w.entity_mut(e).insert(Persistent);
    }
    true
}

/// `FromBucket`: a byte, written as 1 by a creature out of a bucket (`FromBucket`); 0 takes the marker away.
fn write_from_bucket(w: &World, e: Entity, c: &mut Compound) {
    if w.get::<FromBucket>(e).is_some() {
        c.insert("FromBucket".into(), Tag::Byte(1));
    }
}

fn read_from_bucket(w: &mut World, e: Entity, t: &Tag) -> bool {
    let Tag::Byte(v) = t else { return false };
    if *v == 0 {
        w.entity_mut(e).remove::<FromBucket>();
    } else {
        w.entity_mut(e).insert(FromBucket);
    }
    true
}

/// The pitch a loaded `Rotation` carried when it is not 0 (a creature's own pitch is not modelled): kept to be written back.
#[derive(Component, Clone, Copy, Debug)]
#[component(storage = "SparseSet")]
pub struct Pitch(pub f32);

/// `Rotation`: [yaw, pitch] as floats; the pitch is the one loaded (`Pitch`, only when not 0), else 0.
fn write_rotation(w: &World, e: Entity, c: &mut Compound) {
    let Some(y) = w.get::<Yaw>(e) else { return };
    let pitch = w.get::<Pitch>(e).map_or(0.0, |p| p.0);
    c.insert("Rotation".into(), Tag::List(vec![Tag::Float(y.0.to_bits()), Tag::Float(pitch.to_bits())]));
}

fn read_rotation(w: &mut World, e: Entity, t: &Tag) -> bool {
    let Tag::List(l) = t else { return false };
    let [Tag::Float(yaw), Tag::Float(pitch)] = l.as_slice() else { return false };
    let pitch = f32::from_bits(*pitch);
    let mut em = w.entity_mut(e);
    em.insert(Yaw(f32::from_bits(*yaw)));
    if pitch == 0.0 {
        em.remove::<Pitch>();
    } else {
        em.insert(Pitch(pitch));
    }
    true
}

/// `Silent`: a byte, 1 while the marker is there.
/// `IronGolem.addAdditionalSaveData`: `PlayerCreated` as a byte, 1 while the player built the golem.
fn write_player_created(w: &World, e: Entity, c: &mut Compound) {
    if w.get::<PlayerCreated>(e).is_some() {
        c.insert("PlayerCreated".into(), Tag::Byte(1));
    }
}

fn read_player_created(w: &mut World, e: Entity, t: &Tag) -> bool {
    let Tag::Byte(v) = t else { return false };
    crate::behaviours::hurt_by::set_player_created(w, e, *v != 0);
    true
}

/// `Vindicator.addAdditionalSaveData`: `Johnny` as a byte, written only when the vindicator is named Johnny.
fn write_johnny(w: &World, e: Entity, c: &mut Compound) {
    if w.get::<Johnny>(e).is_some() {
        c.insert("Johnny".into(), Tag::Byte(1));
    }
}

fn read_johnny(w: &mut World, e: Entity, t: &Tag) -> bool {
    let Tag::Byte(v) = t else { return false };
    if *v == 0 {
        w.entity_mut(e).remove::<Johnny>();
    } else {
        w.entity_mut(e).insert(Johnny);
    }
    true
}

fn write_silent(w: &World, e: Entity, c: &mut Compound) {
    if w.get::<Silent>(e).is_some() {
        c.insert("Silent".into(), Tag::Byte(1));
    }
}

/// `Entity.setGlowingTag`: a byte, 1 while the entity glows.
fn write_glowing(w: &World, e: Entity, c: &mut Compound) {
    if w.get::<Glowing>(e).is_some() {
        c.insert("Glowing".into(), Tag::Byte(1));
    }
}

fn read_glowing(w: &mut World, e: Entity, t: &Tag) -> bool {
    let Tag::Byte(v) = t else { return false };
    if *v == 0 {
        w.entity_mut(e).remove::<Glowing>();
    } else {
        w.entity_mut(e).insert(Glowing);
    }
    true
}

/// `Entity.invulnerable`: a byte, 1 while the entity is invulnerable.
fn write_invulnerable(w: &World, e: Entity, c: &mut Compound) {
    if w.get::<Invulnerable>(e).is_some() {
        c.insert("Invulnerable".into(), Tag::Byte(1));
    }
}

fn read_invulnerable(w: &mut World, e: Entity, t: &Tag) -> bool {
    let Tag::Byte(v) = t else { return false };
    if *v == 0 {
        w.entity_mut(e).remove::<Invulnerable>();
    } else {
        w.entity_mut(e).insert(Invulnerable);
    }
    true
}

/// `AbstractHorse.bred`: a byte, 1 once the horse was bred.
fn write_bred(w: &World, e: Entity, c: &mut Compound) {
    if w.get::<Bred>(e).is_some() {
        c.insert("Bred".into(), Tag::Byte(1));
    }
}

fn read_bred(w: &mut World, e: Entity, t: &Tag) -> bool {
    let Tag::Byte(v) = t else { return false };
    if *v == 0 {
        w.entity_mut(e).remove::<Bred>();
    } else {
        w.entity_mut(e).insert(Bred);
    }
    true
}

/// `AbstractHorse.isEating` (the haystack): a byte, 1 while the foal eats.
fn write_eating_haystack(w: &World, e: Entity, c: &mut Compound) {
    if w.get::<EatingHaystack>(e).is_some() {
        c.insert("EatingHaystack".into(), Tag::Byte(1));
    }
}

fn read_eating_haystack(w: &mut World, e: Entity, t: &Tag) -> bool {
    let Tag::Byte(v) = t else { return false };
    if *v == 0 {
        w.entity_mut(e).remove::<EatingHaystack>();
    } else {
        w.entity_mut(e).insert(EatingHaystack);
    }
    true
}

fn read_silent(w: &mut World, e: Entity, t: &Tag) -> bool {
    let Tag::Byte(v) = t else { return false };
    if *v == 0 {
        w.entity_mut(e).remove::<Silent>();
    } else {
        w.entity_mut(e).insert(Silent);
    }
    true
}

/// `home_pos`: the centre of `Home` as an int array. A read keeps the radius it has.
fn write_home_pos(w: &World, e: Entity, c: &mut Compound) {
    let Some(h) = w.get::<Home>(e) else { return };
    c.insert("home_pos".into(), Tag::IntArray(h.center.to_vec()));
}

fn read_home_pos(w: &mut World, e: Entity, t: &Tag) -> bool {
    let Tag::IntArray(v) = t else { return false };
    let [x, y, z] = v.as_slice() else { return false };
    // A creaking (it stares) keeps its heart there, not a home with a radius.
    if w.get::<Home>(e).is_none() && w.get::<StareFreeze>(e).is_some() {
        return read_heart_pos(w, e, t);
    }
    let radius = w.get::<Home>(e).map_or(0, |h| h.radius);
    w.entity_mut(e).insert(Home { center: [*x, *y, *z], radius });
    true
}

/// `home_pos` of a creaking: the heart it protects, as an int array (`Creaking.homePos`).
fn write_heart_pos(w: &World, e: Entity, c: &mut Compound) {
    let Some(l) = w.get::<HeartLink>(e) else { return };
    c.insert("home_pos".into(), Tag::IntArray(l.pos.to_vec()));
}

fn read_heart_pos(w: &mut World, e: Entity, t: &Tag) -> bool {
    let Tag::IntArray(v) = t else { return false };
    let [x, y, z] = v.as_slice() else { return false };
    let link = w.get::<HeartLink>(e).copied().unwrap_or(HeartLink { pos: [0; 3], stuck: 0, tearing_down: false });
    let guard = w.get::<crate::damage_link::DamageLink>(e).copied().unwrap_or_default();
    w.entity_mut(e).insert((HeartLink { pos: [*x, *y, *z], ..link }, guard));
    // `Creaking.tick` checks the heart: asked at the load (and again when it wakes or the heart's block changes).
    crate::bridge::host_creaking::ask_heart(w, e);
    true
}

/// A removal of the key `home_pos` of a creaking (`/data remove`): the link and its damage guard go. False when `e` has no link.
pub fn remove_heart_key(w: &mut World, e: Entity, key: &str) -> bool {
    if key != "home_pos" || w.get::<HeartLink>(e).is_none() {
        return false;
    }
    crate::bridge::host_creaking::unlink(w, e);
    true
}

/// `home_radius`: the radius of `Home`, an int. A read keeps the centre it has.
fn write_home_radius(w: &World, e: Entity, c: &mut Compound) {
    let Some(h) = w.get::<Home>(e) else { return };
    c.insert("home_radius".into(), Tag::Int(h.radius));
}

fn read_home_radius(w: &mut World, e: Entity, t: &Tag) -> bool {
    let Tag::Int(v) = t else { return false };
    let center = w.get::<Home>(e).map_or([0; 3], |h| h.center);
    w.entity_mut(e).insert(Home { center, radius: *v });
    true
}

/// `HurtTime`: the ticks of invulnerability left (a short): `HurtAt` gives 10 from its tick. Zero leaves `HurtAt` as it is.
fn write_hurt_time(w: &World, e: Entity, c: &mut Compound) {
    let Some(h) = w.get::<HurtAt>(e).filter(|h| h.at != 0 || h.last != 0.0) else { return };
    let left = (h.at + 10).saturating_sub(now_of(w, e));
    c.insert("HurtTime".into(), Tag::Short(i16::try_from(left).unwrap_or(i16::MAX)));
}

fn read_hurt_time(w: &mut World, e: Entity, t: &Tag) -> bool {
    let Tag::Short(v) = t else { return false };
    let left = u64::try_from(*v).unwrap_or(0);
    if left > 0 {
        let at = (now_of(w, e) + 10).saturating_sub(left);
        let last = w.get::<HurtAt>(e).map_or(0.0, |h| h.last);
        w.entity_mut(e).insert(HurtAt { at, last });
    }
    true
}

/// `HurtByTimestamp`: the tick of the last hurt by a mob (an int), the `at` of `LastHurtBy`.
fn write_hurt_by(w: &World, e: Entity, c: &mut Compound) {
    if let Some(l) = w.get::<LastHurtBy>(e) {
        c.insert("HurtByTimestamp".into(), Tag::Int(i32::try_from(l.at).unwrap_or(i32::MAX)));
    }
}

fn read_hurt_by(w: &mut World, e: Entity, t: &Tag) -> bool {
    let Tag::Int(v) = t else { return false };
    if let Some(mut l) = w.get_mut::<LastHurtBy>(e) {
        l.at = u64::try_from(*v).unwrap_or(0);
    }
    true
}

/// The end of an anger that was never set or was stopped (`NeutralMob.stopBeingAngry`): a creature that holds it saves -1L.
#[derive(Component, Clone, Copy, Debug)]
pub struct AngerEndUnset;

fn anger_end_unset(w: &World, e: Entity) -> bool {
    w.get::<AngerEndUnset>(e).is_some()
}

/// `anger_end_time`: the end of the anger countdown (a long), the `until` of `Anger` (own time, as the rest of the component).
fn write_anger_end(w: &World, e: Entity, c: &mut Compound) {
    if let Some(a) = w.get::<Anger>(e) {
        // A bee or a wolf holds -1 until an anger sets the end (synched data default); so does a calm creature with the marker.
        let unset = a.until == 0 && (anger_end_unset(w, e) || w.get::<crate::cow::SpeciesId>(e).is_some_and(|id| crate::cow::tags_of_id(*id) & tag::ANGER_UNSET != 0));
        c.insert("anger_end_time".into(), Tag::Long(if unset { -1 } else { a.until as i64 }));
    }
}

fn read_anger_end(w: &mut World, e: Entity, t: &Tag) -> bool {
    let Tag::Long(v) = t else { return false };
    if let Some(mut a) = w.get_mut::<Anger>(e) {
        a.until = u64::try_from(*v).unwrap_or(0);
    }
    true
}

/// `AngryAt`: the uuid of whom the anger is for (`NeutralMob.addPersistentAngerSaveData`): a player's from the table, an entity's from its uuid.
fn write_angry_at(w: &World, e: Entity, c: &mut Compound) {
    let Some(a) = w.get::<Anger>(e) else { return };
    let uuid = match a.at {
        Some(crate::targeting::Who::Player(id)) => crate::player_uuids::uuid_of(w, id),
        Some(crate::targeting::Who::Entity(h)) => w.get::<crate::bridge::uuids::EntityUuid>(h).map(|u| u.0),
        None => None,
    };
    if let Some(u) = uuid {
        c.insert("angry_at".into(), Tag::IntArray(crate::bridge::uuids::to_words(u).to_vec()));
    }
}
/// Reads the uuid back to the player or entity it names; a player who has not joined yet is waited for (`Slot::Anger`).
fn read_angry_at(w: &mut World, e: Entity, t: &Tag) -> bool {
    let Tag::IntArray(v) = t else { return false };
    let Ok(words) = <[i32; 4]>::try_from(v.as_slice()) else { return false };
    let uuid = crate::bridge::uuids::from_words(words);
    let who = match crate::player_uuids::id_of(w, uuid) {
        Some(id) => Some(crate::targeting::Who::Player(id)),
        None => match crate::bridge::uuids::entity_by_uuid(w, words) {
            Some(h) => Some(crate::targeting::Who::Entity(h)),
            None => {
                crate::player_uuids::wait(w, uuid, e, crate::player_uuids::Slot::Anger);
                None
            }
        },
    };
    if let Some(mut a) = w.get_mut::<Anger>(e) {
        a.at = who;
    }
    true
}

/// The effect names of the game, as the NBT `id` takes them.
fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Speed => "minecraft:speed",
        Kind::Slowness => "minecraft:slowness",
        Kind::Weakness => "minecraft:weakness",
        Kind::Poison => "minecraft:poison",
        Kind::Wither => crate::species::lists::WITHER_EFFECT,
        Kind::Regeneration => "minecraft:regeneration",
        Kind::FireResistance => "minecraft:fire_resistance",
        Kind::WaterBreathing => "minecraft:water_breathing",
        Kind::Invisibility => "minecraft:invisibility",
        Kind::Levitation => "minecraft:levitation",
        Kind::Hunger => "minecraft:hunger",
        Kind::MiningFatigue => "minecraft:mining_fatigue",
        Kind::Blindness => "minecraft:blindness",
        Kind::JumpBoost => "minecraft:jump_boost",
        Kind::Glowing => "minecraft:glowing",
        Kind::Weaving => "minecraft:weaving",
        Kind::Strength => "minecraft:strength",
        Kind::Resistance => "minecraft:resistance",
        Kind::Infested => "minecraft:infested",
        Kind::Absorption => "minecraft:absorption",
        Kind::HealthBoost => "minecraft:health_boost",
        Kind::ConduitPower => "minecraft:conduit_power",
        Kind::BreathOfTheNautilus => "minecraft:breath_of_the_nautilus",
        Kind::SlowFalling => "minecraft:slow_falling",
        Kind::Haste => "minecraft:haste",
        Kind::Nausea => "minecraft:nausea",
        Kind::NightVision => "minecraft:night_vision",
        Kind::Saturation => "minecraft:saturation",
        Kind::Luck => "minecraft:luck",
        Kind::Unluck => "minecraft:unluck",
        Kind::DolphinsGrace => "minecraft:dolphins_grace",
        Kind::BadOmen => "minecraft:bad_omen",
        Kind::HeroOfTheVillage => "minecraft:hero_of_the_village",
        Kind::Darkness => "minecraft:darkness",
        Kind::TrialOmen => "minecraft:trial_omen",
        Kind::RaidOmen => "minecraft:raid_omen",
        Kind::WindCharged => "minecraft:wind_charged",
        Kind::Oozing => "minecraft:oozing",
        Kind::InstantHealth => "minecraft:instant_health",
        Kind::InstantDamage => "minecraft:instant_damage",
    }
}

fn kind_of(name: &str) -> Option<Kind> {
    [
        Kind::Speed,
        Kind::Slowness,
        Kind::Weakness,
        Kind::Poison,
        Kind::Wither,
        Kind::Regeneration,
        Kind::FireResistance,
        Kind::WaterBreathing,
        Kind::Invisibility,
        Kind::Levitation,
        Kind::Hunger,
        Kind::MiningFatigue,
        Kind::Blindness,
        Kind::JumpBoost,
        Kind::Glowing,
        Kind::Weaving,
        Kind::Strength,
        Kind::Infested,
        Kind::Absorption,
        Kind::HealthBoost,
        Kind::ConduitPower,
        Kind::BreathOfTheNautilus,
        Kind::SlowFalling,
        Kind::Resistance,
        Kind::Haste,
        Kind::Nausea,
        Kind::NightVision,
        Kind::Saturation,
        Kind::Luck,
        Kind::Unluck,
        Kind::DolphinsGrace,
        Kind::BadOmen,
        Kind::HeroOfTheVillage,
        Kind::Darkness,
        Kind::TrialOmen,
        Kind::RaidOmen,
        Kind::WindCharged,
        Kind::Oozing,
        Kind::InstantHealth,
        Kind::InstantDamage,
    ]
    .into_iter()
    .find(|&k| kind_name(k) == name)
}

/// `active_effects`: a list of { id, amplifier (omitted at 0), duration (ticks left), ambient, show_particles (0 when hidden), show_icon }.
fn write_effects(w: &World, e: Entity, c: &mut Compound) {
    let Some(f) = w.get::<Effects>(e) else { return };
    if f.list.is_empty() {
        return;
    }
    let now = now_of(w, e);
    let list = f
        .list
        .iter()
        .map(|x| {
            let chain: Vec<effects::Effect> = f.hidden.iter().filter(|h| h.kind == x.kind).copied().collect();
            effect_tag(x.kind, x.amp, ticks_of(x.ends.saturating_sub(now)), x.flags, hidden_tag(&chain))
        })
        .collect();
    c.insert("active_effects".into(), Tag::List(list));
}

/// Sets the effects to the list: the ones the entity has are removed, then each is added with its ticks left (`add_flagged`). A refused
/// list changes nothing.
fn read_effects(w: &mut World, e: Entity, t: &Tag) -> bool {
    let Tag::List(items) = t else { return false };
    let mut list = Vec::with_capacity(items.len());
    for item in items {
        let Tag::Compound(c) = item else { return false };
        let Some(chain) = read_chain(c) else { return false };
        list.push(chain);
    }
    let old: Vec<Kind> = w.get::<Effects>(e).map_or_else(Vec::new, |f| f.list.iter().map(|x| x.kind).collect());
    for k in old {
        effects::remove(w, e, k);
    }
    for chain in list {
        let mut it = chain.into_iter();
        let Some((kind, amp, left, flags)) = it.next() else { continue };
        if left > 0 && effects::add_flagged(w, e, kind, amp, left, flags) {
            if let Some(mut f) = w.get_mut::<Effects>(e) {
                f.hidden.extend(it.map(|(kind, amp, left, flags)| effects::Effect { kind, amp, ends: if left < 0 { u64::MAX } else { left as u64 }, next: 0, flags }));
            }
        }
    }
    true
}

/// One effect's compound: the hidden part of the same kind goes in `hidden_effect`, nested in it (`MobEffectInstance.Details`).
fn effect_tag(kind: Kind, amp: i32, duration: i32, flags: u8, hidden: Option<Tag>) -> Tag {
    let mut m: Vec<(&str, Tag)> = vec![("id", Tag::String(kind_name(kind).into()))];
    if amp != 0 {
        m.push(("amplifier", Tag::Byte(amp.clamp(0, 255) as u8 as i8)));
    }
    m.push(("duration", Tag::Int(duration)));
    if flags & AMBIENT != 0 {
        m.push(("ambient", Tag::Byte(1)));
    }
    if flags & HIDDEN != 0 {
        m.push(("show_particles", Tag::Byte(0)));
    }
    m.push(("show_icon", Tag::Byte(1)));
    if let Some(h) = hidden {
        m.push(("hidden_effect", h));
    }
    Tag::compound(m)
}

/// The hidden chain of one kind, nested from its first; each time left is frozen, as stored.
fn hidden_tag(chain: &[effects::Effect]) -> Option<Tag> {
    let (first, rest) = chain.split_first()?;
    Some(effect_tag(first.kind, first.amp, ticks_of(first.ends), first.flags, hidden_tag(rest)))
}

fn ticks_of(v: u64) -> i32 {
    i32::try_from(v).unwrap_or(i32::MAX)
}

/// One effect and the hidden ones nested in it, outermost first: (kind, amplifier, ticks left, flags).
fn read_chain(c: &Compound) -> Option<Vec<(Kind, i32, i32, u8)>> {
    let get = |k: &str| c.get(&JavaString::from(k));
    let Some(Tag::String(id)) = get("id") else { return None };
    let kind = kind_of(&id.to_string_lossy())?;
    let amp = match get("amplifier") {
        None => 0,
        Some(Tag::Byte(a)) => i32::from(*a as u8),
        Some(_) => return None,
    };
    let Some(Tag::Int(left)) = get("duration") else { return None };
    let mut flags = 0;
    if matches!(get("ambient"), Some(Tag::Byte(1))) {
        flags |= AMBIENT;
    }
    if matches!(get("show_particles"), Some(Tag::Byte(0))) {
        flags |= HIDDEN;
    }
    let mut chain = vec![(kind, amp, *left, flags)];
    if let Some(h) = get("hidden_effect") {
        let Tag::Compound(n) = h else { return None };
        chain.extend(read_chain(n)?);
    }
    Some(chain)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nbt;

    #[test]
    fn a_loaded_rotation_keeps_its_pitch() {
        let mut w = World::new();
        nbt::begin_declarations(&mut w);
        nbt::register(&mut w, FIELDS);
        nbt::register_creators(&mut w, CREATORS);
        nbt::end_declarations(&mut w);
        let e = w.spawn_empty().id();
        w.entity_mut(e).insert(nbt::Saved);
        let mut c = Compound::new();
        c.insert("Rotation".into(), Tag::List(vec![Tag::Float(12.5f32.to_bits()), Tag::Float(30f32.to_bits())]));
        nbt::load(&mut w, e, &c);
        assert_eq!(w.get::<Pitch>(e).map(|p| p.0), Some(30.0));
        assert_eq!(w.get::<Yaw>(e).map(|y| y.0), Some(12.5));
    }

    #[test]
    fn a_loaded_rotation_with_a_yaw_keeps_its_pitch() {
        let mut w = World::new();
        nbt::begin_declarations(&mut w);
        nbt::register(&mut w, FIELDS);
        nbt::register_creators(&mut w, CREATORS);
        nbt::end_declarations(&mut w);
        let e = w.spawn(Yaw(0.0)).id();
        w.entity_mut(e).insert(nbt::Saved);
        let mut c = Compound::new();
        c.insert("Rotation".into(), Tag::List(vec![Tag::Float(12.5f32.to_bits()), Tag::Float(30f32.to_bits())]));
        let applied = nbt::load(&mut w, e, &c);
        assert_eq!(w.get::<Yaw>(e).map(|y| y.0), Some(12.5), "applied {applied:?}");
        assert_eq!(w.get::<Pitch>(e).map(|p| p.0), Some(30.0));
    }
}
