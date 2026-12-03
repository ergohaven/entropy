//! Conservative physical-position proposals for cross-keyboard imports.
//!
//! Coordinates are already-rotated key CENTERS. A board's median short key
//! dimension supplies one isotropic pitch unit; bounding-box stretching,
//! reflection, firmware matrix indices and keycode semantics are never used.
//! Labels are intentionally ignored, including static labels: the caller cannot
//! accidentally turn a user-assigned legend or `row,col` into an anchor.
//!
//! An obvious empty gap permits independent translation of the two halves.
//! Otherwise registration searches pair-displacement translation hypotheses,
//! retaining assignments shared by all near-optimal hypotheses. Assignment is
//! globally optimal for each hypothesis; continuous/nonrigid registration is
//! not attempted. Periodic grids with added rows/columns
//! are inherently ambiguous without trusted logical-position metadata. They are
//! left for manual correction, not aligned by an arbitrary edge or array index.
//! A shared finger skeleton can additionally identify a compact detached bottom
//! thumb row on each detected hand. Its positions are paired from the inner edge,
//! independently of finger translation; surplus outer positions stay unmatched.
//! Other cluster shapes and changed scale conventions may need metadata or manual
//! mapping. A geometric proposal is not semantic certainty.

/// Physical key geometry in one consistent unit system per keyboard.
#[derive(Clone, Debug)]
pub(super) struct KeyGeometry {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Reserved for display; never used as matching evidence.
    pub label: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Hand {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum KeyCluster {
    Fingers,
    Thumb,
    Other,
}

/// Optional, explicitly authored physical-position metadata, NOT firmware matrix
/// coordinates or user keycodes. IDs must have the same physical meaning across
/// keyboards, e.g. `left.fingers.home.index`, not an ordinal in a file.
/// Empty IDs allow hand/cluster constraints without declaring an exact anchor.
/// Nonempty IDs must be unique within each keyboard. Cluster annotations must
/// be supplied on both sides to permit a match involving an annotated cluster.
#[derive(Clone, Debug, Default)]
pub(super) struct LogicalPosition {
    pub id: String,
    pub hand: Option<Hand>,
    pub cluster: Option<KeyCluster>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum MatchReason {
    /// Geometry only: a proposal requiring import preview, not semantic proof.
    Geometry,
    /// A shared ordered row/column skeleton, still a preview proposal.
    Topology,
    LogicalPosition,
    InvalidGeometry,
    ConflictingMetadata,
    IncompatiblePartition,
    InsufficientEvidence,
    NoNearbyTarget,
    Ambiguous,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct KeyMatch {
    /// Index in the ORIGINAL target slice. Every Some is unique in the result.
    pub target: Option<usize>,
    /// Only Geometry, Topology and LogicalPosition accompany Some(target).
    pub reason: MatchReason,
}

impl KeyMatch {
    fn unmatched(reason: MatchReason) -> Self {
        Self {
            target: None,
            reason,
        }
    }
}

/// One result per source key. Empty/invalid geometry has no index fallback.
/// Target keys not mentioned by this result must be preserved by the caller.
/// Use match_keys_with_positions for diagnostics or trusted physical anchors.
pub(super) fn match_keys(source: &[KeyGeometry], target: &[KeyGeometry]) -> Vec<Option<usize>> {
    match_keys_with_positions(source, target, &[], &[])
        .into_iter()
        .map(|result| result.target)
        .collect()
}

/// Metadata slices must be empty (no metadata), or have exactly the associated
/// geometry slice's length. None entries are permitted. Invalid lengths,
/// duplicate IDs or a hand annotation contradicting an obvious geometric split
/// fail closed with ConflictingMetadata, rather than silently ignoring metadata.
/// Valid unique shared IDs are authoritative, even if the corresponding keys
/// have moved; geometry proposals for other keys require a coherent translation.
pub(super) fn match_keys_with_positions(
    source: &[KeyGeometry],
    target: &[KeyGeometry],
    source_positions: &[Option<LogicalPosition>],
    target_positions: &[Option<LogicalPosition>],
) -> Vec<KeyMatch> {
    if !valid_metadata(source_positions, source.len())
        || !valid_metadata(target_positions, target.len())
    {
        return vec![KeyMatch::unmatched(MatchReason::ConflictingMetadata); source.len()];
    }
    let Some(source_points) = points(source, source_positions) else {
        return vec![KeyMatch::unmatched(MatchReason::ConflictingMetadata); source.len()];
    };
    let Some(target_points) = points(target, target_positions) else {
        return vec![KeyMatch::unmatched(MatchReason::ConflictingMetadata); source.len()];
    };
    let mut result = vec![KeyMatch::unmatched(MatchReason::InvalidGeometry); source.len()];
    for key in &source_points {
        result[key.index] = KeyMatch::unmatched(MatchReason::NoNearbyTarget);
    }
    let mut reserved = vec![false; target.len()];
    let mut claimed = vec![false; source.len()];
    // Shared authoritative IDs reserve their target even when source geometry
    // is invalid. No other key may steal that position via geometric matching.
    for (index, hint) in target_positions.iter().enumerate() {
        if let Some(hint) = hint {
            reserved[index] =
                !hint.id.is_empty() && source_positions.iter().flatten().any(|p| p.id == hint.id);
        }
    }
    let mut anchors = Vec::new();
    for s in &source_points {
        let Some(id) = position(source_positions, s.index).map(|p| p.id.as_str()) else {
            continue;
        };
        if id.is_empty() {
            continue;
        }
        if let Some(index) = target_positions
            .iter()
            .position(|p| p.as_ref().is_some_and(|p| p.id == id))
        {
            claimed[s.index] = true;
            let Some(t) = target_points.iter().find(|t| t.index == index) else {
                result[s.index] = KeyMatch::unmatched(MatchReason::InvalidGeometry);
                continue;
            };
            if compatible(s, t, source_positions, target_positions) {
                result[s.index] = KeyMatch {
                    target: Some(t.index),
                    reason: MatchReason::LogicalPosition,
                };
                anchors.push((*s, *t));
            } else {
                // A shared ID with conflicting physical annotations is not a
                // license to try another target by geometry.
                result[s.index] = KeyMatch::unmatched(MatchReason::ConflictingMetadata);
            }
        }
    }
    let regions = [Group::Whole, Group::Left, Group::Right]
        .into_iter()
        .flat_map(|group| {
            [
                None,
                Some(KeyCluster::Fingers),
                Some(KeyCluster::Thumb),
                Some(KeyCluster::Other),
            ]
            .into_iter()
            .map(move |cluster| (group, cluster))
        });
    for (group, cluster) in regions {
        // A known thumb anchor must not shift the registration of the fingers.
        // Unannotated keys form their own region, rather than borrowing a
        // transform from an explicitly different physical cluster.
        let source_member = |s: &Point| {
            s.group == group
                && position(source_positions, s.index).and_then(|p| p.cluster) == cluster
        };
        let target_member = |t: &Point| {
            t.group == group
                && position(target_positions, t.index).and_then(|p| p.cluster) == cluster
        };
        let ss: Vec<_> = source_points
            .iter()
            .copied()
            .filter(|s| {
                source_member(s)
                    && !claimed[s.index]
                    && result[s.index].target.is_none()
                    && result[s.index].reason != MatchReason::ConflictingMetadata
            })
            .collect();
        let tt: Vec<_> = target_points
            .iter()
            .copied()
            .filter(|t| target_member(t) && !reserved[t.index])
            .collect();
        let fixed: Vec<_> = anchors
            .iter()
            .copied()
            .filter(|(s, t)| source_member(s) && target_member(t))
            .collect();
        if ss.is_empty() {
            continue;
        }
        if tt.is_empty() && !target_points.iter().any(target_member) {
            for s in &ss {
                result[s.index] = KeyMatch::unmatched(MatchReason::IncompatiblePartition);
            }
            continue;
        }
        let matches = match_region(&ss, &tt, &fixed, source_positions, target_positions);
        for (s, proposal) in ss.iter().zip(matches) {
            result[s.index] = proposal;
        }
    }
    match_thumb_rows(
        &source_points,
        &target_points,
        source_positions,
        target_positions,
        &claimed,
        &reserved,
        &mut result,
    );
    for s in source_points.iter().filter(|s| s.group == Group::Unknown) {
        if !claimed[s.index] && result[s.index].target.is_none() {
            result[s.index] = KeyMatch::unmatched(MatchReason::IncompatiblePartition);
        }
    }
    result
}

// Costs are dimensionless: leaving a source unmatched costs one. Edges farther
// than 0.35 key pitches are forbidden; no number of unmatched keys can make a
// distant edge attractive. A 0.10 total-cost margin is required to accept a
// geometric proposal as unambiguous within the searched hypotheses.
const RADIUS: f64 = 0.35;
const UNMATCHED: f64 = 1.0;
const FORBIDDEN: f64 = 1.0e9;
const MARGIN: f64 = 0.10;
const EPS: f64 = 1.0e-8;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Group {
    Whole,
    Left,
    Right,
    Unknown,
}

#[derive(Clone, Copy, Debug)]
struct Point {
    index: usize,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    group: Group,
}

fn position(positions: &[Option<LogicalPosition>], index: usize) -> Option<&LogicalPosition> {
    positions.get(index).and_then(Option::as_ref)
}

fn valid_metadata(positions: &[Option<LogicalPosition>], len: usize) -> bool {
    if !positions.is_empty() && positions.len() != len {
        return false;
    }
    let mut ids = std::collections::BTreeSet::new();
    positions
        .iter()
        .flatten()
        .all(|p| p.id.is_empty() || ids.insert(p.id.as_str()))
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    let mid = values.len() / 2;
    if values.len() % 2 == 0 {
        (values[mid - 1] + values[mid]) * 0.5
    } else {
        values[mid]
    }
}

fn points(keys: &[KeyGeometry], positions: &[Option<LogicalPosition>]) -> Option<Vec<Point>> {
    let valid = |k: &KeyGeometry| {
        k.x.is_finite()
            && k.y.is_finite()
            && k.w.is_finite()
            && k.h.is_finite()
            && k.w > 0.0
            && k.h > 0.0
    };
    let sizes: Vec<_> = keys
        .iter()
        .filter(|k| valid(k))
        .map(|k| f64::from(k.w.min(k.h)))
        .collect();
    if sizes.is_empty() {
        return Some(Vec::new());
    }
    let pitch = median(sizes);
    let mut points: Vec<_> = keys
        .iter()
        .enumerate()
        .filter(|(_, k)| valid(k))
        .map(|(index, k)| Point {
            index,
            x: f64::from(k.x) / pitch,
            y: f64::from(k.y) / pitch,
            w: f64::from(k.w) / pitch,
            h: f64::from(k.h) / pitch,
            group: Group::Whole,
        })
        .collect();
    // Canonical physical ordering makes all registration/assignment ties
    // independent of source/target serialization order. Coincident duplicates
    // are subsequently rejected by assignment-ambiguity checks.
    points.sort_by(|a, b| {
        a.x.total_cmp(&b.x)
            .then(a.y.total_cmp(&b.y))
            .then(a.w.total_cmp(&b.w))
            .then(a.h.total_cmp(&b.h))
            .then(a.index.cmp(&b.index))
    });
    classify_gap(&mut points);
    for p in &mut points {
        if let Some(hand) = position(positions, p.index).and_then(|p| p.hand) {
            let group = match hand {
                Hand::Left => Group::Left,
                Hand::Right => Group::Right,
            };
            if matches!(p.group, Group::Left | Group::Right) && p.group != group {
                return None;
            }
            p.group = group;
        }
    }
    Some(points)
}

/// Only an unusually wide, dominant, balanced gap with overlapping vertical
/// spans is called a split. A plausible but inconclusive gap fails closed.
/// This deliberately does not infer hand or thumbs from firmware row numbers.
fn classify_gap(points: &mut [Point]) {
    let mut gaps: Vec<_> = points
        .windows(2)
        .enumerate()
        .filter_map(|(i, pair)| {
            let left = i + 1;
            let right = points.len() - left;
            (left >= 4 && right >= 4 && left * 5 >= points.len() && right * 5 >= points.len())
                .then_some((pair[1].x - pair[0].x, left))
        })
        .collect();
    gaps.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let Some(&(gap, cut)) = gaps.first() else {
        return;
    };
    if gap < 1.6 {
        return;
    }
    let second_gap = points
        .windows(2)
        .enumerate()
        .filter(|(i, _)| i + 1 != cut)
        .map(|(_, pair)| pair[1].x - pair[0].x)
        .fold(0.0, f64::max);
    let bounds = |ps: &[Point]| {
        ps.iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p.y), hi.max(p.y))
            })
    };
    let (left_min, left_max) = bounds(&points[..cut]);
    let (right_min, right_max) = bounds(&points[cut..]);
    let confident = gap >= 2.5
        && gap >= second_gap * 2.0
        && left_max.min(right_max) - left_min.max(right_min) >= 1.0 - EPS;
    for (i, p) in points.iter_mut().enumerate() {
        p.group = if !confident {
            Group::Unknown
        } else if i < cut {
            Group::Left
        } else {
            Group::Right
        };
    }
}

