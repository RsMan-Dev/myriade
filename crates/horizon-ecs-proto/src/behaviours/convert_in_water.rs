//! Conversion of a creature kept with its eyes in water (`Zombie.drowningTracker`, a `ConversionTracker`; the husk becomes a zombie): once the
//! eyes have stayed under for `soak` ticks (600, `InWaterTime`) the conversion starts (the synced shake, `convert_timer::Converting`), and
//! `convert` ticks later (300, `DrownedConversionTime`) the creature becomes `into` (`conversion::convert_or_ask`, equipment kept). Eyes out
//! of the water cancel the whole count (`afflictionTime = -1`, `setConverting(false)`) at the event of the eyes (`eye_left_water`) or of the
//! body (`left_fluid`). Nothing runs while dry: `eye_entered_water` wakes the goal, and the two ends of the count are deadlines.
//! Count of the tracker (`ConversionTracker.tick`, read from the jar): `afflictionTime` goes up by one on each tick with the eyes under, so it
//! reaches `soak` on the `soak`-th such tick (`began + soak - 1`, `began` being the tick the eyes went under); `startConversion` then sets
//! `conversionTime = convert`, which goes down by one a tick and converts at `< 0`: `convert + 1` ticks after the start. The event of the eyes is
//! read the tick after the change (`Flip` keeps the real tick). The saved `InWaterTime` of a count in progress resumes it from there.
use super::convert_timer::Converting;
use super::*;
use crate::cow::*;
use crate::goals::*;
use crate::inside_effects::InPowderSnow;
use crate::dragon::flight::NoAi;

/// What starts the count: the eyes under water (`Zombie`), or the body in powder snow (`Skeleton.freezingTracker`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    Water,
    Powder,
}

