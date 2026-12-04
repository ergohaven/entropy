//! Geometry-only regression from the reported K:04 -> SM62 transfer.
//! No user bindings, application identities, device identifiers or macro bytes.
use super::KeyGeometry;

fn thumb_pairs() -> [(usize, usize); 8] {
    [
        (26, 54),
        (27, 55),
        (28, 56),
        (29, 57),
        (57, 58),
        (58, 59),
        (59, 60),
        (55, 61),
    ]
}

#[test]
fn detached_thumbs_preserve_inner_positions_and_common_fingers() {
    let (source, target, fingers) = case();
    let mapping = super::match_keys(&source, &target);
    assert_eq!(fingers.len(), 48);
    for (s, t) in fingers.into_iter().chain(thumb_pairs()) {
        assert_eq!(mapping[s], Some(t), "physical source position {s}");
    }
    for excess in [24, 25, 48, 56] {
        assert_eq!(mapping[excess], None, "surplus/side source {excess}");
    }
    assert_eq!(mapping.iter().flatten().count(), 56);
    println!(
        "geometry_replay_count={} thumb_pairs={:?}",
        mapping.iter().flatten().count(),
        thumb_pairs().map(|(s, _)| (s, mapping[s].unwrap()))
    );
    let used: std::collections::BTreeSet<_> = mapping.iter().flatten().copied().collect();
    assert_eq!(used.len(), 56);
    for side in [12, 26, 40, 25, 39, 53] {
        assert!(
            !used.contains(&side),
            "outer side target {side} is not a thumb"
        );
    }
}
fn compact_split(thumbs: usize) -> (Vec<KeyGeometry>, Vec<Vec<usize>>) {
    let mut keys = Vec::new();
    let mut rows = Vec::new();
    for right in [false, true] {
        let x = |v| if right { 20.0 - v } else { v };
        for y in 0..3 {
            for col in 0..6 {
                keys.push(KeyGeometry {
                    x: x(col as f32),
                    y: y as f32,
                    w: 1.0,
                    h: 1.0,
                    label: String::new(),
                });
            }
        }
        let mut row = Vec::new();
        for col in (0..thumbs).rev() {
            row.push(keys.len());
            keys.push(KeyGeometry {
                x: x(6.0 - col as f32),
                y: 3.5 + 0.04 * (col * col) as f32,
                w: 1.0,
                h: 1.0,
                label: String::new(),
            });
        }
        row.reverse(); // Inner to outer, independently on each hand.
        rows.push(row);
    }
    (keys, rows)
}

#[test]
fn invalid_thumb_row_cannot_keep_partial_translation_matches() {
    let (source, rows) = compact_split(4);
    for noncompact in [false, true] {
        let mut target = source.clone();
        if noncompact {
            target[rows[0][1]].y += 2.0;
        } else {
            target[rows[0][1]] = target[rows[0][0]].clone();
        }
        let mapping = super::match_keys(&source, &target);
        assert!(
            rows[0].iter().all(|&s| mapping[s].is_none()),
            "invalid entire row must fail closed: {mapping:?}"
        );
        for &s in &rows[1] {
            assert_eq!(mapping[s], Some(s), "other hand stays independent");
        }
    }
}

