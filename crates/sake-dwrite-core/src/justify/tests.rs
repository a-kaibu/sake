//! 両端揃えの分け方の試験。期待する値は Windows 実機 (guest/dwjustcl.golden・dwjustset.golden) の出力から写した。

use sake_kernel32_core::codepage::CodePage;
use super::{Edges, Seat, Stretch, justified, stretch_of};
use crate::shaping::Spread;
use proptest::prelude::*;

/// guest/dwjustcl.golden の、広げた行と縮めた行の幅とずらし。
#[test]
fn leftovers_are_split_by_the_measured_rules() {
    let shown = |stretches: &[Stretch], slack: f32| {
        let seats: Vec<Seat> = stretches.iter().map(|stretch| Seat { stretch: *stretch, size: 16.0 }).collect();
        justified(&seats, slack).iter().map(|edges| (edges.before, edges.after)).collect::<Vec<_>>()
    };
    let (space, block, other, wide) = (Stretch::Space, Stretch::Block, Stretch::Discrete, Stretch::Wide);
    assert_eq!(shown(&[other, other, space, other, other], 21.0), [(0.0, 2.0), (2.0, 2.0), (0.0, 9.0), (2.0, 2.0), (2.0, 0.0)]);
    assert_eq!(shown(&[block, other], 21.0), [(0.0, 19.0), (2.0, 0.0)]);
    assert_eq!(shown(&[other, block, block], 21.0), [(0.0, 2.0), (6.333_333, 6.333_333), (6.333_333, 0.0)]);
    assert_eq!(shown(&[block, wide, other], 14.75), [(0.0, 12.75), (0.0, 0.0), (2.0, 0.0)]);
    assert_eq!(shown(&[other, wide, space, other], -100.0), [(0.0, -0.5), (0.0, -4.0), (0.0, -4.0), (-0.5, 0.0)]);
    let kana = shown(&[block, block, other], 5.0);
    assert_eq!(kana.iter().map(|(before, _)| before.to_bits()).collect::<Vec<_>>(), [0, 0x3FD5_5555, 0x3480_0000]);
    assert_eq!(shown(&[], 5.0), []);
    assert_eq!(shown(&[space], 5.0), [(0.0, 0.0)]);
}

/// guest/dwjustset.golden の、組の初めと終わりの文字の広がり方。
#[test]
fn every_character_has_its_measured_stretch() {
    let shown = [0x20, 0xA0, 0x3042, 0x4E00, 0x21, 0x7E, 0x3000, 0x7F, 0x305, 0x9, 0xA, 0x301, 0x205F, 0x10_FFFF].map(|point| stretch_of(CodePage::Western, point));
    let [space, block, other, wide, fixed] = [Stretch::Space, Stretch::Block, Stretch::Discrete, Stretch::Wide, Stretch::Fixed].map(Some);
    assert_eq!(shown, [space, space, block, block, other, other, wide, fixed, fixed, None, None, None, None, None]);
    assert_eq!(stretch_of(CodePage::Western, u32::MAX), None);
    assert_eq!([CodePage::Western, CodePage::Japanese].map(|page| stretch_of(page, 0x17D3)), [None, block]);
}

fn seat() -> impl Strategy<Value = Seat> {
    let stretches = [Stretch::Space, Stretch::Block, Stretch::Discrete, Stretch::Wide, Stretch::Fixed];
    (proptest::sample::select(stretches.to_vec()), 1_u8..100).prop_map(|(stretch, size)| Seat { stretch, size: f32::from(size) })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_edges_stay_inside_the_line(seats in proptest::collection::vec(seat(), 0..12), slack in -200_i16..200) {
        let slack = f32::from(slack);
        let edges = justified(&seats, slack);
        prop_assert_eq!(edges.len(), seats.len());
        prop_assert_eq!(edges.first().map_or(0.0, |first| first.before), 0.0);
        prop_assert_eq!(edges.last().map_or(0.0, |last| last.after), 0.0);
        let total: f32 = edges.iter().map(|edge| edge.before + edge.after).sum();
        prop_assert!(total.abs() <= slack.abs() + 0.01);
        // 丸めの残りの大きさ (guest/dwjustcl.golden の 0x34800000) を超えて逆向きには足さない。
        prop_assert!(edges.iter().all(|edge| edge.before * slack.signum() >= -0.001 && edge.after * slack.signum() >= -0.001));
    }

    #[test]
    fn the_printable_ascii_stretches_the_same_on_both_machines(point in 0x20_u32..0x7F) {
        let [western, japanese] = [CodePage::Western, CodePage::Japanese].map(|page| stretch_of(page, point));
        prop_assert!(western.is_some());
        prop_assert_eq!(western, japanese);
    }

    #[test]
    fn edges_widen_the_cluster_and_shift_its_glyphs(before in 0_u16..100, after in 0_u16..100, width in 0_u16..100, shift in 0_u16..100) {
        let made = Edges { before: f32::from(before), after: f32::from(after) }.onto(Spread { width: f32::from(width), shift: f32::from(shift) });
        prop_assert_eq!(made.width.to_bits(), f32::from(before.strict_add(after).strict_add(width)).to_bits());
        prop_assert_eq!(made.shift.to_bits(), f32::from(before.strict_add(shift)).to_bits());
    }
}
