//! The item capability (`Cap::Item`): a stack that can be picked up, merges with the stacks near it and expires. Nothing else: the
//! body that makes it fall is `Body` (with `Body.object`, `ItemEntity.tick`'s motion), the box is `Solid`, and an entity that is also
//! alive, or walks, or has goals, is still an item: no system here asks for another capability or refuses one.
//!
//! Zero cost at rest. The stack's time is counted from its own clock (`age = now - age_base`, `ticks = now - born`): nothing counts a
//! tick for it. Its end of life is a deadline of the wheel (`Due::ItemExpire`); its merge check is vanilla's (`mergeWithNeighbours`:
//! every 2 ticks while it changes block, every 40 otherwise) asked only (a) from the items that move (`Moving`: the cell changed,
//! the tick is a multiple of the rate), and (b) from a deadline at its own multiple of 40 armed when it is visited, and re-armed only
//! while another stack lies within reach: a stack alone on the ground is never looked at again. The merge itself is Horizon's
//! (`merge_with_neighbours`), run on copies of the stacks within reach.
use crate::cow::*;
use bevy_ecs::prelude::*;
use myriade_engine_lib::entities::{merge_with_neighbours, ItemCells, ItemEntity};
use myriade_engine_lib::items::ItemStack;
use crate::rules::item::{check_wait, expire_at, fits_stack, max_stack, merge_due, pickup_ready, throw_velocity};
use horizon_core::geometry::{Aabb, Vec3};
use crate::host_out_items::{ItemEvent, ItemEvents};
use crate::orb::Orb;
use std::collections::HashMap;
pub use crate::rules::item::{LIFE, SIZE};
pub(crate) use crate::rules::item::box_at;

/// A stack on the ground.
#[derive(Component, Clone)]
#[component(on_add = item_added, on_remove = leave_index)]
pub struct Item {
    pub stack: ItemStack,
    /// `Entity.tickCount = now - born`.
    pub born: i64,
    /// `ItemEntity.age = now - age_base` (a merge takes the smaller age).
    pub age_base: i64,
    /// A negative pickup delay is kept as read (`ItemEntity` only counts a positive one down); `ready_at` is then `Some(0)`.
    pub neg_delay: i16,
    /// Own time when the item can be picked up (`None`: never, `ItemEntity.setNeverPickUp`).
    pub ready_at: Option<u64>,
    /// `ItemEntity.target`: the only player who may pick it up.
    pub target: Option<[i32; 4]>,
    /// The block cell it is listed in.
    pub cell: [i32; 3],
    /// The tokens of its pending deadlines (0: none).
    expire: u32,
    check: u32,
    /// `ItemEntity.id`, the order the stacks joined (a merge visits them in it).
    pub id: u32,
}
/// A stack joined the ground: the searches that slept for lack of any item draw again (`fox_search_for_items`).
fn item_added(mut world: bevy_ecs::world::DeferredWorld, _: bevy_ecs::lifecycle::HookContext) {
    world.commands().queue(crate::behaviours::fox_search_for_items::wake_parked);
}
/// An item that moves (`Moving` was put on it): the item system visits it, and only it, until it is at rest.
#[derive(Component, Clone, Copy, Debug)]
#[component(storage = "SparseSet", on_add = awake_added, on_remove = awake_removed)]
pub struct ItemAwake;
fn awake_added(mut world: bevy_ecs::world::DeferredWorld, _: bevy_ecs::lifecycle::HookContext) {
    world.resource_mut::<ItemIndex>().awake += 1;
}
fn awake_removed(mut world: bevy_ecs::world::DeferredWorld, _: bevy_ecs::lifecycle::HookContext) {
    world.resource_mut::<ItemIndex>().awake -= 1;
}
/// The dropped items by block cell, so that a merge, a pickup or a search finds them without a scan.
#[derive(Resource, Default)]
pub struct ItemIndex {
    cells: HashMap<[i32; 3], Vec<Entity>>,
    next_id: u32,
    token: u32,
    /// The items in motion (`ItemAwake`): the item system does not run while there is none.
    awake: usize,
}
impl ItemIndex {
    fn add(&mut self, e: Entity, cell: [i32; 3]) {
        self.cells.entry(cell).or_default().push(e);
    }
    fn remove(&mut self, e: Entity, cell: [i32; 3]) {
        if let Some(v) = self.cells.get_mut(&cell) {
            v.retain(|&x| x != e);
            if v.is_empty() {
                self.cells.remove(&cell);
            }
        }
    }
    fn token(&mut self) -> u32 {
        self.token += 1;
        self.token
    }
    /// The items whose cells could hold a box meeting `area` (an item's box reaches 0.125 sideways and 0.25 up from its position).
    pub fn near(&self, area: Aabb) -> Vec<Entity> {
        let (min, max) = (area.min_position(), area.max_position());
        let (lo, hi) = (cell_of(Vec3::new(min.x - 0.125, min.y - 0.25, min.z - 0.125)), cell_of(Vec3::new(max.x + 0.125, max.y, max.z + 0.125)));
        let mut out = Vec::new();
        for x in lo[0]..=hi[0] {
            for y in lo[1]..=hi[1] {
                for z in lo[2]..=hi[2] {
                    if let Some(v) = self.cells.get(&[x, y, z]) {
                        out.extend_from_slice(v);
                    }
                }
            }
        }
        out
    }
    pub fn len(&self) -> usize {
        self.cells.values().map(Vec::len).sum()
    }
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }
}
fn cell_of(p: Vec3) -> [i32; 3] {
    [p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32]
}
fn leave_index(mut world: bevy_ecs::world::DeferredWorld, ctx: bevy_ecs::lifecycle::HookContext) {
    let cell = world.get::<Item>(ctx.entity).map(|d| d.cell);
    if let Some(c) = cell {
        world.resource_mut::<ItemIndex>().remove(ctx.entity, c);
    }
}

