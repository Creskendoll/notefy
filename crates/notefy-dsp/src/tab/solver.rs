//! Deterministic multi-variant guitar tab solver.
//!
//! Three fretboard zones (head, mid, body) each run a Viterbi pass over
//! chronological chord groups; the resulting paths are deduplicated, sorted
//! headstock-to-body, and filtered for distinctness.

use std::cmp::Ordering;

use super::{
    InstrumentProfile, TabArrangement, TabNote, TabVariant, CHORD_WINDOW_SEC, MAX_CLUSTER_FRETS,
    MAX_ENUMERATED_VOICINGS, MAX_TAB_VARIANTS, MAX_ZONE_CANDIDATES, MIN_VARIANT_MEAN_GAP,
    OVERLAP_TOLERANCE_SEC,
};

const W_ZONE: f32 = 4.0;
const W_SPAN: f32 = 1.5;
const W_STRETCH: f32 = 8.0;
const W_OPEN_HIGH: f32 = 2.0;
const W_JUMP: f32 = 1.0;
const W_CLUSTER_BREAK: f32 = 3.0;
const W_STRING_JUMP: f32 = 0.25;
const W_STRING_CLASH: f32 = 12.0;
const TIE_EPS: f32 = 1e-5;

type Voicing = Vec<(usize, u8)>;

struct Note {
    id: u64,
    midi: u8,
    start_sec: f64,
    end_sec: f64,
    confidence: f32,
    positions: Vec<(usize, u8)>,
}

struct Group {
    start_sec: f64,
    /// Priority order: confidence desc, midi asc, id asc.
    notes: Vec<Note>,
    voicings: Vec<Voicing>,
}

pub(super) fn solve(events: &[crate::NoteEvent], profile: &InstrumentProfile) -> TabArrangement {
    if events.is_empty() {
        return TabArrangement::default();
    }
    if profile.strings.is_empty() {
        let omitted_count = events.iter().filter(|ev| ev.start_sec.is_finite()).count();
        return TabArrangement {
            variants: Vec::new(),
            omitted_count,
        };
    }

    let string_count = profile.strings.len();
    let mut omitted_count = 0usize;
    let mut notes: Vec<Note> = Vec::with_capacity(events.len());

    for ev in events {
        if !ev.start_sec.is_finite() {
            continue;
        }
        let end_sec = if ev.is_active {
            f64::INFINITY
        } else if ev.end_sec.is_finite() && ev.end_sec >= ev.start_sec {
            ev.end_sec
        } else {
            ev.start_sec
        };
        let confidence = if ev.is_active {
            1.0
        } else if ev.confidence.is_nan() {
            0.0
        } else {
            ev.confidence.clamp(0.0, 1.0)
        };
        let positions = profile.positions_for_midi(ev.midi);
        if positions.is_empty() {
            omitted_count += 1;
            continue;
        }
        notes.push(Note {
            id: ev.id,
            midi: ev.midi,
            start_sec: ev.start_sec,
            end_sec,
            confidence,
            positions,
        });
    }

    if notes.is_empty() {
        return TabArrangement {
            variants: Vec::new(),
            omitted_count,
        };
    }

    notes.sort_by(|a, b| a.start_sec.total_cmp(&b.start_sec).then(a.id.cmp(&b.id)));

    let groups = build_groups(&notes, string_count, &mut omitted_count);
    if groups.is_empty() {
        return TabArrangement {
            variants: Vec::new(),
            omitted_count,
        };
    }

    let low_end = MAX_CLUSTER_FRETS.min(profile.max_fret);
    let mid_end = (profile.max_fret / 2).max(low_end);
    let zones = [
        (0u8, low_end),
        (low_end, mid_end),
        (mid_end, profile.max_fret),
    ];

    let mut variants: Vec<TabVariant> = Vec::new();
    for &(zone_lo, zone_hi) in &zones {
        if let Some(variant) = solve_zone(&groups, zone_lo, zone_hi) {
            variants.push(variant);
        }
    }

    let mut unique: Vec<TabVariant> = Vec::new();
    for variant in variants {
        if !unique.iter().any(|kept| same_sequence(kept, &variant)) {
            unique.push(variant);
        }
    }

    unique.sort_by(|a, b| {
        a.mean_fret
            .total_cmp(&b.mean_fret)
            .then(a.median_fret.total_cmp(&b.median_fret))
            .then(first_fret(a).cmp(&first_fret(b)))
    });

    let mut kept: Vec<TabVariant> = Vec::new();
    for variant in unique {
        let distinct = match kept.last() {
            None => true,
            Some(last) => variant.mean_fret - last.mean_fret >= MIN_VARIANT_MEAN_GAP,
        };
        if distinct {
            kept.push(variant);
            if kept.len() == MAX_TAB_VARIANTS {
                break;
            }
        }
    }

    TabArrangement {
        variants: kept,
        omitted_count,
    }
}

