use proptest::prelude::*;

use super::slots::{Gathered, Slot, Slots};
use super::{Branch, Data, Op, Refusal, VERTEX, decode, vertex_count};
use crate::tracking::Executed;

fn instruction(stream: &mut Vec<u8>, opcode: u8, size: u8, records: u16) {
    stream.extend_from_slice(&[opcode, size]);
    stream.extend_from_slice(&records.to_le_bytes());
}

fn halves(stream: &mut Vec<u8>, values: &[u16]) {
    for value in values {
        stream.extend_from_slice(&value.to_le_bytes());
    }
}

/// EXIT まで読む。
fn walk(stream: &[u8]) -> Result<Vec<Op>, Refusal> {
    let mut at = 0;
    let mut ops = Vec::new();
    loop {
        let (op, next) = decode(stream, at)?;
        if op == Op::Exit {
            return Ok(ops);
        }
        ops.push(op);
        at = next;
    }
}

proptest! {
    /// 三角形は、指した順の番号の列になる。
    #[test]
    fn triangles_follow_their_indices(picks in prop::collection::vec([0u16..8, 0u16..8, 0u16..8], 1..6)) {
        let mut stream = Vec::new();
        instruction(&mut stream, 3, 8, u16::try_from(picks.len()).unwrap());
        for [a, b, c] in &picks {
            halves(&mut stream, &[*a, *b, *c, 0x700]);
        }
        instruction(&mut stream, 11, 0, 0);
        let wanted: Vec<u16> = picks.iter().flatten().copied().collect();
        prop_assert_eq!(walk(&stream), Ok(vec![Op::Draw { kind: 4, indices: wanted, partial: false }]));
    }

    /// 指した順の頂点が並び、置いていない番号は断る。
    #[test]
    fn slots_give_back_what_was_put(picks in prop::collection::vec(0u16..6, 1..8), count in 1u8..6) {
        let made: Vec<Slot> = (0..count).map(|index| Slot::Screen([index; VERTEX])).collect();
        let mut slots = Slots::new(6);
        slots.put(0, &made).unwrap();
        let gathered = slots.gathered(&picks);
        if picks.iter().all(|pick| *pick < u16::from(count)) {
            let wanted: Vec<u8> = picks.iter().flat_map(|pick| [u8::try_from(*pick).unwrap(); VERTEX]).collect();
            prop_assert!(matches!(gathered, Ok(Gathered::Screen(bytes)) if bytes == wanted));
        } else {
            prop_assert!(matches!(gathered, Err(Refusal::Vertex)));
        }
    }

    #[test]
    fn a_branch_compares_the_masked_status(mask in any::<u32>(), value in any::<u32>(), negate in any::<bool>(), status in any::<u32>()) {
        let taken = Branch { mask, value, negate, offset: 0 }.taken(status);
        prop_assert_eq!(taken, (status & mask == value) != negate);
    }

    /// どんなバイトの並びでも、命令一つは答えか拒否を返し、次の位置は前へ進む。
    #[test]
    fn any_bytes_end(stream in prop::collection::vec(any::<u8>(), 0..200), at in 0usize..200) {
        if let Ok((_, next)) = decode(&stream, at) {
            prop_assert!(next > at);
        }
    }

    /// EXIT より前で切った並びは、答えにならない。
    #[test]
    fn cut_streams_are_refused(cut in 0usize..24) {
        let mut stream = Vec::new();
        instruction(&mut stream, 9, 16, 1);
        halves(&mut stream, &[2, 0, 0, 0, 1, 0, 0, 0]);
        instruction(&mut stream, 11, 0, 0);
        prop_assert_eq!(walk(&stream[..cut]), Err(Refusal::Truncated));
    }

    /// 範囲は、作った頂点を何回に分けて足しても同じで、中の頂点ならビューポートの外に出ない。
    #[test]
    fn the_extent_does_not_depend_on_the_split(points in prop::collection::vec((0.0f32..16.0, 0.0f32..16.0), 1..8), cut in 0usize..8) {
        let made: Vec<[u32; 2]> = points.iter().map(|(x, y)| [x.to_bits(), y.to_bits()]).collect();
        let (first, second) = made.split_at(cut.min(made.len()));
        let mut split = Executed::default();
        split.add(first);
        split.add(second);
        let mut whole = Executed::default();
        whole.add(&made);
        let area = [0, 0, 16, 16];
        prop_assert_eq!(split.rect(area), whole.rect(area));
        prop_assert!(whole.rect(area).iter().all(|edge| *edge <= 16));
    }
}