/// The thrower of a stack (`ItemEntity.thrower`): the UUID as the four ints of its NBT key `Thrower`; absent when nobody threw it.
#[derive(Component, Clone, Copy, Debug)]
#[component(storage = "SparseSet")]
pub struct Thrower(pub [i32; 4]);
/// The end of life is held: the deadline came, the host was told (`ItemEvent::Expiring`) and decides with `resolve_expiry`.
#[derive(Component, Clone, Copy, Debug)]
#[component(storage = "SparseSet")]
pub struct Expiring;
/// The stack resists explosions (`damage_resistant` of `is_explosion`): a blast pushes it but does not hurt it. Only those stacks carry it.
#[derive(Component, Clone, Copy, Debug)]
#[component(storage = "SparseSet")]
pub struct BlastResist;
/// Whether the host listens to the end of life of the items and of the orbs. Off: a stack or an orb is removed at its deadline, as before.
#[derive(Resource, Default)]
pub struct ExpiryPolicy {
    pub hooked: bool,
    pub orbs: bool,
}

/// What a stack on the ground resists (bit 0 fire, bit 1 explosion). Every item `drop_item` creates reads it. The host sets it once at the
/// level's creation; without it (the pure tests) a stack resists nothing.
pub type ItemResistsFn = Box<dyn Fn(&ItemStack) -> u8 + Send + Sync>;
#[derive(Resource)]
pub struct ItemResists(pub ItemResistsFn);

pub fn insert_resources(w: &mut World) {
    w.insert_resource(ItemIndex::default());
    w.insert_resource(ExpiryPolicy::default());
    w.insert_resource(ItemEvents::default());
}
pub fn register(s: &mut bevy_ecs::schedule::Schedule) {
    s.add_systems(item_moved.after(travel).before(reindex));
}