#[test]
fn thumb_metadata_is_checked_before_ordering_not_removed_from_geometry() {
    use super::{KeyCluster, LogicalPosition, MatchReason};
    let (source, target, _) = case();
    let mut sp = vec![None; source.len()];
    let mut tp = vec![None; target.len()];
    for (s, t) in thumb_pairs() {
        let cluster = Some(LogicalPosition {
            cluster: Some(KeyCluster::Thumb),
            ..Default::default()
        });
        sp[s] = cluster.clone();
        tp[t] = cluster;
    }
    // Include source outer surplus: metadata must not change its ordinal.
    for s in [25, 56] {
        sp[s] = Some(LogicalPosition {
            cluster: Some(KeyCluster::Thumb),
            ..Default::default()
        });
    }
    let mapping = super::match_keys_with_positions(&source, &target, &sp, &tp);
    for (s, t) in thumb_pairs() {
        assert_eq!(mapping[s].target, Some(t));
    }
    sp.fill(None);
    tp.fill(None);
    sp[29] = Some(LogicalPosition {
        cluster: Some(KeyCluster::Other),
        ..Default::default()
    });
    let mapping = super::match_keys_with_positions(&source, &target, &sp, &tp);
    for s in [25, 26, 27, 28, 29] {
        assert_eq!(
            mapping[s].target, None,
            "no compressed ordinal after annotation at {s}"
        );
    }
    // An exact shared ID remains authoritative even if it contradicts the
    // inferred thumb order; do not override it or reuse its target.
    sp.fill(None);
    sp[29] = Some(LogicalPosition {
        id: "left.thumb.explicit".into(),
        ..Default::default()
    });
    tp[55] = sp[29].clone();
    let mapping = super::match_keys_with_positions(&source, &target, &sp, &tp);
    assert_eq!(mapping[29].target, Some(55));
    assert_eq!(mapping[29].reason, MatchReason::LogicalPosition);
    for s in [25, 26, 27, 28] {
        assert_eq!(mapping[s].target, None);
    }
    tp[55] = None;
    tp[57] = sp[29].clone();
    let mapping = super::match_keys_with_positions(&source, &target, &sp, &tp);
    for (s, t) in thumb_pairs() {
        assert_eq!(mapping[s].target, Some(t));
    }
}

#[test]
fn remote_inner_key_does_not_disappear_and_shift_thumb_ordinals() {
    let (source, rows) = compact_split(4);
    let mut target = source.clone();
    target[rows[0][0]].x += 2.0;
    let mapping = super::match_keys(&source, &target);
    assert!(rows[0].iter().all(|&s| mapping[s].is_none()), "{mapping:?}");
}

#[test]
fn thumb_order_survives_reordering_pitch_and_independent_cluster_motion() {
    let (source, target, fingers) = case();
    let expected: Vec<_> = fingers.into_iter().chain(thumb_pairs()).collect();
    // Reverse both serialized arrays, change units and arbitrary legends. Move
    // thumbs independently enough that rigid finger translation cannot match.
    let mut source = source;
    let mut target = target;
    for (i, k) in source.iter_mut().enumerate() {
        k.label = format!("target matrix-looking {i},0");
    }
    for (i, k) in target.iter_mut().enumerate() {
        k.x = k.x * 17.0 - 20.0;
        k.y = k.y * 17.0 + 80.0;
        k.w *= 17.0;
        k.h *= 17.0;
        k.label = format!("source binding-looking {i}");
        if i >= 54 {
            k.y += 5.0;
        }
    }
    source.reverse();
    target.reverse();
    let mapping = super::match_keys(&source, &target);
    for (s, t) in expected {
        assert_eq!(mapping[source.len() - 1 - s], Some(target.len() - 1 - t));
    }
    assert_eq!(mapping.iter().flatten().count(), 56);
    // The reverse import preserves the same inner correspondence, rather than
    // dropping the opposite end of the now-larger target thumb row.
    let (source, target, _) = case();
    let reverse = super::match_keys(&target, &source);
    for (s, t) in thumb_pairs() {
        assert_eq!(reverse[t], Some(s));
    }
}

#[test]
fn five_to_four_synthetic_thumbs_keep_inner_four_on_each_hand() {
    let (source, sr) = compact_split(5);
    let (mut target, tr) = compact_split(4);
    for row in &tr {
        for &t in row {
            target[t].y += 0.6;
        }
    }
    let mapping = super::match_keys(&source, &target);
    for (s, t) in sr.iter().zip(&tr) {
        for (&s, &t) in s.iter().zip(t) {
            assert_eq!(mapping[s], Some(t));
        }
        assert_eq!(mapping[s[4]], None);
    }
}