fn build_groups(notes: &[Note], string_count: usize, omitted: &mut usize) -> Vec<Group> {
    let mut groups = Vec::new();
    let mut idx = 0;
    while idx < notes.len() {
        let group_start = notes[idx].start_sec;
        let mut end = idx + 1;
        while end < notes.len() && notes[end].start_sec - group_start <= CHORD_WINDOW_SEC {
            end += 1;
        }

        let mut group_notes: Vec<Note> = notes[idx..end]
            .iter()
            .map(|n| Note {
                id: n.id,
                midi: n.midi,
                start_sec: n.start_sec,
                end_sec: n.end_sec,
                confidence: n.confidence,
                positions: n.positions.clone(),
            })
            .collect();
        idx = end;

        group_notes.sort_by(|a, b| {
            b.confidence
                .total_cmp(&a.confidence)
                .then(a.midi.cmp(&b.midi))
                .then(a.id.cmp(&b.id))
        });
        if group_notes.len() > string_count {
            *omitted += group_notes.len() - string_count;
            group_notes.truncate(string_count);
        }

        let mut voicings = enumerate_voicings(&group_notes);
        while voicings.is_empty() && group_notes.len() > 1 {
            group_notes.pop();
            *omitted += 1;
            voicings = enumerate_voicings(&group_notes);
        }
        if voicings.is_empty() {
            continue;
        }
        if voicings
            .iter()
            .any(|v| fretted_span(v) <= MAX_CLUSTER_FRETS)
        {
            voicings.retain(|v| fretted_span(v) <= MAX_CLUSTER_FRETS);
        }

        groups.push(Group {
            start_sec: group_start,
            notes: group_notes,
            voicings,
        });
    }
    groups
}

fn enumerate_voicings(notes: &[Note]) -> Vec<Voicing> {
    let string_count = notes
        .iter()
        .flat_map(|n| n.positions.iter().map(|&(s, _)| s + 1))
        .max()
        .unwrap_or(0);
    let mut used = vec![false; string_count];
    let mut current: Voicing = Vec::with_capacity(notes.len());
    let mut out = Vec::new();
    backtrack(notes, 0, &mut used, &mut current, &mut out);
    out
}

fn backtrack(
    notes: &[Note],
    idx: usize,
    used: &mut [bool],
    current: &mut Voicing,
    out: &mut Vec<Voicing>,
) {
    if out.len() >= MAX_ENUMERATED_VOICINGS {
        return;
    }
    if idx == notes.len() {
        out.push(current.clone());
        return;
    }
    for &(string_idx, fret) in &notes[idx].positions {
        if out.len() >= MAX_ENUMERATED_VOICINGS {
            break;
        }
        if used[string_idx] {
            continue;
        }
        used[string_idx] = true;
        current.push((string_idx, fret));
        backtrack(notes, idx + 1, used, current, out);
        current.pop();
        used[string_idx] = false;
    }
}