/// `ItemEntity.tick` ends with a second `updateFluidInteraction` (the first is `Entity.baseTick`'s): an item in a current is pushed twice a tick,
/// the second time from where it has moved to, and its fluid state is measured again there (an entry splashes in the same tick).
pub(crate) fn item_fluids_again(
    level: Res<Level>,
    mut commands: Commands,
    mut q: Query<(Entity, &Bounds, &Pos, &mut Vel, &mut FluidState, Option<&FluidParams>), (With<Item>, With<Moving>)>,
) {
    let mw = level.mw.0;
    for (e, b, p, mut v, mut fs, fp) in &mut q {
        let f = mw.fluids_pushed(b.0, p.0.y + fp.map_or(0.0, |f| f.eye_height), &mut v.0);
        *fs = FluidState {
            water: f.water,
            lava: f.lava,
            in_water: f.in_water,
            in_lava: f.in_lava,
            eye_in_water: f.eye_in_water,
            eye_in_lava: f.eye_in_lava,
            was_eye_in_water: fs.eye_in_water,
        };
        if f.in_water || f.in_lava {
            commands.entity(e).insert(InFluid);
        }
    }
}

/// The components of the item on the ground of vanilla: a position, a velocity, a box in the index and a body of an object.
pub fn drop_item(world: &mut World, stack: ItemStack, at: Vec3, velocity: Vec3, pickup_delay: i64) -> Entity {
    let resists = world.get_resource::<ItemResists>().map_or(0, |r| (r.0)(&stack));
    let id = {
        let mut ix = world.resource_mut::<ItemIndex>();
        ix.next_id += 1;
        ix.next_id
    };
    let cell = cell_of(at);
    let ready = pickup_ready(pickup_delay);
    let e = world
        .spawn((
            Pos(at),
            Vel(velocity),
            crate::goals::Uid(crate::goals::next_uid()),
            OwnTime,
            PushFree,
            Body { width: SIZE as f32, height: SIZE as f32, step_height: 0.0, speed: 0.0, fall_factor: 1.0, safe_fall: 3.0, fall_mult: 1.0, movement_efficiency: 0.0, object: true, orb: false, tnt: false, lava_walker: false },
            Gravity(0.04),
            Bounds(box_at(at)),
            Cell(u32::MAX, [i32::MIN; 8], u32::MAX),
            Contact { on_ground: false, horizontal: false, fall_distance: 0.0, stuck: 0, vertical: false },
            FluidParams { eye_height: f64::from(0.2125_f32), can_float: false, water_slowdown: 0.8, water_efficiency: 0.0, max_air: 300 },
            FluidState::default(),
            Recheck,
            Moving,
        ))
        .id();
    world.entity_mut(e).insert((
            // Its health: 5 (`ItemEntity.health`); the lava, the fire and the cactus of the frame hurt it as they hurt a creature.
            Sizes { adult: (SIZE as f32, SIZE as f32), baby: (SIZE as f32, SIZE as f32) },
            Health(5.0),
            HurtAt { at: 0, last: 0.0 },
            Frozen(0),
            Air(300),
            Resist(0.0),
            Immune(BREATHES_WATER | NO_HURT_COOLDOWN),
            TypeName(crate::species::lists::ITEM),
    ));
    // `Entity.tick` measures the fluid before the item's first move: a drop made in water is in it from tick 1 (`reindex` would add it a tick late).
    if let Some(level) = world.get_resource::<Level>() && level.mw.0.contains_any_liquid(box_at(at)) {
        world.entity_mut(e).insert(crate::cow::InFluid);
    }
    let now = now_of(world, e);
    world.entity_mut(e).insert(ItemAwake);
    world.entity_mut(e).insert(Item { stack, born: now as i64, age_base: now as i64, neg_delay: 0, ready_at: ready.map(|d| now + d), target: None, cell, expire: 0, check: 0, id });
    set_resists(world, e, resists);
    crate::nbt::mark_saved(world, e, crate::species::lists::ITEM);
    world.resource_mut::<ItemIndex>().add(e, cell);
    if let Some(mut ev) = world.get_resource_mut::<crate::goals::Events>() {
        ev.item_dropped.push(e);
    }
    enter_index(world, e);
    arm_expire(world, e);
    arm_check(world, e);
    e
}
/// Sets what the stack on the ground resists (bit 0: fire, bit 1: explosion), read by `drop_item` from `ItemResists`. Fire resistance is the
/// `Immune` bit that the hits and the burn read; the explosion is the marker `BlastResist`.
pub fn set_resists(world: &mut World, e: Entity, resists: u8) {
    if resists & 1 != 0 {
        if let Some(mut im) = world.get_mut::<Immune>(e) {
            im.0 |= crate::effects::IMMUNE_FIRE;
        }
    }
    if resists & 2 != 0 {
        if let Ok(mut m) = world.get_entity_mut(e) {
            m.insert(BlastResist);
        }
    }
}
/// The age a frozen item holds (`Short.MIN_VALUE`: `ItemEntity.tick` never counts it up).
pub const FROZEN_AGE: i64 = i64::MAX / 2;
/// `ItemEntity.age` at `now`: signed, the sentinel `-32768` when frozen.
pub fn age_of(it: &Item, now: u64) -> i32 {
    if it.age_base == FROZEN_AGE { i32::from(i16::MIN) } else { (now as i64 - it.age_base).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32 }
}
/// The age base that gives `age` at `now`.
pub fn base_for(now: u64, age: i32) -> i64 {
    if age == i32::from(i16::MIN) { FROZEN_AGE } else { now as i64 - i64::from(age) }
}
/// `ItemEntity.pickupDelay` at `now`: 32767 never, a negative one as read.
pub fn delay_of(it: &Item, now: u64) -> i64 {
    if it.neg_delay != 0 { i64::from(it.neg_delay) } else { it.ready_at.map_or(i64::from(i16::MAX), |r| r.saturating_sub(now) as i64) }
}
fn arm_expire(world: &mut World, e: Entity) {
    let now = now_of(world, e);
    let token = world.resource_mut::<ItemIndex>().token();
    let Some(mut it) = world.get_mut::<Item>(e) else { return };
    it.expire = token;
    let age_base = it.age_base;
    arm_at(world, e, expire_at(age_base, now), Due::ItemExpire(token));
}
/// Arms the end of life again after the item's age was changed from outside.
pub fn rearm_expiry(world: &mut World, e: Entity) {
    arm_expire(world, e);
}
pub fn expire_due(world: &mut World, e: Entity, token: u32) {
    let Some(it) = world.get::<Item>(e) else { return };
    if it.expire != token || world.get::<Expiring>(e).is_some() {
        return;
    }
    if (now_of(world, e) as i64) < it.age_base.saturating_add(LIFE as i64) {
        arm_expire(world, e);
        return;
    }
    if !world.resource::<ExpiryPolicy>().hooked {
        world.entity_mut(e).despawn();
        return;
    }
    let stack = it.stack.clone();
    let at = world.get::<Pos>(e).map_or(Vec3::ZERO, |p| p.0);
    world.entity_mut(e).insert(Expiring);
    if let Some(mut ev) = world.get_resource_mut::<ItemEvents>() {
        ev.0.push(ItemEvent::Expiring { entity: e, stack, at: [at.x, at.y, at.z] });
    }
}
/// Pushes the end of life back by `ticks` (the age goes down as much, never past now) and ends a hold. An orb takes its own rule.
pub fn extend_life(world: &mut World, e: Entity, ticks: u32) {
    if world.get::<Orb>(e).is_some() {
        return crate::orb::extend_life(world, e, ticks);
    }
    let now = now_of(world, e);
    let Some(mut it) = world.get_mut::<Item>(e) else { return };
    if it.age_base != FROZEN_AGE {
        it.age_base = (it.age_base + i64::from(ticks)).min(now as i64);
    }
    world.entity_mut(e).remove::<Expiring>();
    arm_expire(world, e);
}
/// The host's answer to a held end of life: `None` removes the stack (or orb), `Some(t)` extends its life by `t` ticks.
pub fn resolve_expiry(world: &mut World, e: Entity, extend: Option<u32>) {
    match extend {
        None => {
            if world.get_entity(e).is_ok() {
                world.entity_mut(e).despawn();
            }
        }
        Some(t) => extend_life(world, e, t),
    }
}
/// Sets the thrower of a stack; nothing for an entity that is not a stack on the ground.
pub fn set_thrower(world: &mut World, e: Entity, who: [i32; 4]) {
    if world.get::<Item>(e).is_some() {
        world.entity_mut(e).insert(Thrower(who));
    }
}
pub fn thrower(world: &World, e: Entity) -> Option<[i32; 4]> {
    world.get::<Thrower>(e).map(|t| t.0)
}
/// The deadline at the item's next multiple of 40 ticks (`ItemEntity.tick`'s rate for an item that stays in its block).
fn arm_check(world: &mut World, e: Entity) {
    let now = now_of(world, e);
    let token = world.resource_mut::<ItemIndex>().token();
    let Some(mut it) = world.get_mut::<Item>(e) else { return };
    it.check = token;
    let born = it.born;
    arm_at(world, e, now + check_wait(born, now), Due::ItemCheck(token));
}
pub fn check_due(world: &mut World, e: Entity, token: u32) {
    let Some(it) = world.get::<Item>(e) else { return };
    if it.check != token {
        return;
    }
    world.get_mut::<Item>(e).unwrap().check = 0;
    let mw = world.resource::<Level>().mw.0;
    merge(world, e, mw);
    // Another stack within reach (one that did not merge: full, or not yet mergeable): look again in 40 ticks.
    if world.get::<Item>(e).is_some() && !partners(world, e, mw).is_empty() {
        arm_check(world, e);
    }
}
/// The stacks within reach that could merge with `e` (`ItemEntity.areMergable`'s test of the stacks: the same item and components, the same
/// player it is kept for, both below their size and fitting one stack); the pickup delays and the ages are the merge's own.
fn partners(world: &World, e: Entity, mw: &myriade_engine_lib::mobs::MobWorld<'static>) -> Vec<Entity> {
    let (Some(p), Some(me)) = (world.get::<Pos>(e), world.get::<Item>(e)) else { return Vec::new() };
    let area = box_at(p.0).inflate(Vec3::new(0.5, 0.0, 0.5));
    let max = max_stack(mw, &me.stack);
    if me.stack.count >= max {
        return Vec::new();
    }
    world
        .resource::<ItemIndex>()
        .near(area)
        .into_iter()
        .filter(|&o| o != e)
        .filter(|&o| {
            let (Some(q), Some(it)) = (world.get::<Pos>(o), world.get::<Item>(o)) else { return false };
            it.target == me.target && fits_stack(it.stack.count, me.stack.count, max) && it.stack.same_item_same_components(&me.stack) && box_at(q.0).intersects(area)
        })
        .collect()
}

