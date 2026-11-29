//! `Bat.customServerAiStep`: a bat hangs under a conductor block until a player comes within 4 blocks or it is hurt; it flutters toward
//! a random spot nearby (one in 30 ticks a new one, or when it is near), and hangs again one tick in 100 under a conductor block.
//! The flight is the Air mode's (`Control::None`, free travel, `damp_y` 0.6); here are the decisions and the hanging.
//! A hanging bat is in NO query of a system of the frame or of this module (marker `Fluttering` absent, `Moving` absent): zero cost;
//! it is woken by EVENT (`PlayerWatch` radius 4, or hurt). Not ported: the head turning of a hanging bat, the wake when the block above
//! is removed (no block event yet), a player already inside the radius when the bat hangs.
use super::*;
use crate::rules::bat_flutter;
use crate::dragon::flight::NoAi;
use crate::{cow::*, goals::*};
use horizon_core::geometry::Vec3;

#[derive(Clone, Copy, Debug)]
pub struct Params {}
impl Params {
    pub const DEFAULT: Self = Self {};
}
/// `Bat.targetPosition`.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Flutter(pub Option<[i32; 3]>);
/// Flying about (the systems of the module visit these only).
#[derive(Component, Clone, Copy, Debug)]
#[component(storage = "SparseSet")]
pub struct Fluttering;
/// Hanging: at rest, asleep, in no query.
#[derive(Component, Clone, Copy, Debug)]
#[component(storage = "SparseSet")]
pub struct Hanging;
/// Woken: it falls and flies this tick, the AI steers it from the next (`Bat.customServerAiStep` returns on the tick it wakes).
#[derive(Component, Clone, Copy, Debug)]
#[component(storage = "SparseSet")]
pub struct Waking;
/// The tick of the next head turn of a hanging bat (`Bat.tick` draws `nextInt(200)` each resting tick; the count is drawn at the perch).
#[derive(Component, Clone, Copy, Debug)]
pub struct HeadTurn(pub u64);
/// Hangs at the end of this tick (after the move, as the `Mob` does).
#[derive(Component, Clone, Copy, Debug)]
#[component(storage = "SparseSet")]
pub struct Perching;