fn compatible(
    s: &Point,
    t: &Point,
    source_positions: &[Option<LogicalPosition>],
    target_positions: &[Option<LogicalPosition>],
) -> bool {
    if matches!(
        (s.group, t.group),
        (Group::Left, Group::Right) | (Group::Right, Group::Left)
    ) {
        return false;
    }
    let sp = position(source_positions, s.index);
    let tp = position(target_positions, t.index);
    let sc = sp.and_then(|p| p.cluster);
    let tc = tp.and_then(|p| p.cluster);
    if sc != tc {
        return false;
    }
    match (sp, tp) {
        (Some(sp), Some(tp)) if !sp.id.is_empty() && !tp.id.is_empty() => sp.id == tp.id,
        _ => true,
    }
}

fn edge_cost(s: &Point, t: &Point, offset: (f64, f64), permitted: bool) -> f64 {
    if !permitted {
        return FORBIDDEN;
    }
    let dx = t.x - s.x - offset.0;
    let dy = t.y - s.y - offset.1;
    let distance = dx * dx + dy * dy;
    let size = (s.w - t.w).abs() + (s.h - t.h).abs();
    if distance > RADIUS * RADIUS || size > 0.5 {
        FORBIDDEN
    } else {
        0.8 * distance / (RADIUS * RADIUS) + 0.25 * size
    }
}

