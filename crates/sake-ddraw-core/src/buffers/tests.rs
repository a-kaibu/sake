//! 頂点バッファの計算の性質。実機の答えとの一致は guest/d3d7pv・d3d7pvs・d3d6vb が見る。

use proptest::prelude::*;

use sake_raster::fixed3d::fvf_stride;

use super::*;

/// 位置の形と、法線・予約・色・テクスチャの組の数を混ぜた FVF。
fn fvf() -> impl Strategy<Value = u32> {
    (prop_oneof![Just(0), Just(XYZ), Just(XYZRHW)], 0..16u32, 0..9u32).prop_map(|(position, extras, pairs)| position | extras << 4 | pairs << 8)
}

fn screen() -> Screen {
    Screen::early(&[0, 0, 16, 16, 0, 0x3f80_0000])
}

fn clip(w: f32) -> ClipVertex {
    ClipVertex { x: 0.5, y: 0.5, z: 0.25, w, color: 0x1122_3344, specular: 0, tu: 0, tv: 0 }
}

proptest! {
    #[test]
    fn the_slots_follow_one_another(fvf in fvf()) {
        let at = slots(fvf);
        let mut next: usize = match fvf & POSITION { XYZ => 3, XYZRHW => 4, _ => 0 };
        next = next.saturating_add(if fvf & 0x10 != 0 { 3 } else { 0 }).saturating_add(usize::from(fvf & 0x20 != 0));
        for (bit, slot) in [(0x40, at.diffuse), (0x80, at.specular)] {
            prop_assert_eq!(slot, (fvf & bit != 0).then_some(next));
            next = next.saturating_add(usize::from(fvf & bit != 0));
        }
        prop_assert_eq!(at.uv, next);
    }

    #[test]
    fn strided_parts_stay_in_the_vertex(fvf in fvf(), read_normal in any::<bool>()) {
        let build = strided_fvf(fvf);
        let words = usize::clamped(fvf_stride(build) / 4);
        prop_assert!(words >= 3);
        let parts = strided_parts(build, read_normal);
        prop_assert_eq!(parts.first(), Some(&Part { array: 0, length: 12, word: 0 }));
        let mut vertex = vec![0u32; words];
        for part in parts {
            prop_assert!(part.word.saturating_add(usize::clamped(part.length / 4)) <= words);
            prop_assert!(part.array != 1 || read_normal);
            place(&mut vertex, part.word, &vec![0xff; usize::clamped(part.length)]);
        }
        prop_assert_eq!(vertex.len(), words);
    }

    #[test]
    fn a_vertex_needs_a_depth(w in prop_oneof![Just(0.0f32), Just(f32::INFINITY), Just(f32::NAN), 0.5..4.0f32]) {
        let made = processed(&clip(w), &screen(), [0.25, 0.75]);
        prop_assert_eq!(made.is_some(), w.is_finite() && w != 0.0);
        if let Some(made) = made {
            prop_assert!((made.z - (0.25 + 0.125 / w)).abs() < 1.0e-6);
        }
    }

    #[test]
    fn without_copying_only_the_position_changes(source in fvf(), target in fvf(), lit in any::<bool>(), old in proptest::collection::vec(any::<u32>(), 0..32), given in proptest::collection::vec(any::<u32>(), 0..32)) {
        let vertex = Processed { x: 1.0, y: 2.0, z: 3.0, rhw: 4.0, color: 5 };
        let mut words = old.clone();
        let placed = written(&mut words, &vertex, &given, Writing { source, target, lit, copy: false });
        let length = match target & POSITION { XYZ => 3, XYZRHW => 4, _ => 0 };
        prop_assert_eq!(placed, length != 0);
        prop_assert_eq!(words.get(length.min(old.len())..), old.get(length.min(old.len())..));
    }

    #[test]
    fn a_row_never_wraps(base in any::<u32>(), stride in any::<u32>(), index in any::<u32>()) {
        let wide = u64::from(stride).saturating_mul(u64::from(index)).saturating_add(u64::from(base));
        prop_assert_eq!(Row { base, stride }.at(index), u32::try_from(wide).ok());
    }

    #[test]
    fn a_run_never_wraps(count in any::<u32>(), stride in any::<u32>()) {
        let wide = u64::from(count).saturating_mul(u64::from(stride));
        prop_assert_eq!(Run { count, stride }.bytes(), u32::try_from(wide).ok());
    }

    #[test]
    fn a_window_stays_in_the_run(total in any::<u32>(), from in any::<u32>(), wanted in any::<u32>()) {
        let read = Window { total, from, wanted }.available();
        prop_assert!(read <= wanted && (read == 0 || u64::from(from).saturating_add(u64::from(read)) <= u64::from(total)));
        prop_assert!(read == wanted || u64::from(from).saturating_add(u64::from(read)) >= u64::from(total));
    }

    #[test]
    fn gathered_vertices_are_the_picked_ones(bytes in proptest::collection::vec(any::<u8>(), 0..64), picks in proptest::collection::vec(0..12u16, 0..8), stride in 1..8usize) {
        let held = bytes.chunks_exact(stride).collect::<Vec<_>>();
        let found = gathered((&bytes, &picks), stride);
        let expected: Option<Vec<&[u8]>> = picks.iter().map(|&pick| held.get(usize::from(pick)).copied()).collect();
        prop_assert_eq!(found, expected.map(|parts| parts.concat()));
    }

    #[test]
    fn a_stride_holds_its_words(stride in any::<u32>()) {
        let words = u64::try_from(words_of(stride)).unwrap_or(u64::MAX);
        prop_assert!(words.saturating_mul(4) <= u64::from(stride) && words.saturating_mul(4).saturating_add(4) > u64::from(stride));
    }
}
