//! Chronological history of detected note events.

use std::collections::VecDeque;

use crate::types::NoteEvent;

/// Shortest duration a manually created or edited note may have.
pub const MIN_EDIT_NOTE_SEC: f64 = 0.020;

pub struct NoteHistory {
    events: VecDeque<NoteEvent>,
    max_events: usize,
    max_age_sec: f64,
}

impl NoteHistory {
    pub fn new(max_events: usize, max_age_sec: f64) -> Self {
        let max_age_sec = if max_age_sec.is_nan() {
            0.0
        } else {
            max_age_sec.max(0.0)
        };
        Self {
            events: VecDeque::with_capacity(max_events.min(4096)),
            max_events,
            max_age_sec,
        }
    }

    /// Creates a history with no time-based expiration and no 512-event FIFO cap.
    pub fn new_permanent() -> Self {
        Self::new(usize::MAX, f64::INFINITY)
    }

    /// Starts a new active event. Only an already-active event with the same `id`
    /// is closed first; different active events coexist. Never evicts an active event.
    pub fn begin_event(&mut self, mut ev: NoteEvent) {
        ev.start_sec = if ev.start_sec.is_finite() {
            ev.start_sec
        } else {
            0.0
        };
        ev.end_sec = if ev.end_sec.is_finite() {
            ev.end_sec.max(ev.start_sec)
        } else {
            ev.start_sec
        };
        ev.avg_cents = if ev.avg_cents.is_finite() {
            ev.avg_cents
        } else {
            0.0
        };
        ev.confidence = if ev.confidence.is_finite() {
            ev.confidence.clamp(0.0, 1.0)
        } else {
            0.0
        };
        ev.is_active = true;

        if let Some(prev) = self
            .events
            .iter_mut()
            .rev()
            .find(|p| p.id == ev.id && p.is_active)
        {
            prev.end_sec = ev.start_sec.max(prev.start_sec);
            prev.is_active = false;
        }

        if self
            .events
            .back()
            .is_some_and(|b| b.start_sec > ev.start_sec)
        {
            let idx = self.events.partition_point(|e| e.start_sec <= ev.start_sec);
            self.events.insert(idx, ev);
        } else {
            self.events.push_back(ev);
        }
        self.evict_over_cap();
    }

    /// Updates the active event with `id`. Returns `false` if it is not active.
    pub fn update_event(&mut self, id: u64, end_sec: f64, avg_cents: f32, confidence: f32) -> bool {
        match self
            .events
            .iter_mut()
            .rev()
            .find(|ev| ev.id == id && ev.is_active)
        {
            Some(ev) => {
                if end_sec.is_finite() {
                    ev.end_sec = end_sec.max(ev.start_sec);
                }
                if avg_cents.is_finite() {
                    ev.avg_cents = avg_cents;
                }
                if confidence.is_finite() {
                    ev.confidence = confidence.clamp(0.0, 1.0);
                }
                true
            }
            None => false,
        }
    }

    /// Closes the active event with `id`. Returns `false` if it is not active.
    pub fn close_event(&mut self, id: u64, end_sec: f64) -> bool {
        match self
            .events
            .iter_mut()
            .rev()
            .find(|ev| ev.id == id && ev.is_active)
        {
            Some(ev) => {
                if end_sec.is_finite() {
                    ev.end_sec = end_sec.max(ev.start_sec);
                }
                ev.is_active = false;
                true
            }
            None => false,
        }
    }

    /// Sets `is_active = false` and `end_sec` on every active event.
    pub fn close_active(&mut self, end_sec: f64) {
        for ev in self.events.iter_mut().filter(|ev| ev.is_active) {
            if end_sec.is_finite() {
                ev.end_sec = end_sec.max(ev.start_sec);
            }
            ev.is_active = false;
        }
    }