fn cost_matrix(
    source: &[Point],
    target: &[Point],
    offset: (f64, f64),
    permitted: &[Vec<bool>],
) -> Vec<Vec<f64>> {
    source
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let mut row: Vec<_> = target
                .iter()
                .enumerate()
                .map(|(j, t)| edge_cost(s, t, offset, permitted[i][j]))
                .collect();
            // One dummy column per source makes unmatched choices independent.
            row.resize(target.len() + source.len(), UNMATCHED);
            row
        })
        .collect()
}

struct Solution {
    cost: f64,
    offset: (f64, f64),
    assignment: Vec<usize>,
}

fn match_region(
    source: &[Point],
    target: &[Point],
    anchors: &[(Point, Point)],
    source_positions: &[Option<LogicalPosition>],
    target_positions: &[Option<LogicalPosition>],
) -> Vec<KeyMatch> {
    let mut result =
        match_region_by_translation(source, target, anchors, source_positions, target_positions);
    // Whole-half rigid translation is not a model of differing column stagger
    // or a curved keyboard. A shared, coherent row/column skeleton supplies an
    // independent physical-position proposal. No keycodes or matrix IDs enter it.
    if anchors.is_empty()
        && source
            .first()
            .is_some_and(|p| matches!(p.group, Group::Left | Group::Right))
    {
        if let (Some(a), Some(b)) = (finger_grid(source), finger_grid(target)) {
            if a.len() == b.len() && a[0].len() == b[0].len() {
                let pairs: Vec<_> = a
                    .iter()
                    .zip(&b)
                    .flat_map(|(a, b)| a.iter().zip(b).map(|(s, t)| (*s, *t)))
                    .collect();
                if pairs
                    .iter()
                    .all(|(s, t)| compatible(s, t, source_positions, target_positions))
                {
                    let claimed: std::collections::BTreeSet<_> =
                        pairs.iter().map(|(_, t)| t.index).collect();
                    for (s, proposal) in source.iter().zip(&mut result) {
                        if let Some((_, t)) = pairs.iter().find(|(p, _)| p.index == s.index) {
                            *proposal = KeyMatch {
                                target: Some(t.index),
                                reason: MatchReason::Topology,
                            };
                        } else if proposal.target.is_some_and(|t| claimed.contains(&t)) {
                            *proposal = KeyMatch::unmatched(MatchReason::Ambiguous);
                        }
                    }
                }
            }
        }
    }
    result
}