fn rotated_layout_point(
    x: f32,
    y: f32,
    origin_x: f32,
    origin_y: f32,
    rotation_deg: f32,
) -> (f32, f32) {
    if rotation_deg == 0.0 {
        return (x, y);
    }
    let angle = rotation_deg.to_radians();
    let dx = x - origin_x;
    let dy = y - origin_y;
    (
        origin_x + dx * angle.cos() - dy * angle.sin(),
        origin_y + dx * angle.sin() + dy * angle.cos(),
    )
}
fn keys(points: &[[f32; 7]]) -> Vec<KeyGeometry> {
    points
        .iter()
        .map(|&[x, y, w, h, rx, ry, r]| {
            let (x, y) = rotated_layout_point(x + w * 0.5, y + h * 0.5, rx, ry, r);
            KeyGeometry {
                x,
                y,
                w,
                h,
                label: String::new(),
            }
        })
        .collect()
}
pub(super) fn case() -> (Vec<KeyGeometry>, Vec<KeyGeometry>, Vec<(usize, usize)>) {
    let source = keys(&[
        [
            1.0_f32, 0.4_f32, 1.0_f32, 1.0_f32, 1.0_f32, 0.0_f32, 0.0_f32,
        ],
        [
            2.0_f32, 0.4_f32, 1.0_f32, 1.0_f32, 1.0_f32, 0.0_f32, 0.0_f32,
        ],
        [
            3.0_f32,
            -0.049999982_f32,
            1.0_f32,
            1.0_f32,
            1.0_f32,
            0.0_f32,
            0.0_f32,
        ],
        [
            4.0_f32,
            -0.14999998_f32,
            1.0_f32,
            1.0_f32,
            1.0_f32,
            0.0_f32,
            0.0_f32,
        ],
        [
            5.0_f32,
            -0.049999975_f32,
            1.0_f32,
            1.0_f32,
            1.0_f32,
            0.0_f32,
            0.0_f32,
        ],
        [
            6.0_f32,
            0.10000003_f32,
            1.0_f32,
            1.0_f32,
            1.0_f32,
            0.0_f32,
            0.0_f32,
        ],
        [
            1.0_f32,
            1.4000001_f32,
            1.0_f32,
            1.0_f32,
            1.0_f32,
            0.0_f32,
            0.0_f32,
        ],
        [
            2.0_f32,
            1.4000001_f32,
            1.0_f32,
            1.0_f32,
            1.0_f32,
            0.0_f32,
            0.0_f32,
        ],
        [
            3.0_f32,
            0.9500001_f32,
            1.0_f32,
            1.0_f32,
            1.0_f32,
            0.0_f32,
            0.0_f32,
        ],
        [
            4.0_f32,
            0.8500001_f32,
            1.0_f32,
            1.0_f32,
            1.0_f32,
            0.0_f32,
            0.0_f32,
        ],
        [
            5.0_f32,
            0.9500001_f32,
            1.0_f32,
            1.0_f32,
            1.0_f32,
            0.0_f32,
            0.0_f32,
        ],
        [
            6.0_f32,
            1.1000001_f32,
            1.0_f32,
            1.0_f32,
            1.0_f32,
            0.0_f32,
            0.0_f32,
        ],
        [
            1.0_f32, 2.4_f32, 1.0_f32, 1.0_f32, 1.0_f32, 0.0_f32, 0.0_f32,
        ],
        [
            2.0_f32, 2.4_f32, 1.0_f32, 1.0_f32, 1.0_f32, 0.0_f32, 0.0_f32,
        ],
        [
            3.0_f32, 1.95_f32, 1.0_f32, 1.0_f32, 1.0_f32, 0.0_f32, 0.0_f32,
        ],
        [
            4.0_f32, 1.85_f32, 1.0_f32, 1.0_f32, 1.0_f32, 0.0_f32, 0.0_f32,
        ],
        [
            5.0_f32, 1.95_f32, 1.0_f32, 1.0_f32, 1.0_f32, 0.0_f32, 0.0_f32,
        ],
        [
            6.0_f32,
            2.1000001_f32,
            1.0_f32,
            1.0_f32,
            1.0_f32,
            0.0_f32,
            0.0_f32,
        ],
        [
            1.0_f32, 3.4_f32, 1.0_f32, 1.0_f32, 1.0_f32, 0.0_f32, 0.0_f32,
        ],
        [
            2.0_f32, 3.4_f32, 1.0_f32, 1.0_f32, 1.0_f32, 0.0_f32, 0.0_f32,
        ],
        [
            3.0_f32, 2.95_f32, 1.0_f32, 1.0_f32, 1.0_f32, 0.0_f32, 0.0_f32,
        ],
        [
            4.0_f32,
            2.8500001_f32,
            1.0_f32,
            1.0_f32,
            1.0_f32,
            0.0_f32,
            0.0_f32,
        ],
        [
            5.0_f32, 2.95_f32, 1.0_f32, 1.0_f32, 1.0_f32, 0.0_f32, 0.0_f32,
        ],
        [
            6.0_f32,
            3.1000001_f32,
            1.0_f32,
            1.0_f32,
            1.0_f32,
            0.0_f32,
            0.0_f32,
        ],
        [
            7.0_f32,
            3.1000001_f32,
            1.0_f32,
            1.0_f32,
            1.0_f32,
            0.0_f32,
            0.0_f32,
        ],
        [
            3.0_f32,
            3.9500003_f32,
            1.0_f32,
            1.0_f32,
            1.0_f32,
            0.0_f32,
            0.0_f32,
        ],
        [
            4.0_f32,
            3.8500004_f32,
            1.0_f32,
            1.0_f32,
            1.0_f32,
            0.0_f32,
            0.0_f32,
        ],
        [
            5.1_f32, 4.15_f32, 1.0_f32, 1.0_f32, 5.6_f32, 4.65_f32, 8.0_f32,
        ],
        [
            6.1_f32, 4.4_f32, 1.0_f32, 1.0_f32, 6.6_f32, 4.9_f32, 16.0_f32,
        ],
        [
            7.1_f32, 4.75_f32, 1.0_f32, 1.0_f32, 7.6_f32, 5.25_f32, 24.0_f32,
        ],
        [
            12.0_f32, 0.1_f32, 1.0_f32, 1.0_f32, 12.0_f32, 0.1_f32, 0.0_f32,
        ],
        [
            13.0_f32,
            -0.050000004_f32,
            1.0_f32,
            1.0_f32,
            12.0_f32,
            0.1_f32,
            0.0_f32,
        ],
        [
            14.0_f32, -0.15_f32, 1.0_f32, 1.0_f32, 12.0_f32, 0.1_f32, 0.0_f32,
        ],
        [
            15.0_f32,
            -0.050000004_f32,
            1.0_f32,
            1.0_f32,
            12.0_f32,
            0.1_f32,
            0.0_f32,
        ],
        [
            16.0_f32,
            0.39999998_f32,
            1.0_f32,
            1.0_f32,
            12.0_f32,
            0.1_f32,
            0.0_f32,
        ],
        [
            17.0_f32,
            0.39999998_f32,
            1.0_f32,
            1.0_f32,
            12.0_f32,
            0.1_f32,
            0.0_f32,
        ],
        [
            12.0_f32,
            1.0999999_f32,
            1.0_f32,
            1.0_f32,
            12.0_f32,
            0.1_f32,
            0.0_f32,
        ],
        [
            13.0_f32,
            0.9499999_f32,
            1.0_f32,
            1.0_f32,
            12.0_f32,
            0.1_f32,
            0.0_f32,
        ],
        [
            14.0_f32,
            0.8499999_f32,
            1.0_f32,
            1.0_f32,
            12.0_f32,
            0.1_f32,
            0.0_f32,
        ],
        [
            15.0_f32,
            0.9499999_f32,
            1.0_f32,
            1.0_f32,
            12.0_f32,
            0.1_f32,
            0.0_f32,
        ],
        [
            16.0_f32,
            1.3999999_f32,
            1.0_f32,
            1.0_f32,
            12.0_f32,
            0.1_f32,
            0.0_f32,
        ],
        [
            17.0_f32,
            1.3999999_f32,
            1.0_f32,
            1.0_f32,
            12.0_f32,
            0.1_f32,
            0.0_f32,
        ],
        [
            12.0_f32, 2.1_f32, 1.0_f32, 1.0_f32, 12.0_f32, 0.1_f32, 0.0_f32,
        ],
        [
            13.0_f32,
            1.9499999_f32,
            1.0_f32,
            1.0_f32,
            12.0_f32,
            0.1_f32,
            0.0_f32,
        ],
        [
            14.0_f32,
            1.8499999_f32,
            1.0_f32,
            1.0_f32,
            12.0_f32,
            0.1_f32,
            0.0_f32,
        ],
        [
            15.0_f32,
            1.9499999_f32,
            1.0_f32,
            1.0_f32,
            12.0_f32,
            0.1_f32,
            0.0_f32,
        ],
        [
            16.0_f32,
            2.3999999_f32,
            1.0_f32,
            1.0_f32,
            12.0_f32,
            0.1_f32,
            0.0_f32,
        ],
        [
            17.0_f32,
            2.3999999_f32,
            1.0_f32,
            1.0_f32,
            12.0_f32,
            0.1_f32,
            0.0_f32,
        ],
        [
            11.0_f32, 3.1_f32, 1.0_f32, 1.0_f32, 12.0_f32, 0.1_f32, 0.0_f32,
        ],
        [
            12.0_f32, 3.1_f32, 1.0_f32, 1.0_f32, 12.0_f32, 0.1_f32, 0.0_f32,
        ],
        [
            13.0_f32,
            2.9499998_f32,
            1.0_f32,
            1.0_f32,
            12.0_f32,
            0.1_f32,
            0.0_f32,
        ],
        [
            14.0_f32, 2.85_f32, 1.0_f32, 1.0_f32, 12.0_f32, 0.1_f32, 0.0_f32,
        ],
        [
            15.0_f32,
            2.9499998_f32,
            1.0_f32,
            1.0_f32,
            12.0_f32,
            0.1_f32,
            0.0_f32,
        ],
        [
            16.0_f32,
            3.3999999_f32,
            1.0_f32,
            1.0_f32,
            12.0_f32,
            0.1_f32,
            0.0_f32,
        ],
        [
            17.0_f32,
            3.3999999_f32,
            1.0_f32,
            1.0_f32,
            12.0_f32,
            0.1_f32,
            0.0_f32,
        ],
        [
            14.0_f32,
            3.8499997_f32,
            1.0_f32,
            1.0_f32,
            12.0_f32,
            0.1_f32,
            0.0_f32,
        ],
        [
            15.0_f32,
            3.9499996_f32,
            1.0_f32,
            1.0_f32,
            12.0_f32,
            0.1_f32,
            0.0_f32,
        ],
        [
            10.9_f32, 4.75_f32, 1.0_f32, 1.0_f32, 11.4_f32, 5.25_f32, -24.0_f32,
        ],
        [
            11.9_f32, 4.4_f32, 1.0_f32, 1.0_f32, 12.4_f32, 4.9_f32, -16.0_f32,
        ],
        [
            12.9_f32, 4.15_f32, 1.0_f32, 1.0_f32, 13.4_f32, 4.65_f32, -8.0_f32,
        ],
    ]);
    let target = keys(&[
        [
            1.246818_f32,
            0.442375_f32,
            1.0388_f32,
            1.0388_f32,
            1.246818_f32,
            0.442375_f32,
            -9.0_f32,
        ],
        [
            2.4193_f32, 0.159_f32, 1.0388_f32, 1.0388_f32, 2.4193_f32, 0.159_f32, 0.0_f32,
        ],
        [
            3.4707_f32, 0.0176_f32, 1.0388_f32, 1.0388_f32, 3.4707_f32, 0.0176_f32, 0.0_f32,
        ],
        [
            4.7516_f32, 0.0176_f32, 1.0388_f32, 1.0388_f32, 4.7516_f32, 0.0176_f32, 0.0_f32,
        ],
        [
            5.8013_f32, 0.1605_f32, 1.0388_f32, 1.0388_f32, 5.8013_f32, 0.1605_f32, 0.0_f32,
        ],
        [
            6.855_f32, 0.3034_f32, 1.0388_f32, 1.0388_f32, 6.855_f32, 0.3034_f32, 0.0_f32,
        ],
        [
            14.188_f32, 0.1353_f32, 1.0414_f32, 1.0414_f32, 14.188_f32, 0.1353_f32, 0.0_f32,
        ],
        [
            15.2336_f32,
            0.0169_f32,
            1.0414_f32,
            1.0414_f32,
            15.2336_f32,
            0.0169_f32,
            0.0_f32,
        ],
        [
            16.2791_f32,
            0.0169_f32,
            1.0414_f32,
            1.0414_f32,
            16.2791_f32,
            0.0169_f32,
            0.0_f32,
        ],
        [
            17.4676_f32,
            0.1353_f32,
            1.0414_f32,
            1.0414_f32,
            17.4676_f32,
            0.1353_f32,
            0.0_f32,
        ],
        [
            18.5212_f32,
            0.2823_f32,
            1.0414_f32,
            1.0414_f32,
            18.5212_f32,
            0.2823_f32,
            0.0_f32,
        ],
        [
            19.730076_f32,
            0.303218_f32,
            1.0414_f32,
            1.0414_f32,
            19.730076_f32,
            0.303218_f32,
            9.0_f32,
        ],
        [
            0.040005_f32,
            1.471458_f32,
            1.0388_f32,
            1.0388_f32,
            0.040005_f32,
            1.471458_f32,
            -15.0_f32,
        ],
        [
            1.422018_f32,
            1.514975_f32,
            1.0388_f32,
            1.0388_f32,
            1.422018_f32,
            1.514975_f32,
            -9.0_f32,
        ],
        [
            2.9405_f32, 1.2104_f32, 1.0388_f32, 1.0388_f32, 2.9405_f32, 1.2104_f32, 0.0_f32,
        ],
        [
            3.9919_f32, 1.0659_f32, 1.0388_f32, 1.0388_f32, 3.9919_f32, 1.0659_f32, 0.0_f32,
        ],
        [
            5.0433_f32, 1.2104_f32, 1.0388_f32, 1.0388_f32, 5.0433_f32, 1.2104_f32, 0.0_f32,
        ],
        [
            6.0948_f32, 1.3518_f32, 1.0388_f32, 1.0388_f32, 6.0948_f32, 1.3518_f32, 0.0_f32,
        ],
        [
            7.1462_f32, 1.3518_f32, 1.0388_f32, 1.0388_f32, 7.1462_f32, 1.3518_f32, 0.0_f32,
        ],
        [
            13.8118_f32,
            1.3358_f32,
            1.0414_f32,
            1.0414_f32,
            13.8118_f32,
            1.3358_f32,
            0.0_f32,
        ],
        [
            14.866_f32, 1.1869_f32, 1.0414_f32, 1.0414_f32, 14.866_f32, 1.1869_f32, 0.0_f32,
        ],
        [
            15.9201_f32,
            1.0751_f32,
            1.0414_f32,
            1.0414_f32,
            15.9201_f32,
            1.0751_f32,
            0.0_f32,
        ],
        [
            16.9715_f32,
            1.1686_f32,
            1.0414_f32,
            1.0414_f32,
            16.9715_f32,
            1.1686_f32,
            0.0_f32,
        ],
        [
            18.0285_f32,
            1.336_f32,
            1.0414_f32,
            1.0414_f32,
            18.0285_f32,
            1.336_f32,
            0.0_f32,
        ],
        [
            19.563675_f32,
            1.338818_f32,
            1.0414_f32,
            1.0414_f32,
            19.563675_f32,
            1.338818_f32,
            9.0_f32,
        ],
        [
            20.971558_f32,
            1.190105_f32,
            1.0414_f32,
            1.0414_f32,
            20.971558_f32,
            1.190105_f32,
            15.0_f32,
        ],
        [
            0.310605_f32,
            2.476658_f32,
            1.0388_f32,
            1.0388_f32,
            0.310605_f32,
            2.476658_f32,
            -15.0_f32,
        ],
        [
            1.591118_f32,
            2.557275_f32,
            1.0388_f32,
            1.0388_f32,
            1.591118_f32,
            2.557275_f32,
            -9.0_f32,
        ],
        [
            2.9405_f32, 2.2618_f32, 1.0388_f32, 1.0388_f32, 2.9405_f32, 2.2618_f32, 0.0_f32,
        ],
        [
            3.9919_f32, 2.1173_f32, 1.0388_f32, 1.0388_f32, 3.9919_f32, 2.1173_f32, 0.0_f32,
        ],
        [
            5.0433_f32, 2.2618_f32, 1.0388_f32, 1.0388_f32, 5.0433_f32, 2.2618_f32, 0.0_f32,
        ],
        [
            6.0948_f32, 2.4032_f32, 1.0388_f32, 1.0388_f32, 6.0948_f32, 2.4032_f32, 0.0_f32,
        ],
        [
            7.1462_f32, 2.4032_f32, 1.0388_f32, 1.0388_f32, 7.1462_f32, 2.4032_f32, 0.0_f32,
        ],
        [
            13.8118_f32,
            2.39_f32,
            1.0414_f32,
            1.0414_f32,
            13.8118_f32,
            2.39_f32,
            0.0_f32,
        ],
        [
            14.866_f32, 2.2411_f32, 1.0414_f32, 1.0414_f32, 14.866_f32, 2.2411_f32, 0.0_f32,
        ],
        [
            15.9201_f32,
            2.1292_f32,
            1.0414_f32,
            1.0414_f32,
            15.9201_f32,
            2.1292_f32,
            0.0_f32,
        ],
        [
            16.9715_f32,
            2.2229_f32,
            1.0414_f32,
            1.0414_f32,
            16.9715_f32,
            2.2229_f32,
            0.0_f32,
        ],
        [
            18.0285_f32,
            2.3902_f32,
            1.0414_f32,
            1.0414_f32,
            18.0285_f32,
            2.3902_f32,
            0.0_f32,
        ],
        [
            19.394875_f32,
            2.384118_f32,
            1.0414_f32,
            1.0414_f32,
            19.394875_f32,
            2.384118_f32,
            9.0_f32,
        ],
        [
            20.700357_f32,
            2.198005_f32,
            1.0414_f32,
            1.0414_f32,
            20.700357_f32,
            2.198005_f32,
            15.0_f32,
        ],
        [
            0.581105_f32,
            3.494258_f32,
            1.0388_f32,
            1.0388_f32,
            0.581105_f32,
            3.494258_f32,
            -15.0_f32,
        ],
        [
            1.760218_f32,
            3.599375_f32,
            1.0388_f32,
            1.0388_f32,
            1.760218_f32,
            3.599375_f32,
            -9.0_f32,
        ],
        [
            2.9405_f32, 3.3132_f32, 1.0388_f32, 1.0388_f32, 2.9405_f32, 3.3132_f32, 0.0_f32,
        ],
        [
            3.9919_f32, 3.1687_f32, 1.0388_f32, 1.0388_f32, 3.9919_f32, 3.1687_f32, 0.0_f32,
        ],
        [
            5.0433_f32, 3.3132_f32, 1.0388_f32, 1.0388_f32, 5.0433_f32, 3.3132_f32, 0.0_f32,
        ],
        [
            6.0948_f32, 3.4546_f32, 1.0388_f32, 1.0388_f32, 6.0948_f32, 3.4546_f32, 0.0_f32,
        ],
        [
            7.1462_f32, 3.4546_f32, 1.0388_f32, 1.0388_f32, 7.1462_f32, 3.4546_f32, 0.0_f32,
        ],
        [
            13.8118_f32,
            3.4441_f32,
            1.0414_f32,
            1.0414_f32,
            13.8118_f32,
            3.4441_f32,
            0.0_f32,
        ],
        [
            14.866_f32, 3.2953_f32, 1.0414_f32, 1.0414_f32, 14.866_f32, 3.2953_f32, 0.0_f32,
        ],
        [
            15.9201_f32,
            3.1834_f32,
            1.0414_f32,
            1.0414_f32,
            15.9201_f32,
            3.1834_f32,
            0.0_f32,
        ],
        [
            16.9715_f32,
            3.277_f32,
            1.0414_f32,
            1.0414_f32,
            16.9715_f32,
            3.277_f32,
            0.0_f32,
        ],
        [
            18.0285_f32,
            3.4444_f32,
            1.0414_f32,
            1.0414_f32,
            18.0285_f32,
            3.4444_f32,
            0.0_f32,
        ],
        [
            19.224575_f32,
            3.428718_f32,
            1.0414_f32,
            1.0414_f32,
            19.224575_f32,
            3.428718_f32,
            9.0_f32,
        ],
        [
            20.429058_f32,
            3.218205_f32,
            1.0414_f32,
            1.0414_f32,
            20.429058_f32,
            3.218205_f32,
            15.0_f32,
        ],
        [
            4.474531_f32,
            4.795277_f32,
            1.0388_f32,
            1.0388_f32,
            4.474531_f32,
            4.795277_f32,
            -10.0_f32,
        ],
        [
            5.6551_f32, 4.6286_f32, 1.0388_f32, 1.0388_f32, 5.6551_f32, 4.6286_f32, 0.0_f32,
        ],
        [
            6.850577_f32,
            4.658031_f32,
            1.0388_f32,
            1.0388_f32,
            6.850577_f32,
            4.658031_f32,
            10.0_f32,
        ],
        [
            8.010647_f32,
            4.900566_f32,
            1.0388_f32,
            1.0388_f32,
            8.010647_f32,
            4.900566_f32,
            20.0_f32,
        ],
        [
            13.004366_f32,
            5.242747_f32,
            1.0414_f32,
            1.0414_f32,
            13.004366_f32,
            5.242747_f32,
            -20.0_f32,
        ],
        [
            14.125731_f32,
            4.826677_f32,
            1.0414_f32,
            1.0414_f32,
            14.125731_f32,
            4.826677_f32,
            -10.0_f32,
        ],
        [
            15.3069_f32,
            4.6208_f32,
            1.0414_f32,
            1.0414_f32,
            15.3069_f32,
            4.6208_f32,
            0.0_f32,
        ],
        [
            16.509176_f32,
            4.609631_f32,
            1.0414_f32,
            1.0414_f32,
            16.509176_f32,
            4.609631_f32,
            10.0_f32,
        ],
    ]);
    (
        source,
        target,
        vec![
            (0, 0),
            (1, 1),
            (2, 2),
            (3, 3),
            (4, 4),
            (5, 5),
            (6, 13),
            (7, 14),
            (8, 15),
            (9, 16),
            (10, 17),
            (11, 18),
            (12, 27),
            (13, 28),
            (14, 29),
            (15, 30),
            (16, 31),
            (17, 32),
            (18, 41),
            (19, 42),
            (20, 43),
            (21, 44),
            (22, 45),
            (23, 46),
            (30, 6),
            (31, 7),
            (32, 8),
            (33, 9),
            (34, 10),
            (35, 11),
            (36, 19),
            (37, 20),
            (38, 21),
            (39, 22),
            (40, 23),
            (41, 24),
            (42, 33),
            (43, 34),
            (44, 35),
            (45, 36),
            (46, 37),
            (47, 38),
            (49, 47),
            (50, 48),
            (51, 49),
            (52, 50),
            (53, 51),
            (54, 52),
        ],
    )
}