/// 実機の端数の頂点 (guest/d3d1exec.golden の fraction)。
#[test]
fn fraction_extent_matches_windows() {
    let mut executed = Executed::default();
    executed.add(&[[3.25f32, 3.75], [9.5, 5.25], [5.0, 11.5]].map(|at| at.map(f32::to_bits)));
    assert_eq!(executed.rect([0, 0, 16, 16]), [2, 3, 11, 13]);
}

/// 実機の、置き直した範囲と変換した頂点の範囲 (guest/d3d1xf.golden の extents)。
#[test]
fn transformed_extent_matches_windows() {
    let area = [0, 0, 16, 16];
    let mut executed = Executed::default();
    executed.set([256, 256, 0, 0]);
    assert_eq!(executed.rect(area), [255, 255, 1, 1]);
    executed.transformed(&[]);
    assert_eq!(executed.rect(area), [254, 254, 2, 2]);
    executed.set([256, 256, 0, 0]);
    let made = [[6.0f32, 6.0], [10.0, 7.0], [7.0, 10.0]].map(|at| at.map(f32::to_bits));
    executed.transformed(&made);
    assert_eq!(executed.rect(area), [4, 4, 12, 12]);
    executed.transformed(&made);
    assert_eq!(executed.rect(area), [3, 3, 13, 13]);
}

proptest! {
    /// 作った頂点の外側の符号は残らず状態の語に足され、全てが中なら「丸ごと外」のビットは消える。
    #[test]
    fn noting_codes_keeps_the_union(codes in prop::collection::vec(0u32..64, 1..6)) {
        let mut executed = Executed::default();
        executed.note(&codes);
        let any = codes.iter().fold(0, |sum, code| sum | code);
        prop_assert_eq!(executed.status() & 0x3f, any);
        executed.note(&[0]);
        prop_assert_eq!(executed.status(), 0x0100_0000 | any);
        executed.set_status(7);
        prop_assert_eq!(executed.status(), 7);
    }

    /// 置き直した範囲の後に頂点を作らずに変換すると、箱は一画素ずつ広がるだけ。作った頂点はビューポートの中に残る。
    #[test]
    fn transforming_grows_the_set_box(left in 2i32..100, size in 0i32..50, again in 1usize..4) {
        let area = [0, 0, 200, 200];
        let mut executed = Executed::default();
        let far = left.saturating_add(size);
        executed.set([left, left, far, far]);
        let before = executed.rect(area);
        for _ in 0..again {
            executed.transformed(&[]);
        }
        let after = executed.rect(area);
        let grown = u32::try_from(again).unwrap();
        prop_assert_eq!(after, [before[0].saturating_sub(grown), before[1].saturating_sub(grown), before[2].saturating_add(grown), before[3].saturating_add(grown)]);
    }

    #[test]
    fn parts_stay_inside(bytes in prop::collection::vec(any::<u8>(), 0..64), [vertex_offset, instruction_offset, instruction_length] in [0..80u32, 0..80u32, 0..80u32], count in 0..70_000u32) {
        let parts = Data { vertex_offset, vertex_count: count, instruction_offset, instruction_length }.parts(&bytes);
        let len = u32::try_from(bytes.len()).unwrap();
        let inside = instruction_offset.wrapping_add(instruction_length) <= len && vertex_offset <= len && count <= 0xffff;
        prop_assert_eq!(parts.is_some(), inside);
        if let Some(parts) = parts {
            prop_assert_eq!(u32::try_from(parts.stream.len()).unwrap(), instruction_length);
            prop_assert_eq!(u32::try_from(parts.source.len()).unwrap(), len.wrapping_sub(vertex_offset));
            prop_assert_eq!(u32::from(parts.count), count);
        }
    }

    #[test]
    fn vertices_are_counted_whole(len in 0..200usize) {
        let count = vertex_count(&vec![0; len]);
        prop_assert_eq!(usize::try_from(count).unwrap(), len / VERTEX);
    }
}