/// Recover only the common, ordered finger grid at the top of a detected half.
/// The first row establishes physical columns. Later rows may have one extra
/// side key, but every seed column must have one unique, nearby continuation.
/// Short bottom/isolated clusters are NOT forced into the finger grid. Unequal
/// row or column counts across boards remain the translation/manual path.
fn finger_grid(points: &[Point]) -> Option<Vec<Vec<Point>>> {
    let mut ordered = points.to_vec();
    ordered.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    let mut bands: Vec<Vec<Point>> = Vec::new();
    for point in ordered {
        if let Some(band) = bands.last_mut() {
            if point.y - band[0].y <= 0.78 {
                band.push(point);
                continue;
            }
        }
        bands.push(vec![point]);
    }
    let mut seed = bands.first()?.clone();
    seed.sort_by(|a, b| a.x.total_cmp(&b.x));
    if seed.len() < 4
        || seed
            .windows(2)
            .any(|p| !(0.65..=1.65).contains(&(p[1].x - p[0].x)))
    {
        return None;
    }
    let columns = seed.len();
    let mut grid = vec![seed.clone()];
    for mut band in bands.into_iter().skip(1) {
        if band.len() < columns {
            break;
        }
        if band.len() > columns + 1 {
            return None;
        }
        band.sort_by(|a, b| a.x.total_cmp(&b.x));
        let mut candidates: Vec<(f64, Vec<Point>)> = Vec::new();
        // At most one extra key: enumerate an omitted position, never grow a
        // combinatorial search or silently slide every remaining column.
        for omitted in 0..=band.len() {
            if band.len() == columns && omitted != band.len() {
                continue;
            }
            if band.len() > columns && omitted == band.len() {
                continue;
            }
            let row: Vec<_> = band
                .iter()
                .enumerate()
                .filter(|(index, _)| *index != omitted)
                .map(|(_, p)| *p)
                .collect();
            if row.len() != columns {
                continue;
            }
            let row_number = grid.len() as f64;
            if row.iter().zip(&seed).any(|(p, s)| {
                (p.x - s.x).abs() > 0.70 || !(0.75..=1.35).contains(&((p.y - s.y) / row_number))
            }) {
                continue;
            }
            let cost = row
                .iter()
                .zip(&seed)
                .map(|(p, s)| (p.x - s.x).powi(2) + 0.2 * ((p.y - s.y) - row_number).powi(2))
                .sum();
            candidates.push((cost, row));
        }
        candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (cost, row) = candidates.first()?;
        if candidates
            .get(1)
            .is_some_and(|(next, _)| *next <= *cost + MARGIN)
        {
            return None;
        }
        grid.push(row.clone());
    }
    (grid.len() >= 3).then_some(grid)
}