pub static MODULE: Module = Module { name: "bat_flutter", equip, systems, requires: &[Cap::Locomotion], ..Module::DEFAULT };
/// `Bat(EntityType, Level)`: not a client, so `setResting(true)`: it hangs until its AI wakes it (a read of `BatFlags` decides the rest).
fn equip(w: &mut World, e: Entity, _: Inst, _: &'static (dyn std::any::Any + Sync)) {
    perch(w, e);
    w.entity_mut(e).insert(Flutter::default());
}
/// `Bat.readAdditionalSaveData`: `BatFlags` absent reads as 0, so a loaded bat is not resting (the constructor's `setResting(true)` is undone).
pub fn absent_flags(w: &mut World, e: Entity) {
    if w.get::<Hanging>(e).is_some() {
        take_off(w, e);
    }
}
/// The absent defaults of this module (`nbt::register_absent`).
pub const ABSENT: &[crate::nbt::Absent] = &[crate::nbt::Absent { key: "BatFlags", owner: crate::nbt::owner::<Flutter>, reset: absent_flags }];
/// `Bat.tick` of a resting bat: set on the block's top every tick, so a bat hung at its creation is set at its first tick.
fn settle(q: Query<Entity, With<Hanging>>, mut cmd: Commands) {
    for e in &q {
        cmd.queue(move |w: &mut World| snap(w, e));
    }
}
fn snap(w: &mut World, e: Entity) {
    let (Some(mut p), Some(b)) = (w.get::<Pos>(e).copied(), w.get::<Body>(e).copied()) else { return };
    let y = p.0.y.floor() + 1.0 - f64::from(b.height);
    if p.0.y == y {
        return;
    }
    p.0.y = y;
    w.entity_mut(e).insert((p, Bounds(box_at(p.0, b.width, b.height))));
    crate::bridge::view::mark(w, e);
}
/// Hangs from the block above: at rest, asleep (`Bat.tick` of a resting bat), watched for a player within 4 blocks.
pub fn perch(w: &mut World, e: Entity) {
    let (Some(p), Some(b)) = (w.get::<Pos>(e).copied(), w.get::<Body>(e).copied()) else { return };
    w.entity_mut(e).insert((p, Bounds(box_at(p.0, b.width, b.height)), Vel(Vec3::ZERO), Hanging, PlayerWatch::new(4.0))).remove::<(Perching, Fluttering, Waking, Moving)>();
    crate::bridge::view::mark(w, e);
    head_turn_at(w, e);
}
/// The head turns of a resting bat: `nextInt(200)` per tick until 0 (`Bat.tick`), drawn here once as the count of ticks, then `after` calls `turn_head`.
fn head_turn_at(w: &mut World, e: Entity) {
    let Some(mut r) = w.get_mut::<Rng>(e) else { return };
    let mut ticks = 1u64;
    while r.next_int(200) != 0 {
        ticks += 1;
    }
    drop(r);
    let at = crate::cow::now_of(w, e) + ticks;
    w.entity_mut(e).insert(HeadTurn(at));
    crate::cow::after(w, e, ticks as i32, turn_head);
}
/// `Bat.tick`'s `yHeadRot` draw (`nextInt(360)`), then the next count; a call for a bat that flies again or whose count moved on does nothing.
fn turn_head(w: &mut World, e: Entity) {
    let now = crate::cow::now_of(w, e);
    if w.get::<Hanging>(e).is_none() || !w.get::<HeadTurn>(e).is_some_and(|t| t.0 == now) {
        return;
    }
    let yaw = w.get_mut::<Rng>(e).map_or(0, |mut r| r.next_int(360)) as f32;
    if let Some(mut h) = w.get_mut::<crate::goals::Head>(e) {
        h.yaw = yaw;
    }
    head_turn_at(w, e);
}
fn systems(s: &mut Schedule, slot: GoalSlot) {
    // The decisions are the goal's (its slot's systems run while a bat that carries it lives); the steering is the flight's.
    s.add_systems((wake.before(decide), block_wake.after(crate::cow::block_changes).before(crate::block_events::drain_block_events), decide.in_set(slot), steer.after(decide).before(crate::locomotion::fly::travel), (hang, woke, settle.after(hang)).after(crate::locomotion::fly::travel)));
}
fn conductor(level: &Level, p: [i32; 3]) -> bool {
    let mw = level.mw.0;
    mw.data.state(mw.world.block(p[0], p[1], p[2])).flags & myriade_engine_lib::mobs::data::REDSTONE_CONDUCTOR != 0
}
/// A player within 4 blocks or a block under it: the `bat.takeoff` level event unless it is silent (`Bat.customServerAiStep`), then it takes off.
fn wake_by(w: &mut World, e: Entity) {
    if w.get::<crate::behaviours::elder_curse::Silent>(e).is_none() {
        let p = w.get::<Pos>(e).map_or([0, 0, 0], |p| [p.0.x.floor() as i32, p.0.y.floor() as i32, p.0.z.floor() as i32]);
        w.resource_mut::<Events>().host.level_event(1025, p, 0);
    }
    take_off(w, e);
}
/// A player within 4 blocks, or a hit: the bat takes off.
pub fn take_off(w: &mut World, e: Entity) {
    w.entity_mut(e).remove::<(Hanging, PlayerWatch)>().insert((Waking, Moving));
    crate::bridge::view::mark(w, e);
}
/// A player within 4 blocks: the bat wakes, unless it has no AI (`Mob.isEffectiveAi`: `customServerAiStep` does not run). A hit wakes it in `apply_damage`.
fn wake(ev: Res<Events>, hanging: Query<(), (With<Hanging>, Without<NoAi>)>, mut cmd: Commands) {
    for (e, _) in ev.player_entered.iter() {
        if hanging.contains(e) {
            cmd.queue(move |w: &mut World| wake_by(w, e));
        }
    }
}
/// The draws: a new spot, and the wish to hang.
#[allow(clippy::type_complexity)]
fn decide(level: Res<Level>, mut q: Query<(Entity, &Pos, &mut Flutter, &mut Rng), (With<Fluttering>, With<GoalSet>, Without<NoAi>)>, mut cmd: Commands) {
    let mw = level.mw.0;
    for (e, p, mut f, mut r) in &mut q {
        let pos = p.0;
        if let Some(t) = f.0 && (!mw.facts.is_air(mw.world.block(t[0], t[1], t[2])) || t[1] <= mw.world.bottom_y()) {
            f.0 = None;
        }
        let near = |t: [i32; 3]| bat_flutter::is_near(t, pos.x, pos.y, pos.z);
        if f.0.is_none() || r.next_int(30) == 0 || f.0.is_some_and(near) {
            let o = |b: i32| f64::from(r.next_int(b));
            f.0 = Some(bat_flutter::spot(pos.x, pos.y, pos.z, o));
        }
        let above = bat_flutter::above(pos.x, pos.y, pos.z);
        if r.next_int(100) == 0 && conductor(&level, above) {
            cmd.entity(e).insert(Perching);
        }
    }
}
/// The velocity toward the spot (a tenth of the gap to 0.5 / 0.7 / 0.5 of speed), the yaw along it. (The forward input 0.5 the `Mob` sets is zeroed by its move control, which has no operation: no push.)
fn steer(mut q: Query<(&Flutter, &mut Vel, &mut Yaw, &Pos), With<Fluttering>>) {
    for (f, mut v, mut yaw, p) in &mut q {
        let Some(t) = f.0 else { continue };
        let (dx, dy, dz) = (f64::from(t[0]) + 0.5 - p.0.x, f64::from(t[1]) + 0.1 - p.0.y, f64::from(t[2]) + 0.5 - p.0.z);
        // `LivingEntity.aiStep` drops the tiny motions BEFORE the step of the AI.
        crate::locomotion::fly::drop_tiny_motion(&mut v);
        v.0 = bat_flutter::steer(v.0, dx, dy, dz);
        yaw.0 += crate::cow::wrap(horizon_core::geometry::trig::atan2_degrees(v.0.z, v.0.x) - 90.0 - yaw.0);
    }
}
/// A block changed under a hanging bat (`Bat.customServerAiStep`: the block above no longer conducts): it takes off.
fn block_wake(changed: Option<Res<crate::block_events::BlockEvents>>, level: Res<Level>, hanging: Query<(Entity, &Pos), (With<Hanging>, Without<NoAi>)>, mut cmd: Commands) {
    let Some(changed) = changed else { return };
    for c in &changed.changed {
        for (e, p) in &hanging {
            let above = bat_flutter::above(p.0.x, p.0.y, p.0.z);
            if above == *c && !conductor(&level, above) {
                cmd.queue(move |w: &mut World| wake_by(w, e));
            }
        }
    }
}
/// After the move: a bat that woke this tick is steered from the next.
fn woke(q: Query<Entity, With<Waking>>, mut cmd: Commands) {
    for e in &q {
        cmd.entity(e).remove::<Waking>().insert(Fluttering);
    }
}
/// After the move: the bat that decided to hang stops and hangs from the block above (`Bat.tick`).
fn hang(q: Query<Entity, With<Perching>>, mut cmd: Commands) {
    for e in &q {
        cmd.queue(move |w: &mut World| {
            perch(w, e);
            snap(w, e);
        });
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::sync::{sync_entries, SyncValue};
    use crate::cow::{Body, TypeName};

    /// `Bat.DATA_ID_FLAGS` (index 16, bit 0 = resting): set when the bat hangs, back to 0 when it takes off.
    #[test]
    fn the_resting_bit_follows_the_perch_and_the_take_off() {
        let mut w = World::new();
        let body = Body { width: 0.5, height: 0.9, step_height: 0.0, speed: 0.0, fall_factor: 1.0, safe_fall: 3.0, fall_mult: 1.0, movement_efficiency: 0.0, lava_walker: false, object: false, orb: false, tnt: false };
        let e = w.spawn((TypeName("minecraft:bat"), Pos(Vec3::new(0.5, 10.0, 0.5)), body)).id();
        let bits = |w: &World| {
            let mut out = Vec::new();
            sync_entries(w, e, &mut out);
            match out.iter().find(|(i, _)| *i == 16) {
                Some((_, SyncValue::Byte(b))) => *b,
                _ => 0,
            }
        };
        perch(&mut w, e);
        assert_eq!(bits(&w), 1);
        take_off(&mut w, e);
        assert_eq!(bits(&w), 0);
    }

    fn bat_at(w: &mut World, at: [f32; 3]) -> Entity {
        let body = Body { width: 0.5, height: 0.9, step_height: 0.0, speed: 0.0, fall_factor: 1.0, safe_fall: 3.0, fall_mult: 1.0, movement_efficiency: 0.0, lava_walker: false, object: false, orb: false, tnt: false };
        let p = Vec3::new(f64::from(at[0]), f64::from(at[1]), f64::from(at[2]));
        w.spawn((TypeName("minecraft:bat"), Pos(p), body)).id()
    }

    /// `Bat.hurtServer`: a hit that the bat takes takes it off the block (its `setResting(false)`, before the hurt counts).
    #[test]
    fn a_hit_takes_a_hanging_bat_off_the_block() {
        let mut w = World::new();
        w.insert_resource(crate::cow::SpeciesTable(Vec::new()));
        w.init_resource::<crate::cow::DamageQueue>();
        w.init_resource::<crate::cow::Clock>();
        w.init_resource::<crate::goals::Events>();
        w.init_resource::<crate::hostile::PlayerState>();
        w.init_resource::<crate::hostile::HurtBy>();
        w.init_resource::<crate::cow::HurtCauses>();
        w.init_resource::<crate::behaviours::panic::Hurts>();
        w.init_resource::<crate::behaviours::panic::HurtKinds>();
        let e = bat_at(&mut w, [0.5, 10.0, 0.5]);
        w.entity_mut(e).insert((crate::cow::Health(6.0), crate::cow::HurtAt { at: 0, last: 0.0 }, crate::cow::Cell(0, [0; 8], 0), Vel(Vec3::ZERO), crate::cow::Contact::default()));
        perch(&mut w, e);
        w.resource_mut::<crate::cow::DamageQueue>().add(e, 1.0, crate::cow::Cause::Magic);
        let mut s = Schedule::default();
        s.add_systems(crate::cow::apply_damage::<false>);
        s.run(&mut w);
        assert!(w.get::<Hanging>(e).is_none());
        assert!(w.get::<Waking>(e).is_some());
        assert_eq!(w.get::<crate::cow::Health>(e).map(|h| h.0), Some(5.0));
    }

    /// `Mob.isEffectiveAi`: `customServerAiStep` does not run without AI, so a player within 4 blocks does not wake the bat (an AI bat does).
    #[test]
    fn a_player_does_not_wake_a_bat_without_ai() {
        let mut w = World::new();
        w.init_resource::<crate::goals::Events>();
        let quiet = bat_at(&mut w, [0.5, 10.0, 0.5]);
        let awake = bat_at(&mut w, [2.5, 10.0, 2.5]);
        perch(&mut w, quiet);
        perch(&mut w, awake);
        w.entity_mut(quiet).insert(crate::dragon::flight::NoAi);
        {
            let mut ev = w.resource_mut::<crate::goals::Events>();
            ev.player_entered.push((quiet, 1));
            ev.player_entered.push((awake, 1));
            ev.player_entered.swap();
        }
        let mut s = Schedule::default();
        s.add_systems(wake);
        s.run(&mut w);
        assert!(w.get::<Hanging>(quiet).is_some());
        assert!(w.get::<Hanging>(awake).is_none());
    }

    /// `Bat.customServerAiStep` runs in `serverAiStep` only: a bat without AI never decides to hang, under a conductor.
    #[test]
    fn a_bat_without_ai_never_decides_to_hang() {
        let level = crate::cow::build_level_neutral_with(4, |blocks, reg| {
            let stone = reg.default_state("minecraft:stone").unwrap();
            for cx in -1..=1 {
                for cz in -1..=1 {
                    blocks.chunks.insert((cx, cz), std::sync::Arc::new(myriade_level::chunk::Chunk::empty(cx, cz)));
                }
            }
            for x in -4..=4 {
                for z in -4..=4 {
                    blocks.set(x, -1, z, stone).unwrap();
                }
            }
            blocks.set(0, 2, 0, stone).unwrap();
        });
        let mut hung = [false; 2];
        for (i, no_ai) in [false, true].into_iter().enumerate() {
            let mut w = World::new();
            w.insert_resource(level);
            let e = bat_at(&mut w, [0.5, 1.0, 0.5]);
            w.entity_mut(e).insert((Fluttering, Flutter::default(), Rng(7), GoalSet::new(&[])));
            if no_ai {
                w.entity_mut(e).insert(crate::dragon::flight::NoAi);
            }
            let mut s = Schedule::default();
            s.add_systems(decide);
            for _ in 0..3000 {
                s.run(&mut w);
                hung[i] |= w.get::<Perching>(e).is_some();
            }
        }
        assert!(hung[0]);
        assert!(!hung[1]);
    }

    /// `Bat.tick` sets a resting bat on the block's top at each tick, not at its creation.
    #[test]
    fn a_new_hanging_bat_keeps_its_height_until_its_first_tick() {
        let mut w = World::new();
        let e = bat_at(&mut w, [0.5, 10.0, 0.5]);
        equip(&mut w, e, Inst { slot: 0, nth: 0 }, &Params::DEFAULT);
        assert_eq!(w.get::<Pos>(e).map(|p| p.0.y), Some(10.0));
        snap(&mut w, e);
        let y = w.get::<Pos>(e).map_or(0.0, |p| p.0.y);
        assert!((y - (10.0 + 1.0 - 0.9)).abs() < 1e-6, "{y}");
    }

    /// `Bat(EntityType, Level)` sets resting: a new bat hangs, and its first send carries the bit (`10 00 01`).
    #[test]
    fn a_new_bat_hangs_and_sends_its_bit() {
        let mut w = World::new();
        let e = bat_at(&mut w, [0.5, 10.0, 0.5]);
        equip(&mut w, e, Inst { slot: 0, nth: 0 }, &Params::DEFAULT);
        assert!(w.get::<Hanging>(e).is_some());
        let mut out = Vec::new();
        sync_entries(&w, e, &mut out);
        assert!(out.iter().any(|(i, v)| *i == 16 && *v == SyncValue::Byte(1)));
    }

    /// A summoned bat's `Health` is kept under its maximum (`LivingEntity.readAdditionalSaveData`: `setHealth` bounds it by `getMaxHealth`).
    #[test]
    fn a_summoned_bat_health_is_bounded_by_its_maximum() {
        let mut h = crate::cow::Herd::with_slab_awake(8, true, false);
        let table = h.world.resource::<crate::cow::SpeciesTable>().0.clone();
        let sp = *table.iter().find(|s| s.name == "minecraft:bat").unwrap();
        let e = crate::cow::spawn_species(&mut h.world, &sp, 0.5, 0.5, 37);
        let mut patch = horizon_core::nbt::Compound::new();
        patch.insert("Health".into(), horizon_core::nbt::Tag::Float(20.0f32.to_bits()));
        assert!(crate::nbt::merge(&mut h.world, e, &patch));
        let max = crate::bridge::host_read::max_health(&h.world, e).expect("a maximum");
        assert_eq!(h.world.get::<crate::cow::Health>(e).unwrap().0, max, "health read above the maximum");
    }

    /// A summoned bat without `BatFlags` is flying at its first tick (a full load reads the absent key as 0); a natural bat hangs.
    #[test]
    fn a_summoned_bat_without_batflags_is_flying_and_a_natural_one_hangs() {
        let mut h = crate::cow::Herd::with_slab_awake(8, true, false);
        let table = h.world.resource::<crate::cow::SpeciesTable>().0.clone();
        let sp = *table.iter().find(|s| s.name == "minecraft:bat").unwrap();
        let (c, _) = horizon_core::nbt::parse_snbt(r#"{id:"minecraft:bat",Pos:[0.5d,10d,0.5d]}"#).unwrap();
        let horizon_core::nbt::Tag::Compound(c) = c else { panic!("a compound") };
        let summoned = crate::nbt::restore(&mut h.world, &c).expect("the summoned bat");
        h.tick();
        let saved = crate::nbt::save(&h.world, summoned).expect("saved");
        assert_eq!(saved.get(&horizon_core::nbt::JavaString::from("BatFlags")), Some(&horizon_core::nbt::Tag::Byte(0)), "BatFlags of the summon");
        let natural = crate::spawning::born(&mut h.world, &sp, [4.5, 10.0, 4.5], 37, f64::MAX);
        assert!(h.world.get::<Hanging>(natural).is_some(), "a natural bat hangs");
    }

    /// `/summon bat` (`SummonCommand`: no NBT, reason Command) is flying at its first tick; an egg or a natural birth hangs.
    #[test]
    fn a_command_summon_is_flying_and_an_egg_or_natural_bat_hangs() {
        use crate::spawn_reason::SpawnReason;
        let mut h = crate::cow::Herd::with_slab_awake(8, true, false);
        let table = h.world.resource::<crate::cow::SpeciesTable>().0.clone();
        let sp = *table.iter().find(|s| s.name == "minecraft:bat").unwrap();
        let summoned = crate::cow::spawn_species(&mut h.world, &sp, 0.5, 0.5, 37);
        crate::bridge::host::absent_before_finalize(&mut h.world, summoned, SpawnReason::Command);
        h.tick();
        let saved = crate::nbt::save(&h.world, summoned).expect("saved");
        assert_eq!(saved.get(&horizon_core::nbt::JavaString::from("BatFlags")), Some(&horizon_core::nbt::Tag::Byte(0)), "BatFlags of the command summon");
        let egg = crate::cow::spawn_species(&mut h.world, &sp, 2.5, 0.5, 38);
        crate::bridge::host::absent_before_finalize(&mut h.world, egg, SpawnReason::SpawnItemUse);
        assert!(h.world.get::<Hanging>(egg).is_some(), "an egg's bat hangs");
        let natural = crate::spawning::born(&mut h.world, &sp, [4.5, 10.0, 4.5], 37, f64::MAX);
        assert!(h.world.get::<Hanging>(natural).is_some(), "a natural bat hangs");
    }

    /// A killed bat ends its death with the smoke (`LivingEntity.tickDeath`: event 60 at deathTime 20, then the removal): the host is told
    /// `DeathSmoke` at the tick the body goes.
    #[test]
    fn a_killed_bat_sends_its_smoke_at_the_end_of_its_death() {
        let mut h = crate::cow::Herd::with_slab_awake(8, true, false);
        let table = h.world.resource::<crate::cow::SpeciesTable>().0.clone();
        let sp = *table.iter().find(|s| s.name == "minecraft:bat").unwrap();
        let e = crate::cow::spawn_species(&mut h.world, &sp, 0.5, 0.5, 37);
        assert!(crate::bridge::ids::bind(&mut h.world, e, 900));
        crate::tear_down::linger(&mut h.world, e);
        let mut smokes = Vec::new();
        for t in 1..=30 {
            h.tick();
            for ev in h.world.resource_mut::<crate::goals::Events>().host.drain() {
                if let crate::host_out::HostEvent::DeathSmoke { .. } = ev {
                    smokes.push(t);
                }
            }
        }
        assert_eq!(smokes.len(), 1, "death smoke ticks {smokes:?}");
    }

    #[test]
    fn a_bat_killed_by_a_player_blow_hears_its_hurt_before_its_death() {
        let mut h = crate::cow::Herd::with_slab_awake(8, true, false);
        let table = h.world.resource::<crate::cow::SpeciesTable>().0.clone();
        let sp = *table.iter().find(|s| s.name == "minecraft:bat").unwrap();
        let e = crate::cow::spawn_species(&mut h.world, &sp, 0.5, 0.5, 37);
        assert!(crate::bridge::ids::bind(&mut h.world, e, 900));
        h.world.get_mut::<crate::cow::Health>(e).unwrap().0 = 0.5;
        h.world.resource_mut::<crate::cow::DamageQueue>().add_by(e, 2.0, (0.5, 0.5), 1);
        h.tick();
        let kinds: Vec<&str> = h.drain_host_out().iter().map(|ev| match ev {
            crate::host_out::HostEvent::Hurt { .. } => "hurt",
            crate::host_out::HostEvent::Death { .. } => "death",
            _ => "",
        }).filter(|k| !k.is_empty()).collect();
        let hurt = kinds.iter().position(|k| *k == "hurt");
        let death = kinds.iter().position(|k| *k == "death");
        assert!(hurt.is_some() && death.is_some_and(|d| hurt.unwrap() < d), "order {kinds:?}");
    }
}
