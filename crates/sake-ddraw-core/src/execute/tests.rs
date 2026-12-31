use proptest::prelude::*;

use super::{Data, Refusal, Step, VERTEX, run, vertex_count};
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

fn vertices(count: u8) -> Vec<u8> {
    (0..count).flat_map(|index| [index; VERTEX]).collect()
}

fn copy_all(stream: &mut Vec<u8>, count: u16) {
    instruction(stream, 9, 16, 1);
    halves(stream, &[2, 0, 0, 0, count, 0, 0, 0]);
}

proptest! {
    /// 三角形は、指した順の頂点を並べた列になる。
    #[test]
    fn triangles_follow_their_indices(picks in prop::collection::vec([0u16..8, 0u16..8, 0u16..8], 1..6)) {
        let source = vertices(8);
        let mut stream = Vec::new();
        copy_all(&mut stream, 8);
        instruction(&mut stream, 3, 8, u16::try_from(picks.len()).unwrap());
        for [a, b, c] in &picks {
            halves(&mut stream, &[*a, *b, *c, 0x700]);
        }
        instruction(&mut stream, 11, 0, 0);
        let done = run(&stream, &source, 8).unwrap();
        let wanted: Vec<u8> = picks.iter().flatten().flat_map(|pick| [u8::try_from(*pick).unwrap(); VERTEX]).collect();
        prop_assert_eq!(done.steps, vec![Step::Draw { kind: 4, offset: 24, bytes: wanted, partial: false }]);
        prop_assert_eq!(done.made.len(), 8);
    }

    /// 頂点を作る命令より前の塗り方は描画の後に回り、後で置き直せば消える。
    #[test]
    fn a_fill_mode_before_the_vertices_waits_for_the_next_execute(early in 1u32..4, late in prop::option::of(1u32..4)) {
        let source = vertices(3);
        let mut stream = Vec::new();
        instruction(&mut stream, 8, 8, 1);
        halves(&mut stream, &[8, 0, u16::try_from(early).unwrap(), 0]);
        copy_all(&mut stream, 3);
        if let Some(late) = late {
            instruction(&mut stream, 8, 8, 1);
            halves(&mut stream, &[8, 0, u16::try_from(late).unwrap(), 0]);
        }
        instruction(&mut stream, 3, 8, 1);
        halves(&mut stream, &[0, 1, 2, 0]);
        instruction(&mut stream, 11, 0, 0);
        let done = run(&stream, &source, 3).unwrap();
        let states: Vec<_> = done.steps.iter().map(|step| match step {
            Step::State(_, value) => Some(*value),
            Step::Draw { .. } => None,
        }).collect();
        match late {
            Some(late) => prop_assert_eq!(states, vec![Some(late), None]),
            None => prop_assert_eq!(states, vec![None, Some(early)]),
        }
    }

    /// どんなバイトの並びでも、答えか拒否を返して止まる。
    #[test]
    fn any_bytes_end(stream in prop::collection::vec(any::<u8>(), 0..200), source in prop::collection::vec(any::<u8>(), 0..200), count in 0u16..6) {
        let _answer = run(&stream, &source, count);
    }

    /// EXIT より前で切った並びは、答えにならない。
    #[test]
    fn cut_streams_are_refused(cut in 0usize..24) {
        let mut stream = Vec::new();
        copy_all(&mut stream, 1);
        instruction(&mut stream, 11, 0, 0);
        prop_assert_eq!(run(&stream[..cut], &vertices(1), 1), Err(Refusal::Truncated));
    }
}

#[test]
fn a_vertex_that_was_not_made_is_refused() {
    let mut stream = Vec::new();
    instruction(&mut stream, 1, 4, 1);
    halves(&mut stream, &[1, 0]);
    instruction(&mut stream, 11, 0, 0);
    assert_eq!(run(&stream, &vertices(1), 1), Err(Refusal::Vertex));
}

proptest! {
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

proptest! {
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