/// Reuse the per-half finger skeleton on COMPLETE geometry: removing metadata
/// anchors/annotated keys before ordering would silently compress thumb ordinals.
/// Only bottom candidates are changed; authoritative matches remain untouched.
fn match_thumb_rows(
    source: &[Point],
    target: &[Point],
    source_positions: &[Option<LogicalPosition>],
    target_positions: &[Option<LogicalPosition>],
    claimed: &[bool],
    reserved: &[bool],
    result: &mut [KeyMatch],
) {
    for hand in [Group::Left, Group::Right] {
        let ss: Vec<_> = source.iter().copied().filter(|p| p.group == hand).collect();
        let tt: Vec<_> = target.iter().copied().filter(|p| p.group == hand).collect();
        let (Some(a), Some(b)) = (finger_grid(&ss), finger_grid(&tt)) else {
            continue;
        };
        if a.len() != b.len() || a[0].len() != b[0].len() {
            continue;
        }
        let sc = thumb_candidates(&ss, &a);
        let tc = thumb_candidates(&tt, &b);
        // Never salvage part of an invalid row by translation, reuse a thumb
        // target for a side key, or relocate a surplus outer thumb elsewhere.
        for (index, proposal) in result.iter_mut().enumerate() {
            if !claimed[index]
                && (sc.iter().any(|p| p.index == index)
                    || proposal
                        .target
                        .is_some_and(|t| tc.iter().any(|p| p.index == t)))
            {
                *proposal = KeyMatch::unmatched(MatchReason::Ambiguous);
            }
        }
        let (Some(s), Some(t)) = (thumb_row(&sc, &a), thumb_row(&tc, &b)) else {
            continue;
        };
        let pairs: Vec<_> = s.iter().zip(&t).collect();
        let thumb_annotation = |positions: &[Option<LogicalPosition>], p: &Point| {
            matches!(
                position(positions, p.index).and_then(|p| p.cluster),
                None | Some(KeyCluster::Thumb)
            )
        };
        if !s.iter().all(|p| thumb_annotation(source_positions, p))
            || !t.iter().all(|p| thumb_annotation(target_positions, p))
            || pairs.iter().any(|(s, t)| {
                !compatible(s, t, source_positions, target_positions)
                    || (s.w - t.w).abs() + (s.h - t.h).abs() > 0.5
                    || (claimed[s.index] && result[s.index].target != Some(t.index))
                    || (reserved[t.index] && result[s.index].target != Some(t.index))
            })
            // An anchor on an outer surplus position also contradicts the
            // inferred truncation, even though it is absent from the zip.
            || s.iter().skip(t.len()).any(|p| claimed[p.index])
            || t.iter().skip(s.len()).any(|p| reserved[p.index])
        {
            continue;
        }
        for (s, t) in pairs {
            if !claimed[s.index] {
                result[s.index] = KeyMatch {
                    target: Some(t.index),
                    reason: MatchReason::Topology,
                };
            }
        }
    }
}

/// Infer one entire detached row, never a convenient subset of bottom keys.
/// The finger grid establishes bottom and inner-half bounds in pitch units.
/// A little column stagger is allowed, but outer side keys cannot seed thumbs.
fn thumb_candidates(points: &[Point], grid: &[Vec<Point>]) -> Vec<Point> {
    let hand = points[0].group;
    if !matches!(hand, Group::Left | Group::Right) {
        return Vec::new();
    }
    let fingers: Vec<_> = grid.iter().flatten().collect();
    let bottom = fingers
        .iter()
        .map(|p| p.y)
        .fold(f64::NEG_INFINITY, f64::max);
    let outer = fingers.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let inner = fingers
        .iter()
        .map(|p| p.x)
        .fold(f64::NEG_INFINITY, f64::max);
    let middle = (outer + inner) * 0.5;
    let mut row: Vec<_> = points
        .iter()
        .copied()
        .filter(|p| {
            !fingers.iter().any(|f| f.index == p.index)
                && p.y >= bottom + 0.35
                && match hand {
                    Group::Left => p.x >= middle - 0.75,
                    Group::Right => p.x <= middle + 0.75,
                    _ => false,
                }
        })
        .collect();
    row.sort_by(|a, b| a.x.total_cmp(&b.x));
    row
}

fn thumb_row(candidates: &[Point], grid: &[Vec<Point>]) -> Option<Vec<Point>> {
    let mut row = candidates.to_vec();
    let hand = row.first()?.group;
    let bottom = grid
        .iter()
        .flatten()
        .map(|p| p.y)
        .fold(f64::NEG_INFINITY, f64::max);
    let min_x = grid
        .iter()
        .flatten()
        .map(|p| p.x)
        .fold(f64::INFINITY, f64::min);
    let max_x = grid
        .iter()
        .flatten()
        .map(|p| p.x)
        .fold(f64::NEG_INFINITY, f64::max);
    if !(2..=6).contains(&row.len())
        || row.iter().any(|p| {
            p.y > bottom + 2.5
                || (hand == Group::Left && p.x > max_x + 1.75)
                || (hand == Group::Right && p.x < min_x - 1.75)
        })
        || row.last()?.x - row.first()?.x > 5.5
        || row.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max)
            - row.iter().map(|p| p.y).fold(f64::INFINITY, f64::min)
            > 1.5
        || row
            .windows(2)
            .any(|p| !(0.65..=1.65).contains(&(p[1].x - p[0].x)) || (p[1].y - p[0].y).abs() > 0.75)
    {
        return None;
    }
    if hand == Group::Left {
        row.reverse();
    }
    Some(row)
}