    /// Drops completed events older than `max_age_sec`, then applies the FIFO cap.
    /// Active events are never evicted.
    pub fn prune(&mut self, now_sec: f64) {
        let cutoff = if now_sec.is_finite() && self.max_age_sec.is_finite() {
            Some(now_sec - self.max_age_sec)
        } else {
            None
        };

        self.events
            .retain(|ev| ev.is_active || !cutoff.is_some_and(|c| ev.end_sec < c));
        self.evict_over_cap();
    }

    /// Truncates history for punch-in recording: drops events starting at or after
    /// `time_sec` and trims any event spanning `time_sec` to end there (inactive).
    /// Non-finite input is a no-op; negative input clamps to `0.0`.
    pub fn truncate_from(&mut self, time_sec: f64) {
        if !time_sec.is_finite() {
            return;
        }
        let t = time_sec.max(0.0);
        self.events.retain(|ev| ev.start_sec < t);
        for ev in self.events.iter_mut() {
            if ev.is_active || ev.end_sec > t {
                ev.end_sec = t.max(ev.start_sec);
                ev.is_active = false;
            }
        }
    }

    /// Drops completed events only; keeps the active one.
    pub fn clear(&mut self) {
        self.events.retain(|ev| ev.is_active);
    }

    /// Removes the event with `id`, keeping the rest in chronological order.
    pub fn remove_by_id(&mut self, id: u64) -> bool {
        match self.events.iter().position(|ev| ev.id == id) {
            Some(idx) => {
                self.events.remove(idx);
                true
            }
            None => false,
        }
    }

    /// Smallest unused id, always at least `1`.
    pub fn next_free_id(&self) -> u64 {
        self.events
            .iter()
            .map(|ev| ev.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1)
            .max(1)
    }

    /// Inserts a completed manual note at the sorted position by `start_sec`.
    ///
    /// Bounds are clamped (`start_sec >= 0.0`, `end_sec >= start_sec + MIN_EDIT_NOTE_SEC`,
    /// `midi <= 127`); `id == 0` or a colliding id is replaced by `next_free_id()`.
    /// Returns the assigned id, or `None` if either bound is non-finite.
    pub fn insert_manual_note(&mut self, mut ev: NoteEvent) -> Option<u64> {
        if !ev.start_sec.is_finite() || !ev.end_sec.is_finite() {
            return None;
        }
        ev.start_sec = ev.start_sec.max(0.0);
        ev.end_sec = ev.end_sec.max(ev.start_sec + MIN_EDIT_NOTE_SEC);
        ev.midi = ev.midi.min(127);
        ev.avg_cents = if ev.avg_cents.is_finite() {
            ev.avg_cents
        } else {
            0.0
        };
        ev.confidence = if ev.confidence.is_finite() {
            ev.confidence.clamp(0.0, 1.0)
        } else {
            1.0
        };
        ev.is_active = false;
        if ev.id == 0 || self.events.iter().any(|e| e.id == ev.id) {
            ev.id = self.next_free_id();
        }

        let id = ev.id;
        let idx = self.events.partition_point(|e| e.start_sec <= ev.start_sec);
        self.events.insert(idx, ev);
        self.evict_over_cap();
        Some(id)
    }

    /// Updates pitch and time bounds of the completed note with `id`, re-sorting if
    /// `start_sec` moved. Returns `false` for an unknown/active note or non-finite bounds.
    pub fn update_note(&mut self, id: u64, midi: u8, start_sec: f64, end_sec: f64) -> bool {
        if !start_sec.is_finite() || !end_sec.is_finite() {
            return false;
        }
        let Some(pos) = self.events.iter().position(|ev| ev.id == id) else {
            return false;
        };
        if self.events[pos].is_active {
            return false;
        }

        let start = start_sec.max(0.0);
        let end = end_sec.max(start + MIN_EDIT_NOTE_SEC);
        let moved = self.events[pos].start_sec != start;
        {
            let ev = &mut self.events[pos];
            ev.midi = midi.min(127);
            ev.start_sec = start;
            ev.end_sec = end;
        }

        if moved {
            let ev = self.events.remove(pos).expect("position came from iter");
            let idx = self.events.partition_point(|e| e.start_sec <= ev.start_sec);
            self.events.insert(idx, ev);
        }
        true
    }

