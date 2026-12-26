//! 頂点の並びの性質。要素を一つずつ詰めて並べた頂点と、写した位置を比べる。

use super::{Arguments, Element, Indirect, Instance, Instances, Numbered, Place, matched};
use crate::draw::MOST_VERTICES;
use crate::describe::{Refused, Unmeasured};
use crate::dxbc::Input;
use proptest::collection::vec;
use proptest::prelude::{ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, proptest};
use sake_ordered::BTreeMap;

/// 前の要素の後ろに続ける位置。
const APPEND: u32 = u32::MAX;
/// 頂点バッファの形とバイト数: R32G32B32A32、R32G32B32、R16G16B16A16、R32G32、R8G8B8A8、R16G16、R32、R8G8、R16、R8。
const FORMATS: [(u32, u32); 10] = [(2, 16), (6, 12), (10, 8), (16, 8), (28, 4), (34, 4), (41, 4), (49, 2), (54, 2), (61, 1)];

/// 並びの要素の一つ。
#[derive(Clone, Debug)]
struct Row {
    /// 形の表の番号。
    format: usize,
    /// 口。口ごとに進み方が決まる。
    slot: u32,
    /// 位置を自分で書くか。
    placed: bool,
    /// 自分で書く位置の前の隙間 (境の数)。
    gap: u32,
    /// シェーダが読むか。
    read: bool,
}

fn rows() -> impl Strategy<Value = Vec<Row>> {
    vec((0..FORMATS.len(), 0u32..3, any::<bool>(), 0u32..5, any::<bool>()).prop_map(|(format, slot, placed, gap, read)| Row { format, slot, placed, gap, read }), 0..10)
}

/// `at` 番の要素の、意味の名前。二つずつ同じ名前で、番号だけが違う。
fn name(at: usize) -> Vec<u8> {
    format!("Attr{}", at >> 1).into_bytes()
}

/// 要素の並びと、シェーダの入力と、詰めて並べた位置。
fn build(rows: &[Row]) -> (Vec<Element>, Vec<Input>, Vec<Place>) {
    let (mut elements, mut inputs, mut places) = (Vec::new(), Vec::new(), Vec::new());
    let mut ends = BTreeMap::from([(0u32, 0u32), (1, 0), (2, 0)]);
    for (at, row) in rows.iter().enumerate() {
        let (format, size) = FORMATS[row.format];
        let end = ends.get_mut(&row.slot).expect("三つの口");
        // 4 と大きさの小さい方の境まで、1 バイトずつ進める。
        let mut offset = *end;
        while !offset.is_multiple_of(size.min(4)) {
            offset = offset.saturating_add(1);
        }
        if row.placed {
            offset = offset.saturating_add(row.gap.saturating_mul(size.min(4)));
        }
        *end = offset.saturating_add(size);
        let (class, rate) = if row.slot == 2 { (1, 3) } else { (0, 0) };
        let index = u32::try_from(at & 1).expect("0 か 1");
        elements.push(Element { name: name(at), index, format, slot: row.slot, offset: if row.placed { offset } else { APPEND }, class, rate });
        if row.read {
            let register = inputs.len();
            inputs.push(Input { name: name(at).to_ascii_uppercase(), index, system: 0, register });
            places.push(Place { register, format, slot: row.slot, offset, class, rate });
        }
    }
    (elements, inputs, places)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 読む要素だけが、詰めて並べた位置で写る。名前の大文字と小文字は区別しない。
    #[test]
    fn places_match_a_packed_vertex(rows in rows()) {
        let (elements, inputs, expected) = build(&rows);
        prop_assert_eq!(matched(&inputs, &elements), Ok(expected.clone()));
        // 決まった位置を自分で書いても、同じ並びになる。
        let full: Vec<Input> = elements.iter().zip(0usize..).map(|(element, register)| Input { name: element.name.clone(), index: element.index, system: 0, register }).collect();
        let all = matched(&full, &elements).expect("全ての要素を読む");
        let written: Vec<Element> = elements.iter().zip(&all).map(|(element, place)| Element { offset: place.offset, ..element.clone() }).collect();
        prop_assert_eq!(matched(&inputs, &written), Ok(expected));
    }

    /// 装置の数える番号は要素を要らず、位置の入力と要素の無い入力は拒む。
    #[test]
    fn every_vertex_input_needs_an_element(rows in rows(), system in 0u32..12) {
        let (elements, mut inputs, expected) = build(&rows);
        inputs.push(Input { name: b"Nowhere".to_vec(), index: 0, system, register: 31 });
        let answer = matched(&inputs, &elements);
        match system {
            6..=8 => {
                prop_assert_eq!(answer, Ok(expected.clone()));
                // 要素と同じ名前でも、装置の数える番号には写さない。
                for element in &elements {
                    inputs.push(Input { name: element.name.clone(), index: element.index, system, register: 30 });
                }
                prop_assert_eq!(matched(&inputs, &elements), Ok(expected));
            }
            0 | 1 => prop_assert_eq!(answer, Err(Refused::Bad)),
            _ => prop_assert_eq!(answer, Err(Refused::Unmeasured(Unmeasured::LayoutElements))),
        }
    }

    /// 一つの要素を壊すと、読まない要素でも並びの全体を拒む。
    #[test]
    fn one_broken_element_breaks_the_layout(rows in rows(), at in any::<proptest::sample::Index>(), kind in 0usize..5) {
        let (mut elements, inputs, _) = build(&rows);
        if elements.is_empty() {
            return Ok(());
        }
        let at = at.index(elements.len());
        let element = &mut elements[at];
        match kind {
            // 圧縮した形 (BC1) は頂点バッファから読めない。
            0 => element.format = 71,
            1 => element.slot = 32,
            // 大きさが 2 以上なら奇数の位置は境から外れる。
            2 => (element.format, element.offset) = (41, 6),
            3 => (element.class, element.rate) = (0, 1),
            _ => element.class = 2,
        }
        prop_assert_eq!(matched(&inputs, &elements), Err(Refused::Bad));
    }

    /// 同じ口に頂点ごとと実体ごとの要素を混ぜると拒み、同じ意味の二つと、進み方だけの違いは測っていない。
    #[test]
    fn neighbours_must_agree(rows in rows(), extra in 0usize..3) {
        let (mut elements, inputs, _) = build(&rows);
        let Some(first) = elements.iter().find(|element| element.slot == 2).cloned() else {
            return Ok(());
        };
        let other = Element { name: b"Other".to_vec(), offset: APPEND, ..first.clone() };
        let (element, expected) = match extra {
            0 => (Element { class: 0, rate: 0, ..other }, Refused::Bad),
            1 => (Element { rate: 4, ..other }, Refused::Unmeasured(Unmeasured::LayoutElements)),
            _ => (Element { name: first.name.to_ascii_lowercase(), slot: 5, ..other }, Refused::Unmeasured(Unmeasured::LayoutElements)),
        };
        elements.push(element);
        let answer = matched(&inputs, &elements);
        prop_assert!(answer == Err(expected), "{:?}", answer);
    }
}