fn match_region_by_translation(
    source: &[Point],
    target: &[Point],
    anchors: &[(Point, Point)],
    source_positions: &[Option<LogicalPosition>],
    target_positions: &[Option<LogicalPosition>],
) -> Vec<KeyMatch> {
    let no_match = |reason| vec![KeyMatch::unmatched(reason); source.len()];
    if target.is_empty() {
        return no_match(MatchReason::NoNearbyTarget);
    }
    if anchors.is_empty() && source.len().min(target.len()) < 3 {
        return no_match(MatchReason::InsufficientEvidence);
    }
    let permitted: Vec<Vec<_>> = source
        .iter()
        .map(|s| {
            target
                .iter()
                .map(|t| compatible(s, t, source_positions, target_positions))
                .collect()
        })
        .collect();
    let mut offsets = Vec::new();
    if anchors.is_empty() {
        for (i, s) in source.iter().enumerate() {
            for (j, t) in target.iter().enumerate() {
                if permitted[i][j] && (s.w - t.w).abs() + (s.h - t.h).abs() <= 0.5 {
                    offsets.push((t.x - s.x, t.y - s.y));
                }
            }
        }
    } else {
        let offset = (
            median(anchors.iter().map(|(s, t)| t.x - s.x).collect()),
            median(anchors.iter().map(|(s, t)| t.y - s.y).collect()),
        );
        if anchors.iter().any(|(s, t)| {
            let dx = t.x - s.x - offset.0;
            let dy = t.y - s.y - offset.1;
            dx * dx + dy * dy > RADIUS * RADIUS
        }) {
            // Exact IDs remain valid; inconsistent anchor displacement cannot
            // justify fabricating a transform for any unannotated key.
            return no_match(MatchReason::InsufficientEvidence);
        }
        offsets.push(offset);
    }
    offsets.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    // Repeated displacement votes are visited first, but no hypothesis is
    // discarded by a top-N heuristic. A cheap admissible lower bound safely
    // prunes expensive assignments once a good solution is available.
    let mut hypotheses: Vec<((f64, f64), usize)> = Vec::new();
    for offset in offsets {
        if let Some((last, count)) = hypotheses.last_mut() {
            if (last.0 - offset.0).abs() <= EPS && (last.1 - offset.1).abs() <= EPS {
                *count += 1;
                continue;
            }
        }
        hypotheses.push((offset, 1));
    }
    hypotheses.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then(a.0 .0.total_cmp(&b.0 .0))
            .then(a.0 .1.total_cmp(&b.0 .1))
    });
    let mut best = f64::INFINITY;
    let mut solutions: Vec<Solution> = Vec::new();
    for (offset, _) in hypotheses {
        let costs = cost_matrix(source, target, offset, &permitted);
        let lower_bound: f64 = costs
            .iter()
            .map(|row| row.iter().copied().fold(UNMATCHED, f64::min))
            .sum();
        if lower_bound > best + MARGIN + EPS {
            continue;
        }
        let (cost, assignment) = minimum_assignment(&costs);
        if cost > best + MARGIN + EPS {
            continue;
        }
        if cost < best {
            best = cost;
            solutions.retain(|solution| solution.cost <= best + MARGIN + EPS);
        }
        // Keep different offsets even when their chosen assignment is the
        // same: a runner-up assignment can become ambiguous at just one of
        // those offsets. Deduplicating only by mapping would lose that fact.
        solutions.push(Solution {
            cost,
            offset,
            assignment,
        });
    }
    // A tiny coincidental common patch does not establish registration. Check
    // EVERY plausible hypothesis: dropping a low-support competitor before
    // ambiguity analysis would manufacture confidence in a larger patch.
    if anchors.is_empty()
        && solutions.iter().any(|solution| {
            let count = solution
                .assignment
                .iter()
                .filter(|&&j| j < target.len())
                .count();
            count < 3 || count * 5 < source.len().min(target.len()) * 3
        })
    {
        return no_match(MatchReason::InsufficientEvidence);
    }
    let Some(first) = solutions.first() else {
        return no_match(MatchReason::InsufficientEvidence);
    };
    let mut output: Vec<_> = first
        .assignment
        .iter()
        .map(|&j| {
            if j < target.len() {
                KeyMatch {
                    target: Some(target[j].index),
                    reason: MatchReason::Geometry,
                }
            } else {
                KeyMatch::unmatched(MatchReason::NoNearbyTarget)
            }
        })
        .collect();
    for solution in &solutions {
        for (i, &j) in solution.assignment.iter().enumerate() {
            let candidate = (j < target.len()).then(|| target[j].index);
            if candidate != output[i].target {
                output[i] = KeyMatch::unmatched(MatchReason::Ambiguous);
            }
        }
        let mut costs = cost_matrix(source, target, solution.offset, &permitted);
        let row_minima: Vec<_> = costs
            .iter()
            .map(|row| row.iter().copied().fold(UNMATCHED, f64::min))
            .collect();
        let lower_bound: f64 = row_minima.iter().sum();
        // Check GLOBAL alternatives, not only a row's second-nearest target.
        // This catches coincident keys and equal-cost alternating cycles. No
        // reallocation is performed after removing an ambiguous proposal.
        for (i, &j) in solution.assignment.iter().enumerate() {
            if j >= target.len() || output[i].target.is_none() {
                continue;
            }
            let original = costs[i][j];
            costs[i][j] = FORBIDDEN;
            let alternate_row_min = costs[i].iter().copied().fold(UNMATCHED, f64::min);
            if lower_bound - row_minima[i] + alternate_row_min <= best + MARGIN + EPS {
                let (alternative, _) = minimum_assignment(&costs);
                if alternative <= best + MARGIN + EPS {
                    output[i] = KeyMatch::unmatched(MatchReason::Ambiguous);
                }
            }
            costs[i][j] = original;
        }
    }
    output
}

