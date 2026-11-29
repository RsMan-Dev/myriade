//! The ECS's entities as the trackers send them: the ones the world modified since the last tick, the ones it removed, and the
//! ones near a player who changed section. Each is read through the bridge's view; nothing walks the whole world.
use super::super::Game;
use bevy_ecs::entity::Entity;
use myriade_engine::{fast_hash::FxHashSet, lan::entity::EntityState};
use horizon_ecs_proto::bridge::host::Select;
use horizon_protocol::entity_data::{Value, serializer};

fn section(p: [f64; 3]) -> [i32; 3] {
    p.map(|v| (v.floor() as i32) >> 4)
}

impl Game<'_> {
    /// The tracker's state of `e`, under its network id (linked on its first follow). None when `e` sleeps: a sleeping entity
    /// stays tracked and sends nothing, and is not removed.
    pub(in crate::game) fn ecs_state(&mut self, e: Entity, attributes: bool, meta: bool) -> Option<EntityState> {
        // The sleep test comes before the id is linked: a sleeping entity gets no id and no state. `fill` uses the id only for the state's
        // own `id` field, written once it is linked.
        let mut state = EntityState::default();
        if !self.ecs.view_state(e, 0, &mut state) {
            return None;
        }
        self.ecs.clear_motion_sync(e);
        let id = self.ecs.id_for(e, &mut || {
            self.next_entity += 1;
            self.next_entity
        });
        state.id = id as i32;
        // The metadata only when it may have changed (`meta`): an entity that only moved or turned leaves what was sent, as for the attributes.
        if meta {
            self.ecs.metadata(e, &mut state.meta);
            // An item's stack goes under entry 8 (`ItemEntity.DATA_ITEM`), converted with the registries as the equipment is.
            if let Some(stack) = self.ecs.ecs().and_then(|w| w.item_stack(e))
                && let Some(host) = self.lan.as_mut()
            {
                state.meta.push((8, serializer::ITEM_STACK, Value::Item(host.hub.stack(&Some(stack)))));
            }
            // The ECS sends only what differs from the default: a left-out entry goes back to it (air 300 and health 1 are not zero).
            state.zero_defaults = true;
            state.defaults.push((1, serializer::INT, Value::Int(300)));
            state.defaults.push((9, serializer::FLOAT, Value::Float(1.0)));
            state.defaults.extend_from_slice(self.ecs.special_defaults(e));
        } else {
            // `fill` wrote the entries of a fishing hook: none of it is a full reading.
            state.meta.clear();
            state.keep_meta = true;
        }
        // The attribute instances only when they changed or the entity is being paired: a state without them leaves what was sent.
        if attributes {
            state.attributes = self.ecs_attributes(e, &state.kind);
        }
        Some(state)
    }

    /// `tick_lan` for an ECS level: the tracker's pass over the modified entities, the removed ids, and the entities near the
    /// players who changed section (their pairs are checked again). Nothing when no ECS runs or nothing changed.
    /// The tracker's pass over the ECS changes, before the entities tick: the guests' sections, the modified entities and the periodic ones.
    pub(in crate::game) fn track_ecs(&mut self) {
        if !self.ecs.is_active() {
            return;
        }
        // The players whose section changed since their last pairing (a teleport, a join, an arrival from another level), or who
        // sent an accepted position: `ChunkMap.move` checks every pair again.
        let mut moved: Vec<([f64; 3], i32)> = Vec::new();
        match self.lan.as_mut() {
            Some(host) => {
                let dimension = host.hub.config.dimension.clone();
                host.hub.guests.update_all(|g| {
                    let accepted = std::mem::take(&mut g.ecs_moved);
                    if !g.placed_in(&dimension) {
                        g.ecs_section = None;
                    } else if accepted || g.ecs_section != Some(section(g.position)) {
                        g.ecs_section = Some(section(g.position));
                        moved.push((g.position, g.view_distance));
                    }
                });
            }
            None => return,
        }
        let dirty = self.ecs.drain_attribute_changes();
        let pairing = !moved.is_empty();
        let mut changed = Vec::new();
        let mut done = FxHashSet::default();
        for (e, written) in self.ecs.drain_modified() {
            // `dirty` is sorted by `to_bits` (`drain_attribute_changes`).
            let with = pairing || dirty.binary_search_by_key(&e.to_bits(), |x| x.to_bits()).is_ok();
            done.insert(e);
            changed.extend(self.ecs_state(e, with, pairing || written || with));
        }
        for &e in dirty.iter().filter(|e| !done.contains(*e)) {
            changed.extend(self.ecs_state(e, true, true));
        }
        let mut seen: FxHashSet<i32> = changed.iter().map(|s| s.id).collect();
        for (at, view) in moved {
            // A client sees no further than its view distance (`sees`), so the entities within it are the ones to pair.
            let q = Select { kind: None, tag: None, near: Some((at, f64::from(view * 16))), limit: usize::MAX };
            for e in self.ecs.select(&q) {
                if let Some(s) = self.ecs_state(e, true, true)
                    && seen.insert(s.id)
                {
                    changed.push(s);
                }
            }
        }
        // `ChunkMap.tick`: the entities due at this tick are sent every 60 ticks of their age, changed or not.
        let due = match self.lan.as_mut() {
            Some(host) => {
                let now = host.hub.ticks as u32;
                host.hub.periodic_due(now)
            }
            None => Vec::new(),
        };
        for id in due {
            if !seen.contains(&id)
                && let Some(e) = self.ecs.entity_of(id as u32)
                && let Some(mut s) = self.ecs_state(e, false, false)
            {
                s.periodic = true;
                changed.push(s);
            }
        }
        if !changed.is_empty()
            && let Some(host) = self.lan.as_mut()
        {
            host.hub.track_changed(&changed, &[]);
        }
    }

    /// The removed ECS entities and their events, after the tick's sends (`tick_lan`).
    pub(in crate::game) fn tick_lan_ecs(&mut self) {
        if !self.ecs.is_active() {
            return;
        }
        let gone = self.ecs.drain_removed();
        // `Level.broadcastEntityEvent` goes out at the call, before the sends of the tick: the events of the removed and of the paired
        // entities go now, the others wait for their AddEntity.
        let (sent, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.lan_entity_events)
            .into_iter()
            .partition(|(id, _)| gone.contains(id) || self.lan.as_ref().is_some_and(|h| h.hub.is_paired(*id)));
        self.lan_entity_events = later;
        if let Some(host) = self.lan.as_mut() {
            for (id, event) in sent {
                host.hub.entity_event(id, event);
            }
        }
        if let Some(host) = self.lan.as_mut()
            && !gone.is_empty()
        {
            host.hub.track_changed(&[], &gone);
        }
    }
}