proptest! {
    #[test]
    fn records_advance_every_rate_instances(rate in 0u32..5, first in any::<u32>(), number in 0u32..100) {
        let place = Place { register: 0, format: 2, slot: 0, offset: 0, class: 1, rate };
        prop_assert!(place.per_instance());
        let vertex = Place { class: 0, ..place };
        prop_assert!(!vertex.per_instance());
        let record = place.record(Instance { first, number });
        let next = place.record(Instance { first, number: number.wrapping_add(1) });
        prop_assert_eq!(place.record(Instance { first, number: 0 }), first);
        // 同じ記録を rate 個のインスタンスが続けて使い、次は一つ先。進み方 0 は初めの記録のまま。
        if rate == 0 {
            prop_assert_eq!(record, first);
        } else {
            let turns = number.wrapping_add(1).checked_rem(rate) == Some(0);
            prop_assert_eq!(next.wrapping_sub(record), u32::from(turns));
        }
    }

    #[test]
    fn indirect_arguments_follow_the_layout(listed in any::<bool>(), words in any::<[u32; 5]>(), short in 0usize..16) {
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        let [count, instances, start, fourth, fifth] = words;
        let (base, first) = if listed { (fourth, fifth) } else { (0, fourth) };
        prop_assert_eq!(Indirect::read(listed, &bytes), Some(Indirect { count, instances: Instances { count: instances, first }, start, base }));
        prop_assert_eq!(Indirect::read(listed, &bytes[..short]), None);
    }

    #[test]
    fn a_draw_fits_when_all_its_instances_do(count in any::<u32>(), instances in 0u32..100_000) {
        let drawn = Instances { count: instances, first: 0 };
        prop_assert_eq!(drawn.fits(count), u64::from(count).wrapping_mul(u64::from(instances)) <= u64::from(MOST_VERTICES));
    }

    #[test]
    fn vertex_numbers_leave_out_the_uncounted_part(first in any::<u32>(), uncounted in any::<u32>(), at in any::<u32>()) {
        let base = Numbered { first, uncounted }.base();
        // 列の番号 at の頂点の、足した後の番号から数えない分を引いた値。
        prop_assert_eq!(base.wrapping_add(at), at.wrapping_add(first).wrapping_sub(uncounted));
    }

    #[test]
    fn indirect_arguments_are_read_from_marked_aligned_places(misc in any::<u32>(), offset in 0u32..64, listed in any::<bool>()) {
        let len = Arguments { misc, offset, listed }.read_len();
        let marked = misc & 0x10 != 0 && offset % 4 == 0;
        prop_assert_eq!(len, marked.then_some(if listed { 20 } else { 16 }));
    }
}