/// Rectangular Hungarian assignment, rows <= columns. Real targets and dummy
/// unmatched columns participate in the SAME global minimum-cost problem.
/// Iteration order is deterministic; forbidden costs remain finite for stable
/// potential arithmetic. All callers supply at least one dummy per row.
fn minimum_assignment(costs: &[Vec<f64>]) -> (f64, Vec<usize>) {
    let n = costs.len();
    if n == 0 {
        return (0.0, Vec::new());
    }
    let m = costs[0].len();
    let mut u = vec![0.0; n + 1];
    let mut v = vec![0.0; m + 1];
    let mut p = vec![0; m + 1];
    let mut way = vec![0; m + 1];
    for i in 1..=n {
        p[0] = i;
        let mut j0 = 0;
        let mut minv = vec![f64::INFINITY; m + 1];
        let mut used = vec![false; m + 1];
        loop {
            used[j0] = true;
            let i0 = p[j0];
            let mut delta = f64::INFINITY;
            let mut j1 = 0;
            for j in 1..=m {
                if !used[j] {
                    let reduced = costs[i0 - 1][j - 1] - u[i0] - v[j];
                    if reduced < minv[j] {
                        minv[j] = reduced;
                        way[j] = j0;
                    }
                    if minv[j] < delta {
                        delta = minv[j];
                        j1 = j;
                    }
                }
            }
            for j in 0..=m {
                if used[j] {
                    u[p[j]] += delta;
                    v[j] -= delta;
                } else {
                    minv[j] -= delta;
                }
            }
            j0 = j1;
            if p[j0] == 0 {
                break;
            }
        }
        loop {
            let j1 = way[j0];
            p[j0] = p[j1];
            j0 = j1;
            if j0 == 0 {
                break;
            }
        }
    }
    let mut assignment = vec![0; n];
    for j in 1..=m {
        if p[j] != 0 {
            assignment[p[j] - 1] = j - 1;
        }
    }
    let cost = assignment
        .iter()
        .enumerate()
        .map(|(i, &j)| costs[i][j])
        .sum();
    (cost, assignment)
}

#[cfg(test)]
#[path = "entlayout_mapping_cases.rs"]
mod reported_case;

