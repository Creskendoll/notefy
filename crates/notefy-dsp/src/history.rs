//! OWNER: p1b — replace the body, do not change the signature.
//!
//! Simple `VecDeque` wrapper; see `openspec/CONTRACTS.md` §5.4.

use std::collections::VecDeque;

use crate::types::NoteEvent;

pub struct NoteHistory {
    events: VecDeque<NoteEvent>,
    max_events: usize,
    max_age_sec: f64,
}

impl NoteHistory {
    pub fn new(max_events: usize, max_age_sec: f64) -> Self {
        Self {
            events: VecDeque::with_capacity(max_events),
            max_events,
            max_age_sec,
        }
    }

    /// `ev.is_active` must be true; at most one active event exists.
    pub fn begin_event(&mut self, ev: NoteEvent) {
        self.events.push_back(ev);
    }

    /// Returns `false` if there is no active event.
    pub fn update_active(&mut self, end_sec: f64, avg_cents: f32, confidence: f32) -> bool {
        match self.events.back_mut() {
            Some(ev) if ev.is_active => {
                ev.end_sec = end_sec;
                ev.avg_cents = avg_cents;
                ev.confidence = confidence;
                true
            }
            _ => false,
        }
    }

    /// Sets `is_active = false` and `end_sec`.
    pub fn close_active(&mut self, end_sec: f64) {
        if let Some(ev) = self.events.back_mut() {
            if ev.is_active {
                ev.end_sec = end_sec;
                ev.is_active = false;
            }
        }
    }

    /// Drops completed events older than `max_age_sec`, then applies the FIFO cap.
    /// The active event is never evicted.
    pub fn prune(&mut self, now_sec: f64) {
        while let Some(front) = self.events.front() {
            let expired = !front.is_active && front.end_sec < now_sec - self.max_age_sec;
            let over_cap = self.events.len() > self.max_events;
            if expired || (over_cap && !front.is_active) {
                self.events.pop_front();
            } else {
                break;
            }
        }
    }

    /// Drops completed events only; keeps the active one.
    pub fn clear(&mut self) {
        self.events.retain(|ev| ev.is_active);
    }

    /// Drops everything, including the active event.
    pub fn reset(&mut self) {
        self.events.clear();
    }

    /// Chronological, contiguous; the active event (if any) is last.
    pub fn events(&mut self) -> &[NoteEvent] {
        self.events.make_contiguous()
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    pub fn active(&self) -> Option<&NoteEvent> {
        self.events.back().filter(|ev| ev.is_active)
    }
}
