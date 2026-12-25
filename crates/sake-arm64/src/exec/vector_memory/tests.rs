use super::*;
use alloc::vec;
use alloc::vec::Vec;
use proptest::prelude::*;

/// 解読が作る形の構造体の対応。
fn layouts() -> impl Strategy<Value = Layout> {
    let lane = proptest::sample::select(vec![Lane::B, Lane::H, Lane::S, Lane::D]);
    let shape = (lane.clone(), any::<bool>()).prop_map(|(lane, whole)| {
        let count = 128_u32.checked_div(lane.bits()).unwrap_or(0);
        Shape { lane, count: if whole { count } else { count.strict_div(2) } }
    });
    let shaped = shape.prop_filter("要素が無い", |shape| shape.count > 0);
    prop_oneof![
        (shaped.clone(), prop_oneof![(1_u32..=4).prop_map(|groups| (groups, 1)), (2_u32..=4).prop_map(|members| (1, members))]).prop_map(|(shape, (groups, members))| Layout::Whole { shape, groups, members }),
        (lane, any::<u32>(), 1_u32..=4).prop_map(|(lane, index, members)| Layout::One { lane, index: index.checked_rem(128_u32.strict_div(lane.bits())).unwrap_or(0), members }),
        (shaped, 1_u32..=4).prop_map(|(shape, members)| Layout::Replicate { shape, members }),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 対応は、メモリの順に一つずつ数えた (レジスタ, 要素) の並びになる。
    #[test]
    fn memory_elements_go_to_registers_in_order(layout in layouts()) {
        let found: Vec<(u32, u32, u32)> = places(layout).map(|place| (place.at, place.register, place.index)).collect();
        let mut expected = Vec::new();
        let (lane, targets): (Lane, Vec<(u32, u32)>) = match layout {
            Layout::Whole { shape, groups, members } => {
                let mut targets = Vec::new();
                for group in 0..groups {
                    for index in 0..shape.count {
                        targets.extend((0..members).map(|member| (group.strict_add(member), index)));
                    }
                }
                (shape.lane, targets)
            }
            Layout::One { lane, index, members } => (lane, (0..members).map(|member| (member, index)).collect()),
            Layout::Replicate { shape, members } => (shape.lane, (0..members).map(|member| (member, 0)).collect()),
        };
        for (at, (register, index)) in (0..).zip(targets) {
            expected.push((at, register, index));
        }
        prop_assert_eq!(u32::try_from(expected.len()).unwrap().strict_mul(lane.bits().strict_div(8)), layout.bytes());
        prop_assert_eq!(found, expected);
    }

    /// 読んで並べた値を書き戻すと元のバイトになる。写す形は、各レジスタの全ての要素が同じ値になる。
    #[test]
    fn structures_read_back_as_they_were_written(layout in layouts(), source in proptest::collection::vec(any::<u8>(), MOST), vectors in proptest::collection::vec(any::<u128>(), 32), rt in 0_u8..32) {
        let mut cpu = Cpu::new(0);
        for (number, value) in (0..32).zip(vectors) {
            cpu.set_vector(Vreg::new(number), value);
        }
        let rt = Vreg::new(rt);
        let used = small(layout.bytes());
        let mut loaded = [0; MOST];
        loaded[..used].copy_from_slice(&source[..used]);
        let loaded = Bytes(loaded);
        read(&mut cpu, layout, rt, &loaded);
        match layout {
            Layout::Whole { .. } | Layout::One { .. } => prop_assert_eq!(&gather(&cpu, layout, rt).0[..used], &loaded.0[..used]),
            Layout::Replicate { shape, members } => {
                for register in 0..members {
                    let element = loaded.element(register, shape.lane);
                    for index in 0..shape.count {
                        prop_assert_eq!(get(cpu.vector(rt.after(register)), shape.lane, index), element);
                    }
                }
            }
        }
    }
}