#[cfg(test)]
#[test]
fn reported_k04_sm62_common_fingers_keep_rows_and_columns() {
    let (source, target, expected) = reported_case::case();
    let mapping = match_keys(&source, &target);
    for (from, to) in expected {
        assert_eq!(mapping[from], Some(to), "source finger key {from}");
    }
    let mapped: Vec<_> = mapping.iter().flatten().collect();
    let unique: std::collections::BTreeSet<_> = mapped.iter().copied().collect();
    assert_eq!(
        mapped.len(),
        unique.len(),
        "target keys must stay one-to-one"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(x: f32, y: f32) -> KeyGeometry {
        KeyGeometry {
            x,
            y,
            w: 1.0,
            h: 1.0,
            label: String::new(),
        }
    }

    fn irregular() -> Vec<KeyGeometry> {
        vec![
            key(0.0, 0.0),
            key(1.0, 0.2),
            key(2.0, 0.0),
            key(0.0, 1.0),
            key(1.0, 1.2),
            key(2.0, 1.0),
        ]
    }

    fn translated(keys: &[KeyGeometry], dx: f32, dy: f32) -> Vec<KeyGeometry> {
        keys.iter()
            .cloned()
            .map(|mut k| {
                k.x += dx;
                k.y += dy;
                k
            })
            .collect()
    }

    #[test]
    fn same_shape_translation_and_input_order_do_not_change_positions() {
        let source = irregular();
        let target = translated(&source, 14.0, -7.0);
        assert_eq!(
            match_keys(&source, &target),
            (0..source.len()).map(Some).collect::<Vec<_>>()
        );
        let order = [4, 0, 5, 2, 1, 3];
        let permuted: Vec<_> = order.iter().map(|&i| source[i].clone()).collect();
        assert_eq!(
            match_keys(&permuted, &target),
            order.iter().copied().map(Some).collect::<Vec<_>>()
        );
    }

    #[test]
    fn added_outer_column_does_not_stretch_the_existing_block() {
        let source = irregular();
        let mut target = translated(&source, 10.0, 3.0);
        target.extend([key(9.0, 3.0), key(9.0, 4.0)]);
        assert_eq!(
            match_keys(&source, &target),
            (0..source.len()).map(Some).collect::<Vec<_>>()
        );
    }

    #[test]
    fn periodic_added_rows_and_columns_require_manual_alignment() {
        let source: Vec<_> = (0..2)
            .flat_map(|y| (0..3).map(move |x| key(x as f32, y as f32)))
            .collect();
        let target: Vec<_> = (0..3)
            .flat_map(|y| (0..4).map(move |x| key(x as f32, y as f32)))
            .collect();
        assert_eq!(match_keys(&source, &target), vec![None; source.len()]);
    }

    #[test]
    fn independently_translated_split_halves_never_cross_hands() {
        let half = irregular();
        let mut source = half.clone();
        source.extend(translated(&half, 9.0, 0.0));
        // The left half has incompatible column pitch; the right half is an
        // exact match. A whole-board/greedy matcher could steal right targets.
        let mut target: Vec<_> = half
            .iter()
            .cloned()
            .map(|mut k| {
                k.x *= 1.6;
                k
            })
            .collect();
        target.extend(translated(&half, 15.0, 0.0));
        let mapping = match_keys(&source, &target);
        assert!(mapping[..half.len()]
            .iter()
            .all(|index| index.is_none_or(|i| i < half.len())));
        assert_eq!(
            &mapping[half.len()..],
            &(half.len()..source.len()).map(Some).collect::<Vec<_>>()
        );

        let mut target = translated(&half, -4.0, 7.0);
        target.extend(translated(&half, 20.0, 7.0));
        assert_eq!(
            match_keys(&source, &target),
            (0..source.len()).map(Some).collect::<Vec<_>>()
        );
        // Detecting a split on only one side does not authorize an arbitrary
        // decision about which half an unsplit source represents.
        assert_eq!(match_keys(&half, &target), vec![None; half.len()]);
    }

    #[test]
    fn trusted_logical_anchor_disambiguates_added_number_row() {
        let source: Vec<_> = (0..2)
            .flat_map(|y| (0..3).map(move |x| key(x as f32, y as f32)))
            .collect();
        let target: Vec<_> = (-1..2)
            .flat_map(|y| (0..3).map(move |x| key(x as f32 + 10.0, y as f32)))
            .collect();
        let mut sp = vec![None; source.len()];
        let mut tp = vec![None; target.len()];
        let anchor = LogicalPosition {
            id: "fingers.home.index".into(),
            ..LogicalPosition::default()
        };
        sp[0] = Some(anchor.clone());
        tp[3] = Some(anchor);
        let mapping = match_keys_with_positions(&source, &target, &sp, &tp);
        assert_eq!(
            mapping.iter().map(|m| m.target).collect::<Vec<_>>(),
            (3..target.len()).map(Some).collect::<Vec<_>>()
        );
        assert_eq!(mapping[0].reason, MatchReason::LogicalPosition);
    }

    #[test]
    fn thumb_anchor_cannot_shift_unannotated_finger_rows() {
        let mut source: Vec<_> = (0..2)
            .flat_map(|y| (0..3).map(move |x| key(x as f32, y as f32)))
            .collect();
        let mut target: Vec<_> = (0..3)
            .flat_map(|y| (0..3).map(move |x| key(x as f32, y as f32)))
            .collect();
        source.push(key(1.0, 4.0));
        target.push(key(1.0, 5.0));
        let mut sp = vec![None; source.len()];
        let mut tp = vec![None; target.len()];
        let anchor = LogicalPosition {
            id: "thumb.inner".into(),
            hand: None,
            cluster: Some(KeyCluster::Thumb),
        };
        sp[source.len() - 1] = Some(anchor.clone());
        tp[target.len() - 1] = Some(anchor);
        let mapping = match_keys_with_positions(&source, &target, &sp, &tp);
        assert!(mapping[..source.len() - 1]
            .iter()
            .all(|m| m.target.is_none()));
        assert_eq!(mapping.last().unwrap().target, Some(target.len() - 1));
    }

    #[test]
    fn global_assignment_beats_greedy_and_can_choose_unmatched() {
        let (cost, assignment) = minimum_assignment(&[
            vec![0.0, 0.1, UNMATCHED, UNMATCHED],
            vec![0.01, FORBIDDEN, UNMATCHED, UNMATCHED],
        ]);
        assert_eq!(assignment, vec![1, 0]);
        assert!((cost - 0.11).abs() < EPS);
        let (cost, assignment) = minimum_assignment(&[vec![FORBIDDEN, UNMATCHED]]);
        assert_eq!(assignment, vec![1]);
        assert_eq!(cost, UNMATCHED);
    }

    #[test]
    fn coincident_targets_and_matrix_labels_do_not_create_certainty() {
        let mut source = irregular();
        let mut target = source.clone();
        target.push(target[0].clone());
        source[0].label = "0,0".into();
        target[0].label = "0,0".into();
        target.last_mut().unwrap().label = "arbitrary keycode".into();
        let mapping = match_keys(&source, &target);
        assert_eq!(mapping[0], None);
        assert_eq!(
            &mapping[1..],
            &(1..source.len()).map(Some).collect::<Vec<_>>()
        );
    }

    #[test]
    fn invalid_metadata_or_missing_anchor_geometry_is_not_ignored() {
        let source = irregular();
        let mut target = source.clone();
        let anchor = LogicalPosition {
            id: "home.index".into(),
            ..LogicalPosition::default()
        };
        let mut sp = vec![None; source.len()];
        let mut tp = vec![None; target.len()];
        sp[0] = Some(anchor.clone());
        tp[0] = Some(anchor.clone());
        target[0].x = f32::NAN;
        let mapping = match_keys_with_positions(&source, &target, &sp, &tp);
        assert_eq!(mapping[0].target, None);
        assert_eq!(mapping[0].reason, MatchReason::InvalidGeometry);
        sp[1] = Some(anchor);
        assert!(match_keys_with_positions(&source, &target, &sp, &tp)
            .iter()
            .all(|m| m.reason == MatchReason::ConflictingMetadata));
        assert!(match_keys_with_positions(&source, &target, &sp[..1], &tp)
            .iter()
            .all(|m| m.reason == MatchReason::ConflictingMetadata));
    }

    #[test]
    fn missing_and_invalid_geometry_never_fall_back_to_indices() {
        let source = irregular();
        assert!(match_keys(&[], &source).is_empty());
        assert_eq!(match_keys(&source, &[]), vec![None; source.len()]);
        let invalid = vec![
            key(f32::NAN, 0.0),
            KeyGeometry {
                w: 0.0,
                ..key(1.0, 1.0)
            },
        ];
        assert_eq!(match_keys(&invalid, &source), vec![None; invalid.len()]);
    }
}