#[derive(Clone, Copy, Debug)]
pub struct Params {
    /// The species it becomes, by name.
    pub into: &'static str,
    /// Ticks with the eyes under before the conversion starts, then ticks of the conversion.
    pub soak: i32,
    pub convert: i32,
    /// The level event of the conversion (`getConversionSound`: 1040 drowned, 1041 husk).
    pub sound: i32,
    pub trigger: Trigger,
}
impl Params {
    pub const DEFAULT: Self = Self { into: "", soak: 600, convert: 300, sound: 1040, trigger: Trigger::Water };
}
#[derive(Component, Clone, Copy, Debug)]
pub struct Soak(pub &'static Params, u8);
/// The count runs: its deadline is at `at` (entity time), `began` is when the eyes went under; `converting`: the conversion has begun.
#[derive(Component, Clone, Copy, Debug)]
#[component(storage = "SparseSet")]
pub struct Soaking {
    pub converting: bool,
    pub at: u64,
    pub began: u64,
}

/// The tick the eyes went under (set when the event is read, consumed by `start`).
#[derive(Component, Clone, Copy, Debug)]
#[component(storage = "SparseSet")]
struct Flip(u64);

/// A count frozen by `NoAi` (vanilla's tracker does not tick while `isNoAi`): the ticks left to its deadline, kept until `NoAi` is lifted.
#[derive(Component, Clone, Copy, Debug)]
#[component(storage = "SparseSet")]
struct Held(u64);

pub static MODULE: Module = Module {
    name: "convert_in_water",
    flags: 0,
    equip,
    can_use,
    start,
    stop,
    systems,
    requires: &[Cap::Body, Cap::Goals],
    ..Module::DEFAULT
};
fn equip(w: &mut World, e: Entity, inst: Inst, p: &'static (dyn std::any::Any + Sync)) {
    w.entity_mut(e).insert(Soak(params::<Params>(p), inst.slot));
}
fn eyes_under(w: &World, e: Entity) -> bool {
    w.get::<FluidState>(e).is_some_and(|f| f.eye_in_water)
}
/// The trigger holds now: the eyes under the water, or the body in powder snow (`InPowderSnow`).
fn on(w: &World, e: Entity, t: Trigger) -> bool {
    match t {
        Trigger::Water => eyes_under(w, e),
        Trigger::Powder => w.get::<InPowderSnow>(e).is_some(),
    }
}
fn can_use(w: &mut World, e: Entity, _: Inst) -> bool {
    let Some(t) = w.get::<Soak>(e).map(|s| s.0.trigger) else { return false };
    on(w, e, t)
}
fn start(w: &mut World, e: Entity, _: Inst) {
    let flip = w.entity_mut(e).take::<Flip>().map(|f| f.0);
    // A count resumed from a save has its deadline armed already (or frozen, `Held`, and thawed when `NoAi` is lifted).
    if w.get::<Soaking>(e).is_some() {
        return;
    }
    let soak = w.get::<Soak>(e).unwrap().0.soak;
    let now = now_of(w, e);
    let began = flip.unwrap_or(now);
    let at = (began + soak.max(1) as u64 - 1).max(now);
    w.entity_mut(e).insert(Soaking { converting: false, at, began });
    crate::cow::after(w, e, (at - now) as i32, due);
}
/// The goal ends; under `NoAi` (posed by `stop_all_goals`) a count whose eyes stay under is kept frozen, the others end.
fn stop(w: &mut World, e: Entity, _: Inst) {
    let under = match w.get::<Soak>(e) {
        Some(p) => on(w, e, p.0.trigger),
        None => false,
    };
    if under && w.get::<NoAi>(e).is_some() && w.get::<Soaking>(e).is_some() {
        freeze(w, e);
    } else {
        w.entity_mut(e).remove::<(Soaking, Converting, Flip, Held)>();
    }
}
/// `NoAi` posed during the count: the time left is kept in `Held`, and the deadline is set out of reach (a timer already armed does nothing).
fn freeze(w: &mut World, e: Entity) {
    let s = w.get::<Soaking>(e).copied().unwrap();
    let left = ticks_left(w, e, s);
    hold(w, e, left);
}
/// Freezes the count with `left` ticks to go: `Held` keeps them, `at` is out of reach.
fn hold(w: &mut World, e: Entity, left: u64) {
    let s = *w.get::<Soaking>(e).unwrap();
    w.entity_mut(e).insert((Held(left), Soaking { at: u64::MAX, ..s }));
}
/// `NoAi` lifted (the tick it is removed): a count frozen under it runs on from its time left.
fn thaw_held(w: &mut World, e: Entity) {
    if w.get::<NoAi>(e).is_some() {
        return;
    }
    let Some(s) = w.get::<Soaking>(e).copied() else { return };
    let Some(h) = w.entity_mut(e).take::<Held>() else { return };
    thaw(w, e, s, h.0);
}
/// The ticks left to the deadline of a count: frozen while it is `Held`, else counted down to `at`.
fn ticks_left(w: &World, e: Entity, s: Soaking) -> u64 {
    match w.get::<Held>(e) {
        Some(h) => h.0,
        None => s.at.saturating_sub(now_of(w, e)),
    }
}
/// `NoAi` lifted: the frozen count runs on from its time left, its deadline armed again.
fn thaw(w: &mut World, e: Entity, s: Soaking, left: u64) {
    // The lift is read at the tick after it (its clock is one more), so the `left` ticks end one tick earlier.
    let now = now_of(w, e);
    let at = (now + left).saturating_sub(1).max(now);
    w.entity_mut(e).insert(Soaking { at, ..s });
    if s.converting {
        w.entity_mut(e).insert(Converting { until: at });
    }
    crate::cow::after(w, e, (at - now) as i32, due);
}
/// The water events: the eyes going under wake the goal; the eyes or the body leaving the water end the count.
fn systems(s: &mut Schedule, slot: GoalSlot) {
    s.add_systems(water_events.in_set(slot));
}
fn water_events(
    ev: Res<Events>,
    soaks: Query<(&Soak, Has<Soaking>)>,
    flipped: Query<(), With<Flip>>,
    dry_in: Query<Entity, (Added<InPowderSnow>, With<Soak>)>,
    mut dry_out: RemovedComponents<InPowderSnow>,
    mut lifted: RemovedComponents<NoAi>,
    mut reqs: ResMut<Requests>,
) {
    for e in lifted.read() {
        reqs.0.push(Req::Call(e, thaw_held));
    }
    for e in ev.eye_entered_water.iter() {
        if matches!(soaks.get(e), Ok((s, false)) if s.0.trigger == Trigger::Water) {
            reqs.0.push(Req::Call(e, mark_and_wake));
        }
    }
    for e in dry_in.iter() {
        if matches!(soaks.get(e), Ok((s, false)) if s.0.trigger == Trigger::Powder) {
            reqs.0.push(Req::Call(e, mark_and_wake));
        }
    }
    for e in ev.eye_left_water.iter().chain(ev.left_fluid.iter()) {
        leave(e, Trigger::Water, &soaks, &flipped, &mut reqs);
    }
    for e in dry_out.read() {
        leave(e, Trigger::Powder, &soaks, &flipped, &mut reqs);
    }
}
/// The trigger of `t` is gone: the count ends, or the event of its start is dropped.
fn leave(e: Entity, t: Trigger, soaks: &Query<(&Soak, Has<Soaking>)>, flipped: &Query<(), With<Flip>>, reqs: &mut Requests) {
    match soaks.get(e) {
        // The cancel also drops a count frozen under `NoAi`, which has no running goal to end it.
        Ok((s, true)) if s.0.trigger == t => {
            reqs.0.push(Req::End(e, s.1));
            reqs.0.push(Req::Call(e, cancel));
        }
        Ok((s, false)) if s.0.trigger == t && flipped.contains(e) => reqs.0.push(Req::Call(e, clear_flip)),
        _ => {}
    }
}
/// The event is read one tick after the change: the eyes went under at the previous tick.
fn mark_and_wake(w: &mut World, e: Entity) {
    let now = now_of(w, e);
    w.entity_mut(e).insert(Flip(now.saturating_sub(1)));
    wake_it(w, e);
}
fn clear_flip(w: &mut World, e: Entity) {
    w.entity_mut(e).remove::<Flip>();
}
fn wake_it(w: &mut World, e: Entity) {
    crate::goals::wake(w, e, &MODULE);
}
fn cancel(w: &mut World, e: Entity) {
    w.entity_mut(e).remove::<(Soaking, Converting, Held)>();
    crate::goals::end(w, e, &MODULE);
}
/// A deadline: the soak is over (the conversion begins, if the eyes are still under) or the conversion is. A deadline of a count that was
/// cancelled and begun again is not this count's: only the one at `Soaking::at` counts.
fn due(w: &mut World, e: Entity) {
    let (Some(s), Some(p)) = (w.get::<Soaking>(e).copied(), w.get::<Soak>(e).copied()) else { return };
    let now = now_of(w, e);
    if now != s.at {
        return;
    }
    if !on(w, e, p.0.trigger) {
        cancel(w, e);
    } else if !s.converting {
        let ticks = p.0.convert + 1;
        let at = now + ticks.max(0) as u64;
        w.entity_mut(e).insert((Soaking { converting: true, at, began: s.began }, Converting { until: at }));
        crate::cow::after(w, e, ticks, due);
    } else {
        w.entity_mut(e).remove::<(Soaking, Converting)>();
        crate::conversion::convert_or_ask(w, e, p.0.into, crate::conversion::ConvertKeep { post: crate::conversion::Post::Tracker { sound: p.0.sound }, ..crate::conversion::ConvertKeep::ALL });
    }
}

/// `InWaterTime` of a zombie with no count (`convertsInWater` false, so its tracker never ticks): 0 while the eyes are under, else -1.
pub fn affliction_without_count(w: &World, e: Entity) -> i32 {
    if eyes_under(w, e) { 0 } else { -1 }
}
/// `(InWaterTime, DrownedConversionTime)` of the count in progress, as the tracker saves them (-1: none).
pub fn saved(w: &World, e: Entity) -> Option<(i32, i32)> {
    let p = w.get::<Soak>(e)?.0;
    let Some(s) = w.get::<Soaking>(e) else {
        // The eyes went under at this tick and the change is read at the next one: the tick it went under counts already.
        if let Some(f) = w.get::<Flip>(e) {
            return Some((now_of(w, e).saturating_sub(f.0) as i32 + 1, -1));
        }
        return on(w, e, p.trigger).then_some((1, -1));
    };
    let left = ticks_left(w, e, *s) as i32;
    // `ConversionTracker` saves its affliction only while the eyes were under at the last tick (`isAfflicted`, the cached `fluidOnEyes`).
    let under = on(w, e, p.trigger);
    if s.converting {
        Some((if under { p.soak } else { -1 }, (left - 1).max(0)))
    } else if under {
        Some(((p.soak - left).max(0), -1))
    } else {
        Some((-1, -1))
    }
}
/// `(affliction, conversion)` the tracker saves for a count of trigger `t`: -1 for each when no count runs (`ConversionTracker`). `None` for
/// a creature whose count has another trigger.
pub fn tracker_saved(w: &World, e: Entity, t: Trigger) -> Option<(i32, i32)> {
    if w.get::<Soak>(e)?.0.trigger != t {
        return None;
    }
    Some(saved(w, e).unwrap_or((-1, -1)))
}
/// Reads a saved count of trigger `t` (`converting`: the conversion time; else the affliction time) when the creature has that trigger.
pub fn load_tracker(w: &mut World, e: Entity, t: Trigger, converting: bool, v: i32) {
    if w.get::<Soak>(e).is_none_or(|s| s.0.trigger != t) {
        return;
    }
    if converting && v >= 0 {
        resume(w, e, true, v);
    } else if !converting && v > 0 && w.get::<Soaking>(e).is_none() {
        resume(w, e, false, v);
    }
}
/// A count read from a save: `converting` with `left` ticks of conversion left, or `left` ticks already soaked. The goal is woken: it ends
/// the count at once if the eyes are not under.
pub fn resume(w: &mut World, e: Entity, converting: bool, left: i32) {
    let Some(p) = w.get::<Soak>(e).map(|s| s.0) else { return };
    let now = now_of(w, e);
    let ticks;
    if converting {
        ticks = left.max(0) + 1;
        let at = now + ticks as u64;
        w.entity_mut(e).insert((Soaking { converting: true, at, began: now }, Converting { until: at }));
    } else {
        ticks = (p.soak - left).max(0);
        w.entity_mut(e).insert(Soaking { converting: false, at: now + ticks as u64, began: (now + 1).saturating_sub(left.max(0) as u64) });
    }
    // Held until the next tick: `NoAi` may be loaded after this key, and then the count waits for its lift.
    hold(w, e, ticks as u64);
    w.resource_mut::<Requests>().0.push(Req::Call(e, thaw_held));
    wake_it(w, e);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cow::{Herd, SpeciesTable, spawn_species};
    use crate::dragon::flight::NoAi;
    use horizon_core::nbt::Tag;

    fn guard(test: &str) -> bool {
        if std::env::var_os("HORIZON_TEST_RESOURCES").is_none() {
            crate::cow::skip_note(test, "HORIZON_TEST_RESOURCES is not set");
            return true;
        }
        false
    }
    /// A zombie in the water (eyes under), its eyes-under event not yet read.
    fn zombie() -> (Herd, Entity) {
        let mut h = Herd::with_slab_awake(60, true, false);
        h.set_daylight(false);
        let sp = *h.world.resource::<SpeciesTable>().0.iter().find(|s| s.name == "minecraft:zombie").unwrap();
        let e = spawn_species(&mut h.world, &sp, 0.5, 0.5, 61);
        h.world.entity_mut(e).insert(FluidState { in_water: true, eye_in_water: true, ..Default::default() });
        (h, e)
    }
    fn run_to(h: &mut Herd, e: Entity, tick: u64) {
        while now_of(&h.world, e) < tick {
            h.tick();
        }
    }
    fn converted(h: &Herd, e: Entity) -> bool {
        h.world.get_entity(e).is_err()
    }
    fn in_water_time(h: &Herd, e: Entity) -> Option<i32> {
        match crate::nbt::get(&h.world, e, "InWaterTime") {
            Some(Tag::Int(v)) => Some(v),
            _ => None,
        }
    }

    #[test]
    fn a_zombie_summoned_in_water_saves_no_affliction_before_its_first_tick() {
        if guard("a_zombie_summoned_in_water_saves_no_affliction_before_its_first_tick") {
            return;
        }
        let mut h = Herd::with_slab_awake(60, true, false);
        h.set_daylight(false);
        let sp = *h.world.resource::<SpeciesTable>().0.iter().find(|s| s.name == "minecraft:zombie").unwrap();
        let e = spawn_species(&mut h.world, &sp, 0.5, 0.5, 61);
        let mut c = crate::nbt::save(&h.world, e).expect("an NBT");
        c.insert("NoAI".into(), Tag::Byte(1));
        c.insert("InWaterTime".into(), Tag::Int(600));
        c.insert("DrownedConversionTime".into(), Tag::Int(100));
        crate::nbt::load(&mut h.world, e, &c);
        assert_eq!(in_water_time(&h, e), Some(-1), "no fluid pass yet: vanilla's fluidOnEyes is empty, so no affliction is saved");
    }

    #[test]
    fn a_drowned_under_water_saves_no_count_and_no_affliction_when_out() {
        if guard("a_drowned_under_water_saves_no_count_and_no_affliction_when_out") {
            return;
        }
        let mut h = Herd::with_slab_awake(60, true, false);
        h.set_daylight(false);
        let sp = *h.world.resource::<SpeciesTable>().0.iter().find(|s| s.name == "minecraft:drowned").unwrap();
        let e = spawn_species(&mut h.world, &sp, 0.5, 0.5, 61);
        h.world.entity_mut(e).insert(FluidState { in_water: true, eye_in_water: true, ..Default::default() });
        let t0 = now_of(&h.world, e);
        run_to(&mut h, e, t0 + 5);
        assert_eq!(in_water_time(&h, e), Some(0), "convertsInWater is false: the tracker never counts, the eyes under save 0");
        assert!(!converted(&h, e), "no conversion count for a drowned");
        h.world.entity_mut(e).insert(FluidState::default());
        assert_eq!(in_water_time(&h, e), Some(-1), "the eyes out at the last tick: no affliction saved");
    }

    #[test]
    fn a_count_loaded_under_no_ai_waits_for_the_lift() {
        if guard("a_count_loaded_under_no_ai_waits_for_the_lift") {
            return;
        }
        let (mut h, e) = zombie();
        let mut c = crate::nbt::save(&h.world, e).expect("an NBT");
        c.insert("NoAI".into(), Tag::Byte(1));
        c.insert("InWaterTime".into(), Tag::Int(600));
        c.insert("DrownedConversionTime".into(), Tag::Int(100));
        crate::nbt::load(&mut h.world, e, &c);
        let t0 = now_of(&h.world, e);
        run_to(&mut h, e, t0 + 150);
        assert!(!converted(&h, e), "frozen by NoAi: no conversion");
        h.world.entity_mut(e).remove::<NoAi>();
        let lift = now_of(&h.world, e);
        run_to(&mut h, e, lift + 100);
        assert!(!converted(&h, e), "the count is 101 ticks from the lift");
        run_to(&mut h, e, lift + 101);
        assert!(converted(&h, e), "conversionTime went below 0 at the 101st tick");
    }

    #[test]
    fn a_count_frozen_by_no_ai_resumes_on_the_tick_it_is_lifted() {
        if guard("a_count_frozen_by_no_ai_resumes_on_the_tick_it_is_lifted") {
            return;
        }
        let (mut h, e) = zombie();
        let t0 = now_of(&h.world, e);
        h.world.resource_mut::<Events>().eye_entered_water.push(e);
        run_to(&mut h, e, t0 + 100);
        h.world.entity_mut(e).insert(NoAi);
        run_to(&mut h, e, t0 + 200);
        h.world.entity_mut(e).remove::<NoAi>();
        run_to(&mut h, e, t0 + 698);
        assert!(h.world.get::<Soaking>(e).is_some_and(|s| !s.converting), "the count resumes 499 ticks before its end");
        h.tick();
        assert!(h.world.get::<Soaking>(e).is_some_and(|s| s.converting), "600th tick is t0 + 699 with the lift at t0 + 200");
    }

    #[test]
    fn in_water_time_counts_from_the_tick_the_eyes_go_under() {
        if guard("in_water_time_counts_from_the_tick_the_eyes_go_under") {
            return;
        }
        let (mut h, e) = zombie();
        h.world.entity_mut(e).insert(FluidState::default());
        let mut seen = Vec::new();
        // The eyes go under during tick 1 (the change), the goal reads it at tick 2.
        h.world.entity_mut(e).insert(FluidState { in_water: true, eye_in_water: true, ..Default::default() });
        for k in 1..=12 {
            h.tick();
            seen.push(in_water_time(&h, e));
            if k == 1 {
                h.world.resource_mut::<Events>().eye_entered_water.push(e);
            }
        }
        assert_eq!(seen, (1..=12).map(Some).collect::<Vec<_>>());
    }
}
