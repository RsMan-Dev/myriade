//! The tadpole's age (`Tadpole.aiStep`, `setAge`, `feed`, `setAgeLockedData`): no counter, the turn into a frog is a deadline on the wheel (`FrogAt`).
use crate::age_lock::AgeLocked;
use crate::behaviours::Interaction;
use crate::conversion::{self, ConvertKeep};
use crate::cow::*;
use crate::goals::*;
use crate::rules::{no_attrs, Rule};
use bevy_ecs::prelude::*;
use std::any::Any;

/// `ticksToBeFrog`: the age at which the tadpole becomes a frog.
const TICKS_TO_FROG: u64 = 24_000;

/// The tick (own time) at which the tadpole turns into a frog; absent while it is locked (the lock keeps its age at 0).
#[derive(Component, Clone, Copy, Debug)]
#[component(storage = "SparseSet")]
pub struct FrogAt(pub u64);

pub static RULE: Rule = Rule { name: "tadpole_age", equip, attrs: no_attrs, interact };

fn equip(w: &mut World, e: Entity, _: &'static (dyn Any + Sync)) {
    set_age(w, e, 0);
}

/// `Tadpole.setAge`: the deadline of the turn is `TICKS_TO_FROG - age` ticks from now (at once when the age is past it).
pub fn set_age(w: &mut World, e: Entity, age: i32) {
    arm(w, e, (TICKS_TO_FROG as i64 - i64::from(age)).max(1) as u64);
}

fn arm(w: &mut World, e: Entity, left: u64) {
    let left = left.max(1);
    let at = now_of(w, e) + left;
    w.entity_mut(e).insert(FrogAt(at));
    after(w, e, left as i32, grow_up);
}

/// The `Age` saved: the frozen age while locked, else the ticks since the birth (0 to 23999).
pub fn age_of(w: &World, e: Entity) -> i32 {
    if let Some(l) = w.get::<AgeLocked>(e) {
        return l.0 as i32;
    }
    let left = w.get::<FrogAt>(e).map_or(0, |f| f.0.saturating_sub(now_of(w, e)));
    TICKS_TO_FROG.saturating_sub(left).min(TICKS_TO_FROG - 1) as i32
}

/// The deadline fires (not while locked, nor for a stale one): the frog takes the place, kept (`ConversionType.SINGLE`).
fn grow_up(w: &mut World, e: Entity) {
    let Some(f) = w.get::<FrogAt>(e).copied() else { return };
    if w.get::<AgeLocked>(e).is_some() || now_of(w, e) < f.0 {
        return;
    }
    if let Some(at) = w.get::<Pos>(e).map(|p| p.0) {
        w.resource_mut::<Events>().host.sound("entity.tadpole.grow_up", [at.x, at.y, at.z], 0.15, 1.0);
    }
    if let Some(n) = conversion::convert(w, e, "minecraft:frog", ConvertKeep::NONE) {
        crate::despawn::keep(w, n);
        // `Frog.finalizeSpawn` at the conversion: the variant by the biome of the frog's place, as at a spawn.
        if let Some(p) = w.get::<Pos>(n).map(|p| p.0) {
            let mw = crate::blocks::world_of(w);
            let seed = crate::goals::with_rng(w, n, |r| r.next_u32());
            let mut r = horizon_core::random::LegacyRandom::new(i64::from(seed));
            crate::behaviours::variant::with_place(w, mw, [p.x, p.y, p.z], |w, place| {
                crate::behaviours::variant::draw_at_spawn(w, n, None, place, &mut r);
            });
        }
    }
}

fn feed(w: &mut World, e: Entity, i: &Interaction) {
    let left = w.get::<FrogAt>(e).map_or(0, |f| f.0.saturating_sub(now_of(w, e)));
    crate::give_item::take_from_hand(w, i);
    let secs = ((left / 20) as f32 * 0.1) as u64;
    arm(w, e, left - secs * 20);
    if let Some(at) = w.get::<Pos>(e).map(|p| p.0) {
        w.resource_mut::<Events>().host.particles("happy_villager", [at.x, at.y + 0.5, at.z], [0.0; 3], 0.0, 1);
    }
}

/// `Tadpole.mobInteract`: food feeds it unless locked; a golden dandelion flips the lock (age back to 0).
fn interact(w: &mut World, e: Entity, _: &'static (dyn Any + Sync), i: &Interaction) -> bool {
    if w.get::<AgeLocked>(e).is_none() && crate::items::is("#minecraft:frog_food", i.item) {
        feed(w, e, i);
        return true;
    }
    if !crate::items::is("minecraft:golden_dandelion", i.item) || crate::type_tags::named(w, "minecraft:cannot_be_age_locked", e) {
        return false;
    }
    let locked = w.get::<AgeLocked>(e).is_none();
    if locked {
        w.entity_mut(e).insert(AgeLocked(0));
    } else {
        w.entity_mut(e).remove::<AgeLocked>();
        arm(w, e, TICKS_TO_FROG);
    }
    if let Some(at) = w.get::<Pos>(e).map(|p| p.0) {
        let name = if locked { "item.golden_dandelion.use" } else { "item.golden_dandelion.unuse" };
        w.resource_mut::<Events>().host.sound(name, [at.x, at.y, at.z], 1.0, 1.0);
    }
    crate::bridge::view::mark(w, e);
    crate::give_item::take_from_hand(w, i);
    true
}