/// Each tick, the items that move: the cell they are in (the index follows), and `ItemEntity.tick`'s merge: every 2 ticks while the block
/// changes, every 40 otherwise (a check pending at its own multiple of 40 is armed for a stack that was not looked at).
fn item_moved(world: &mut World) {
    if world.resource::<ItemIndex>().awake == 0 {
        return;
    }
    let mut list: Vec<(u32, Entity)> = crate::queries::with::<(Entity, &'static Item), With<ItemAwake>, _>(world, |q, world| q.iter(world).map(|(e, it)| (it.id, e)).collect());
    if list.is_empty() {
        return;
    }
    list.sort_unstable();
    let mw = world.resource::<Level>().mw.0;
    for (_, e) in list {
        let Some(p) = world.get::<Pos>(e).map(|p| p.0) else { continue };
        let now = now_of(world, e);
        let cell = cell_of(p);
        let resting = world.get::<Moving>(e).is_none();
        let Some(it) = world.get::<Item>(e) else { continue };
        let (old, ticks, pending) = (it.cell, (now as i64 - it.born) as u64, it.check != 0);
        let changed = old != cell;
        if changed {
            let mut ix = world.resource_mut::<ItemIndex>();
            ix.remove(e, old);
            ix.add(e, cell);
            world.get_mut::<Item>(e).unwrap().cell = cell;
        }
        if merge_due(ticks, changed) {
            merge(world, e, mw);
        }
        if world.get::<Item>(e).is_some() && !pending {
            arm_check(world, e);
        }
        // At rest: its last visit; it is listed again when something moves it.
        if resting && world.get::<Item>(e).is_some() {
            world.entity_mut(e).remove::<ItemAwake>();
        }
    }
}
/// `ItemEntity.mergeWithNeighbours` for `e`: the real rule (Horizon's), on copies of the stacks within reach.
fn merge(world: &mut World, e: Entity, mw: &myriade_engine_lib::mobs::MobWorld<'static>) {
    let near = partners(world, e, mw);
    if near.is_empty() {
        return;
    }
    let mut group: Vec<(u32, Entity)> = near.into_iter().filter_map(|o| world.get::<Item>(o).map(|i| (i.id, o))).collect();
    group.push((world.get::<Item>(e).unwrap().id, e));
    group.sort_unstable();
    group.dedup();
    let now = now_of(world, e);
    let mut copies: Vec<ItemEntity> = group.iter().map(|&(_, o)| copy_of(world, o, now)).collect();
    let before: Vec<(u32, i32, i64)> = copies.iter().map(|c| (c.stack.count, c.age, c.pickup_delay)).collect();
    let i = group.iter().position(|&(_, o)| o == e).unwrap();
    let mut removed = vec![false; copies.len()];
    let mut cells = ItemCells::new(&copies);
    merge_with_neighbours(&mut copies, &mut removed, &mut cells, i, true, &|s: &ItemStack| max_stack(mw, s));
    for (k, &(_, o)) in group.iter().enumerate() {
        if removed[k] {
            world.entity_mut(o).despawn();
            continue;
        }
        let c = &copies[k];
        if (c.stack.count, c.age, c.pickup_delay) != before[k] {
            let mut it = world.get_mut::<Item>(o).unwrap();
            it.stack.count = c.stack.count;
            it.age_base = base_for(now, c.age);
            it.ready_at = pickup_ready(c.pickup_delay).map(|d| now + d);
            it.neg_delay = if c.pickup_delay < 0 { c.pickup_delay as i16 } else { 0 };
            arm_expire(world, o);
        }
    }
}
/// Horizon's `ItemEntity` of an item of the world, for its rules (the merge): the age and the pickup delay at `now`.
fn copy_of(world: &World, e: Entity, now: u64) -> ItemEntity {
    let it = world.get::<Item>(e).unwrap();
    let at = world.get::<Pos>(e).unwrap().0;
    let delay = delay_of(it, now);
    ItemEntity {
        random: horizon_core::random::EntityRandom::own(horizon_core::random::LegacyRandom::new(i64::from(it.id))),
        rotation: [0.0, 0.0],
        join: Default::default(),
        health: 5,
        fire_ticks: 0,
        id: it.id,
        stack: it.stack.clone(),
        thrower: None,
        target: it.target,
        position: at,
        previous: at,
        velocity: Vec3::ZERO,
        on_ground: true,
        fall_distance: 0.0,
        age: age_of(it, now),
        pickup_delay: delay,
        bob_offset: 0.0,
        ticks: (now as i64 - it.born) as u32,
        needs_sync: false,
        stuck: Vec3::ZERO,
        was_touching_water: false,
        no_gravity: false,
        vertical_collision: false,
        horizontal_collision: false,
    }
}

// ---- what the rest of the frame does with the items on the ground -------------------------------------------------------
/// `Entity.spawnAtLocation`: a stack at `at`, thrown as `ItemEntity`'s constructor throws it (`nextDouble() * 0.2 - 0.1` sideways, 0.2 up
/// from `random`) and not to be picked up for 10 ticks.
pub fn spawn_at_location(world: &mut World, stack: ItemStack, at: Vec3, random: &mut impl horizon_core::random::RandomSource) -> Entity {
    drop_item(world, stack, at, throw_velocity(random), 10)
}
/// `ItemEntity.hurtServer`'s hit: the host is told for `ENTITY_DAMAGE` (every damage: explosion, fire, lava, cactus).
pub fn hurt_event(w: &mut World, e: Entity, by: Option<crate::targeting::Who>) {
    let Some(p) = w.get::<Pos>(e).map(|p| p.0) else { return };
    if w.get::<Item>(e).is_none() {
        return;
    }
    if let Some(mut ev) = w.get_resource_mut::<ItemEvents>() {
        ev.0.push(ItemEvent::Hurt { at: [p.x, p.y, p.z], by });
    }
}
/// `ItemStack.onDestroyed` for the item `e` that a damage destroys: what a bundle or a container item held spills as items from its place
/// (`ItemUtils.onContainerDestroyed`: the constructor's throw, no pickup delay). No-op for an entity that is no item.
pub fn spill_destroyed(w: &mut World, e: Entity) {
    let (Some(item), Some(at)) = (w.get::<Item>(e), w.get::<Pos>(e).map(|p| p.0)) else { return };
    let mut stack = item.stack.clone();
    let mut spilled = myriade_engine_lib::bundle::destroyed(&mut stack);
    spilled.extend(myriade_engine_lib::item_data::destroyed_container(&mut stack));
    if spilled.is_empty() {
        return;
    }
    let seed = w.get_resource_or_insert_with(crate::frame_item::DropRng::default).0.next();
    let mut rng = horizon_core::random::LegacyRandom::new(i64::from(seed));
    for s in spilled {
        drop_item(w, s, at, throw_velocity(&mut rng), 0);
    }
}
/// The items on the ground whose box meets `area` (`level.getEntitiesOfClass(ItemEntity.class, area)`, in the order they joined).
pub fn items_in(world: &World, area: Aabb) -> Vec<Entity> {
    let mut v: Vec<(u32, Entity)> = world
        .resource::<ItemIndex>()
        .near(area)
        .into_iter()
        .filter_map(|e| {
            let (p, it) = (world.get::<Pos>(e)?, world.get::<Item>(e)?);
            box_at(p.0).intersects(area).then_some((it.id, e))
        })
        .collect();
    v.sort_unstable();
    v.into_iter().map(|x| x.1).collect()
}
/// `!ItemEntity.hasPickUpDelay()`.
pub fn pickable(world: &World, item: Entity) -> bool {
    world.get::<Item>(item).is_some_and(|it| it.ready_at.is_some_and(|r| now_of(world, item) >= r))
}
/// A creature takes `count` of the stack of `item` (`Fox.pickUpItem` takes one): what it took, or `None` when it is not to be picked up yet.
/// The item is gone when its stack is used up, and the creature is in `Events.picked_up` (read at the next tick).
pub fn pick_up(world: &mut World, creature: Entity, item: Entity, count: u32) -> Option<ItemStack> {
    if !pickable(world, item) || count == 0 {
        return None;
    }
    let mut it = world.get_mut::<Item>(item)?;
    let n = count.min(it.stack.count);
    let mut taken = it.stack.clone();
    taken.count = n;
    it.stack.count -= n;
    let empty = it.stack.count == 0;
    if empty {
        world.entity_mut(item).despawn();
    }
    world.resource_mut::<crate::goals::Events>().picked_up.push(creature);
    // `Mob.pickUpItem` sets `persistenceRequired`: what holds something never goes away (and the spawn caps stop counting it).
    crate::despawn::keep(world, creature);
    Some(taken)
}
/// `LivingEntity.drop` of the main hand: the stack in the hand goes out at the creature's mouth, thrown as `spawn_at_location` throws it.
pub fn drop_main_hand(world: &mut World, e: Entity, random: &mut impl horizon_core::random::RandomSource) -> Option<Entity> {
    let stack = crate::goals::main_hand(world, e)?.clone();
    let at = world.get::<Pos>(e)?.0;
    let eye = world.get::<FluidParams>(e).map_or(0.0, |f| f.eye_height);
    crate::goals::set_main_hand(world, e, None);
    Some(spawn_at_location(world, stack, Vec3::new(at.x, at.y + eye - 0.3, at.z), random))
}

/// The registry name of the item of the stack on the ground (`item::kind_of`), for the goals that list items by name.
pub fn kind_of(world: &World, item: Entity) -> Option<&'static str> {
    let it = world.get::<Item>(item)?;
    crate::items::item_name(crate::items::item_id(&it.stack.item))
}