    /// Drops everything, including the active event.
    pub fn reset(&mut self) {
        self.events.clear();
    }

    /// Chronological, contiguous.
    pub fn events(&mut self) -> &[NoteEvent] {
        self.events.make_contiguous()
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    /// Most recently started active event, if any.
    #[cfg(test)]
    pub fn active(&self) -> Option<&NoteEvent> {
        self.events.iter().rev().find(|ev| ev.is_active)
    }

    fn evict_over_cap(&mut self) {
        while self.events.len() > self.max_events {
            match self.events.iter().position(|ev| !ev.is_active) {
                Some(idx) => {
                    self.events.remove(idx);
                }
                None => break,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_event(id: u64, start: f64, end: f64) -> NoteEvent {
        NoteEvent {
            id,
            midi: 69,
            start_sec: start,
            end_sec: end,
            avg_cents: 0.0,
            confidence: 0.9,
            is_active: true,
        }
    }

    #[test]
    fn fifo_cap_keeps_active_last() {
        let mut h = NoteHistory::new(512, 60.0);
        for i in 1..=600u64 {
            let t = i as f64 * 0.05;
            h.begin_event(mk_event(i, t, t + 0.04));
            if i < 600 {
                h.close_active(t + 0.04);
            }
        }

        assert_eq!(h.len(), 512);
        let active = h.active().expect("last event must stay active");
        assert_eq!(active.id, 600);

        let evs = h.events();
        assert_eq!(evs.len(), 512);
        assert_eq!(evs[0].id, 89); // oldest 88 dropped
        assert_eq!(evs.last().unwrap().id, 600);
        assert!(evs.last().unwrap().is_active);
        assert!(evs[..511].iter().all(|e| !e.is_active));
    }

    #[test]
    fn age_prune() {
        let mut h = NoteHistory::new(512, 60.0);
        h.begin_event(mk_event(1, 5.0, 10.0));
        h.close_active(10.0);
        h.begin_event(mk_event(2, 45.0, 50.0));
        h.close_active(50.0);
        h.begin_event(mk_event(3, 95.0, 99.0));
        h.close_active(99.0);
        h.begin_event(mk_event(4, 99.5, 100.0));

        h.prune(100.0);

        let ids: Vec<u64> = h.events().iter().map(|e| e.id).collect();
        assert_eq!(ids, vec![2, 3, 4]);
        assert_eq!(h.active().unwrap().id, 4);
    }

    #[test]
    fn clear_keeps_active() {
        let mut h = NoteHistory::new(512, 60.0);
        h.begin_event(mk_event(1, 0.0, 0.5));
        h.close_active(0.5);
        h.begin_event(mk_event(2, 1.0, 1.5));

        h.clear();

        assert_eq!(h.len(), 1);
        assert_eq!(h.active().unwrap().id, 2);
    }

    #[test]
    fn reset_drops_all() {
        let mut h = NoteHistory::new(512, 60.0);
        h.begin_event(mk_event(1, 0.0, 0.5));
        h.close_active(0.5);
        h.begin_event(mk_event(2, 1.0, 1.5));

        h.reset();

        assert!(h.is_empty());
        assert_eq!(h.len(), 0);
        assert!(h.active().is_none());
    }

    #[test]
    fn remove_by_id_removes_only_the_target() {
        let mut h = NoteHistory::new_permanent();
        h.begin_event(mk_event(1, 0.0, 0.5));
        h.close_active(0.5);
        h.begin_event(mk_event(2, 1.0, 1.5));
        h.close_active(1.5);
        h.begin_event(mk_event(3, 2.0, 2.5));

        assert!(h.remove_by_id(2)); // completed event
        let ids: Vec<u64> = h.events().iter().map(|e| e.id).collect();
        assert_eq!(ids, vec![1, 3]);
        assert_eq!(h.active().unwrap().id, 3);

        assert!(h.remove_by_id(3)); // active event
        assert!(h.active().is_none());
        assert_eq!(h.len(), 1);

        assert!(!h.remove_by_id(42)); // unknown id
        assert_eq!(h.len(), 1);
    }

    #[test]
    fn events_contiguous_and_chronological() {
        let mut h = NoteHistory::new(4, 60.0);
        // Push/pop past capacity to force VecDeque wraparound.
        for i in 1..=10u64 {
            let t = i as f64;
            h.begin_event(mk_event(i, t, t + 0.5));
            if i < 10 {
                h.close_active(t + 0.5);
            }
        }
        let evs = h.events();
        assert_eq!(evs.len(), 4);
        for w in evs.windows(2) {
            assert!(w[0].id < w[1].id);
            assert!(w[0].end_sec <= w[1].start_sec);
        }
        assert!(evs.last().unwrap().is_active);
    }

    #[test]
    fn permanent_history_never_prunes_by_time() {
        let mut h = NoteHistory::new_permanent();
        for i in 1..=100u64 {
            let end = 0.5 + (i as f64 - 1.0) * 29.5 / 99.0; // ends 0.5 ..= 30.0 s
            h.begin_event(mk_event(i, end - 0.25, end));
            h.close_active(end);
        }

        h.prune(86_400.0); // 24 hours later
        h.prune(f64::NAN); // non-finite input must not panic or evict
        h.prune(f64::INFINITY);
        h.prune(f64::NEG_INFINITY);

        assert_eq!(h.len(), 100);
        let evs = h.events();
        assert_eq!(evs.len(), 100);
        assert!(evs.windows(2).all(|w| w[0].start_sec <= w[1].start_sec)); // chronological order
        assert_eq!(evs[0].id, 1);
        assert_eq!(evs[99].id, 100);
    }

    #[test]
    fn permanent_history_retains_more_than_512_events() {
        let mut h = NoteHistory::new_permanent();
        for i in 1..=10_000u64 {
            let t = i as f64;
            h.begin_event(mk_event(i, t, t + 0.5));
            h.close_active(t + 0.5);
        }

        h.prune(10_000.0);

        assert_eq!(h.len(), 10_000);
        let evs = h.events();
        assert_eq!(evs.len(), 10_000);
        assert_eq!(evs[0].id, 1); // first event preserved, no FIFO eviction
        assert_eq!(evs[9_999].id, 10_000);
    }

    #[test]
    fn truncate_from_drops_later_and_trims_spanning_event() {
        let mut h = NoteHistory::new_permanent();
        h.begin_event(mk_event(1, 0.0, 1.0));
        h.close_active(1.0);
        h.begin_event(mk_event(2, 1.5, 3.0));
        h.close_active(3.0);
        h.begin_event(mk_event(3, 3.5, 4.5));
        h.close_active(4.5);

        h.truncate_from(2.0);

        let evs = h.events();
        assert_eq!(evs.len(), 2);
        assert_eq!(evs[0].id, 1);
        assert_eq!(evs[0].end_sec, 1.0);
        assert!(!evs[0].is_active);
        assert_eq!(evs[1].id, 2);
        assert_eq!(evs[1].end_sec, 2.0);
        assert!(!evs[1].is_active);
        assert!(h.active().is_none());
    }

    #[test]
    fn truncate_from_closes_active_event() {
        let mut h = NoteHistory::new_permanent();
        h.begin_event(mk_event(1, 1.0, 1.0));
        h.update_event(1, 5.0, 0.0, 0.9);

        h.truncate_from(2.0);

        let evs = h.events();
        assert_eq!(evs.len(), 1);
        assert_eq!(evs[0].end_sec, 2.0);
        assert!(!evs[0].is_active);
        assert!(h.active().is_none());
    }

    #[test]
    fn truncate_from_zero_and_negative_clears_all() {
        for t in [0.0, -5.0] {
            let mut h = NoteHistory::new_permanent();
            for i in 1..=5u64 {
                let start = i as f64;
                h.begin_event(mk_event(i, start, start + 0.5));
                h.close_active(start + 0.5);
            }

            h.truncate_from(t);

            assert!(h.is_empty(), "truncate_from({t}) must clear all events");
        }
    }

    #[test]
    fn truncate_from_nan_is_noop() {
        let mut h = NoteHistory::new_permanent();
        h.begin_event(mk_event(1, 1.0, 2.0));
        h.close_active(2.0);
        h.begin_event(mk_event(2, 3.0, 4.0));
        h.close_active(4.0);

        h.truncate_from(f64::NAN);

        let evs = h.events();
        assert_eq!(evs.len(), 2);
        assert_eq!(evs[0].end_sec, 2.0);
        assert_eq!(evs[1].end_sec, 4.0);
    }

    #[test]
    fn begin_event_while_active_closes_previous_or_panics_never() {
        let mut h = NoteHistory::new(512, 60.0);
        h.begin_event(mk_event(1, 0.5, 0.8));
        h.begin_event(mk_event(2, 1.2, 1.2));

        // Different ids coexist; the first stays active.
        let evs = h.events();
        assert_eq!(evs.len(), 2);
        assert!(evs[0].is_active);
        assert!(evs[1].is_active);

        // Re-beginning the same id closes the previous instance.
        h.begin_event(mk_event(2, 1.5, 1.5));
        let evs = h.events();
        assert_eq!(evs.len(), 3);
        assert!(evs[0].is_active);
        assert!(!evs[1].is_active);
        assert_eq!(evs[1].end_sec, 1.5);
        assert!(evs[2].is_active);
        assert_eq!(evs[2].start_sec, 1.5);
    }

    #[test]
    fn begin_event_preserves_sorted_order_with_manual_notes() {
        let mut h = NoteHistory::new_permanent();
        h.insert_manual_note(manual(0, 64, 10.0, 10.5)).unwrap();
        h.begin_event(mk_event(2, 5.0, 6.0));
        h.insert_manual_note(manual(0, 62, 7.0, 7.5)).unwrap();

        let evs = h.events();
        let starts: Vec<f64> = evs.iter().map(|e| e.start_sec).collect();
        assert_eq!(starts, vec![5.0, 7.0, 10.0]);
        assert!(evs.windows(2).all(|w| w[0].start_sec <= w[1].start_sec));
    }

    #[test]
    fn multiple_active_events_coexist() {
        let mut h = NoteHistory::new(512, 60.0);
        h.begin_event(mk_event(1, 0.0, 0.0));
        h.begin_event(mk_event(2, 0.1, 0.1));

        assert_eq!(h.len(), 2);
        assert!(h.events().iter().all(|ev| ev.is_active));
        assert_eq!(h.active().unwrap().id, 2, "active() is the newest");

        assert!(h.update_event(1, 0.5, 0.0, 0.9));
        assert_eq!(h.events()[0].end_sec, 0.5);
        assert_eq!(h.events()[1].end_sec, 0.1);
    }

    #[test]
    fn close_event_by_id_leaves_others_active() {
        let mut h = NoteHistory::new(512, 60.0);
        h.begin_event(mk_event(1, 0.0, 0.0));
        h.begin_event(mk_event(2, 0.1, 0.1));

        assert!(h.close_event(1, 0.4));
        assert!(!h.close_event(1, 0.4), "already closed");
        assert!(!h.events()[0].is_active);
        assert_eq!(h.events()[0].end_sec, 0.4);
        assert!(h.events()[1].is_active);
        assert_eq!(h.active().unwrap().id, 2);
    }

    fn manual(id: u64, midi: u8, start: f64, end: f64) -> NoteEvent {
        NoteEvent {
            id,
            midi,
            start_sec: start,
            end_sec: end,
            avg_cents: 0.0,
            confidence: 0.0,
            is_active: true,
        }
    }

    #[test]
    fn insert_manual_note_maintains_sorted_order() {
        let mut h = NoteHistory::new_permanent();
        let a = h.insert_manual_note(manual(0, 60, 2.0, 2.5)).unwrap();
        let b = h.insert_manual_note(manual(0, 62, 0.5, 1.0)).unwrap();
        let c = h.insert_manual_note(manual(0, 64, 1.5, 1.4)).unwrap();
        assert_ne!(a, b);
        assert_ne!(b, c);
        assert_ne!(a, c);

        let evs = h.events();
        let starts: Vec<f64> = evs.iter().map(|e| e.start_sec).collect();
        assert_eq!(starts, vec![0.5, 1.5, 2.0]);
        assert!(evs.iter().all(|e| !e.is_active));
        assert!(evs
            .iter()
            .all(|e| e.end_sec >= e.start_sec + MIN_EDIT_NOTE_SEC));
    }

    #[test]
    fn update_note_resorts_on_start_change() {
        let mut h = NoteHistory::new_permanent();
        let first = h.insert_manual_note(manual(0, 60, 0.0, 0.5)).unwrap();
        h.insert_manual_note(manual(0, 62, 1.0, 1.5)).unwrap();
        h.insert_manual_note(manual(0, 64, 2.0, 2.5)).unwrap();

        assert!(h.update_note(first, 65, 3.0, 3.4));

        let evs = h.events();
        let ids: Vec<u64> = evs.iter().map(|e| e.id).collect();
        assert_eq!(ids, vec![first + 1, first + 2, first]);
        let moved = evs.last().unwrap();
        assert_eq!(moved.midi, 65);
        assert_eq!(moved.start_sec, 3.0);
        assert_eq!(moved.end_sec, 3.4);
    }

    #[test]
    fn update_note_rejects_active_and_non_finite() {
        let mut h = NoteHistory::new_permanent();
        h.begin_event(mk_event(7, 1.0, 1.5));
        assert!(!h.update_note(7, 60, 2.0, 2.5));
        assert_eq!(h.events()[0].start_sec, 1.0);

        h.begin_event(mk_event(8, 5.0, 5.5));
        h.close_active(5.5);
        assert!(!h.update_note(8, 60, f64::NAN, 6.0));
        assert!(!h.update_note(8, 60, 5.0, f64::INFINITY));
        assert!(!h.update_note(99, 60, 5.0, 6.0));
        assert_eq!(h.events()[1].start_sec, 5.0);
        assert_eq!(h.events()[1].end_sec, 5.5);
    }

    #[test]
    fn next_free_id_never_collides() {
        let mut h = NoteHistory::new_permanent();
        assert_eq!(h.next_free_id(), 1);
        assert_eq!(h.insert_manual_note(manual(0, 60, 0.0, 0.5)), Some(1));
        assert_eq!(h.insert_manual_note(manual(10, 62, 1.0, 1.5)), Some(10));
        assert_eq!(h.insert_manual_note(manual(0, 64, 2.0, 2.5)), Some(11));
        assert_eq!(h.next_free_id(), 12);

        // Explicit id 12 now collides with the next free id and gets reassigned.
        assert_eq!(h.insert_manual_note(manual(12, 65, 3.0, 3.5)), Some(12));
        assert_eq!(h.insert_manual_note(manual(12, 67, 4.0, 4.5)), Some(13));

        let mut ids: Vec<u64> = h.events().iter().map(|e| e.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), h.len());
        assert_eq!(h.next_free_id(), 14);
    }

    #[test]
    fn prune_preserves_mid_queue_active_event() {
        let mut h = NoteHistory::new(2, 1.0);
        h.begin_event(mk_event(1, 0.0, 0.0)); // stays active, mid-queue
        for i in 2..=4u64 {
            let t = i as f64;
            h.begin_event(mk_event(i, t, t + 0.5));
            h.close_event(i, t + 0.5);
        }

        h.prune(5.0);

        let evs = h.events();
        assert_eq!(evs.len(), 2, "cap still applies to completed events");
        assert!(evs[0].is_active);
        assert_eq!(evs[0].id, 1);
        assert_eq!(evs[1].id, 4);
    }
}