fn solve_zone(groups: &[Group], zone_lo: u8, zone_hi: u8) -> Option<TabVariant> {
    let candidates: Vec<Vec<&Voicing>> = groups
        .iter()
        .map(|group| {
            let mut scored: Vec<(f32, &Voicing)> = group
                .voicings
                .iter()
                .map(|v| (state_cost(v, zone_lo, zone_hi), v))
                .collect();
            scored.sort_by(|a, b| {
                a.0.total_cmp(&b.0)
                    .then_with(|| cmp_string_indices(a.1, b.1))
            });
            scored.truncate(MAX_ZONE_CANDIDATES);
            scored.into_iter().map(|(_, v)| v).collect()
        })
        .collect();

    let m = groups.len();
    let mut dp: Vec<Vec<f32>> = Vec::with_capacity(m);
    let mut back: Vec<Vec<usize>> = Vec::with_capacity(m);

    dp.push(
        candidates[0]
            .iter()
            .map(|v| state_cost(v, zone_lo, zone_hi))
            .collect(),
    );
    back.push(vec![0; candidates[0].len()]);

    for i in 1..m {
        let prev = &candidates[i - 1];
        let curr = &candidates[i];
        let mut row = vec![f32::INFINITY; curr.len()];
        let mut brow = vec![0usize; curr.len()];
        for (k, v) in curr.iter().enumerate() {
            let base = state_cost(v, zone_lo, zone_hi);
            let mut best: Option<(f32, usize)> = None;
            for (j, u) in prev.iter().enumerate() {
                let cost = dp[i - 1][j] + trans_cost(u, &groups[i - 1], v, groups[i].start_sec);
                let take = match best {
                    None => true,
                    Some((best_cost, best_j)) => better(cost, u, best_cost, prev[best_j]),
                };
                if take {
                    best = Some((cost, j));
                }
            }
            let (cost, j) = best.expect("non-empty candidate list");
            row[k] = base + cost;
            brow[k] = j;
        }
        dp.push(row);
        back.push(brow);
    }

    let last = &candidates[m - 1];
    let mut best: Option<(f32, usize)> = None;
    for (k, v) in last.iter().enumerate() {
        let cost = dp[m - 1][k];
        let take = match best {
            None => true,
            Some((best_cost, best_k)) => better(cost, v, best_cost, last[best_k]),
        };
        if take {
            best = Some((cost, k));
        }
    }
    let (_, mut k) = best?;

    let mut path = vec![0usize; m];
    for i in (0..m).rev() {
        path[i] = k;
        if i > 0 {
            k = back[i][k];
        }
    }

    let mut placed = Vec::new();
    for (i, &chosen) in path.iter().enumerate() {
        let group = &groups[i];
        let voicing = &candidates[i][chosen];
        for (note, &(string_idx, fret)) in group.notes.iter().zip(voicing.iter()) {
            placed.push(TabNote {
                event_id: note.id,
                midi: note.midi,
                string_idx,
                fret,
                start_sec: group.start_sec,
            });
        }
    }
    placed.sort_by(|a, b| {
        a.start_sec
            .total_cmp(&b.start_sec)
            .then(a.string_idx.cmp(&b.string_idx))
            .then(a.event_id.cmp(&b.event_id))
    });

    Some(build_variant(placed))
}

fn better(cost_a: f32, a: &Voicing, cost_b: f32, b: &Voicing) -> bool {
    if (cost_a - cost_b).abs() <= TIE_EPS {
        match anchor_fret(a).total_cmp(&anchor_fret(b)) {
            Ordering::Less => true,
            Ordering::Greater => false,
            Ordering::Equal => cmp_string_indices(a, b) == Ordering::Less,
        }
    } else {
        cost_a < cost_b
    }
}

fn state_cost(v: &Voicing, zone_lo: u8, zone_hi: u8) -> f32 {
    let mut distance = 0.0f32;
    for &(_, fret) in v {
        let d = if fret == 0 && zone_lo == 0 {
            0.0
        } else if fret < zone_lo {
            (zone_lo - fret) as f32
        } else if fret > zone_hi {
            (fret - zone_hi) as f32
        } else {
            0.0
        };
        distance += d;
    }
    let zone_cost = if v.is_empty() {
        0.0
    } else {
        distance / v.len() as f32 * W_ZONE
    };

    let span = fretted_span(v);
    let span_cost = span as f32 * W_SPAN
        + if span > MAX_CLUSTER_FRETS {
            (span - MAX_CLUSTER_FRETS) as f32 * W_STRETCH
        } else {
            0.0
        };
    let open_high = if has_open(v) && max_fret_of(v) > MAX_CLUSTER_FRETS {
        W_OPEN_HIGH
    } else {
        0.0
    };

    zone_cost + span_cost + open_high
}

fn trans_cost(u: &Voicing, prev: &Group, v: &Voicing, curr_start: f64) -> f32 {
    let delta_t = (curr_start - prev.start_sec).max(0.0) as f32;
    let speed_factor = if delta_t < 0.25 {
        2.0
    } else if delta_t < 0.50 {
        1.5
    } else {
        1.0
    };

    let df = (anchor_fret(v) - anchor_fret(u)).abs();
    let jump_cost = df * W_JUMP * speed_factor
        + if df > 5.0 {
            (df - 5.0) * W_CLUSTER_BREAK * speed_factor
        } else {
            0.0
        };
    let string_cost = (mean_string(v) - mean_string(u)).abs() * W_STRING_JUMP;

    // shortcut: clash checks only the previous group, upgrade by carrying sounding notes in the DP state
    let mut clashes = 0u32;
    for &(string_v, fret_v) in v {
        for (idx, &(string_u, fret_u)) in u.iter().enumerate() {
            if string_u == string_v
                && fret_u != fret_v
                && prev.notes[idx].end_sec > curr_start + OVERLAP_TOLERANCE_SEC
            {
                clashes += 1;
            }
        }
    }

    jump_cost + string_cost + clashes as f32 * W_STRING_CLASH
}

fn build_variant(notes: Vec<TabNote>) -> TabVariant {
    let frets: Vec<f32> = notes.iter().map(|n| n.fret as f32).collect();
    let mean_fret = if frets.is_empty() {
        0.0
    } else {
        frets.iter().sum::<f32>() / frets.len() as f32
    };

    let mut sorted = frets;
    sorted.sort_by(f32::total_cmp);
    let median_fret = match sorted.len() {
        0 => 0.0,
        len if len % 2 == 1 => sorted[len / 2],
        len => (sorted[len / 2 - 1] + sorted[len / 2]) * 0.5,
    };

    TabVariant {
        notes,
        mean_fret,
        median_fret,
    }
}

fn same_sequence(a: &TabVariant, b: &TabVariant) -> bool {
    a.notes.len() == b.notes.len()
        && a.notes.iter().zip(b.notes.iter()).all(|(x, y)| {
            x.event_id == y.event_id && x.string_idx == y.string_idx && x.fret == y.fret
        })
}

fn first_fret(v: &TabVariant) -> u8 {
    v.notes.first().map_or(0, |n| n.fret)
}

fn cmp_string_indices(a: &Voicing, b: &Voicing) -> Ordering {
    a.iter().map(|&(s, _)| s).cmp(b.iter().map(|&(s, _)| s))
}

fn fretted_span(v: &Voicing) -> u8 {
    let mut min = u8::MAX;
    let mut max = 0u8;
    let mut count = 0u8;
    for &(_, fret) in v {
        if fret > 0 {
            count += 1;
            min = min.min(fret);
            max = max.max(fret);
        }
    }
    if count >= 2 {
        max - min
    } else {
        0
    }
}

fn mean_string(v: &Voicing) -> f32 {
    if v.is_empty() {
        0.0
    } else {
        v.iter()
            .map(|&(string_idx, _)| string_idx as f32)
            .sum::<f32>()
            / v.len() as f32
    }
}

fn anchor_fret(v: &Voicing) -> f32 {
    let mut sum = 0.0f32;
    let mut count = 0usize;
    for &(_, fret) in v {
        if fret > 0 {
            sum += fret as f32;
            count += 1;
        }
    }
    if count == 0 {
        0.0
    } else {
        sum / count as f32
    }
}

fn has_open(v: &Voicing) -> bool {
    v.iter().any(|&(_, fret)| fret == 0)
}

fn max_fret_of(v: &Voicing) -> u8 {
    v.iter().map(|&(_, fret)| fret).max().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voicing_enumeration_is_capped_and_deterministic() {
        let notes: Vec<Note> = (0..8)
            .map(|idx| Note {
                id: idx,
                midi: 60 + idx as u8,
                start_sec: 0.0,
                end_sec: 0.0,
                confidence: 1.0,
                positions: (0..12).map(|string_idx| (string_idx, 0)).collect(),
            })
            .collect();
        let first = enumerate_voicings(&notes);
        assert_eq!(first.len(), MAX_ENUMERATED_VOICINGS);
        assert_eq!(enumerate_voicings(&notes), first);
    }
}
