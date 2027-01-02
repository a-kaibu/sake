use sake_ordered::BTreeMap;

use super::{Action, Coverage, Group, Role, Saving, Slot, dropped};
use crate::effect::apply::calls::{Call, Constants};
use crate::effect::operation::script::Item;

fn floats(vertex: bool, start: u32, registers: u32) -> Call {
    let words = registers.saturating_mul(4);
    Call::Constant { vertex, start, values: Constants::Float(vec![1; sake_num::host_len(words)]) }
}

fn ints(start: u32) -> Call {
    Call::Constant { vertex: false, start, values: Constants::Int(vec![1; 4]) }
}

/// 組の中身の定数の (置き場の番号, 本数)。
fn covered(coverage: &Coverage, group: Group) -> Vec<(usize, usize)> {
    let calls = coverage.record(group, &[]);
    let counted = calls.iter().filter_map(|call| {
        let Call::Constant { values, .. } = call else { return None };
        Some(match values {
            Constants::Float(words) => (0, words.len() / 4),
            Constants::Int(words) => (1, words.len() / 4),
            Constants::Bool(words) => (2, words.len()),
        })
    });
    counted.collect()
}

#[test]
fn states_are_covered_from_the_start_and_shaders_when_they_write() {
    let mut coverage = Coverage::default();
    coverage.state(&[floats(true, 8, 1), Call::Sampler(3, 6, 2)]);
    assert_eq!(covered(&coverage, Group::Vertex), [(0, 9)]);
    assert_eq!(covered(&coverage, Group::Pixel), []);
    assert_eq!(coverage.record(Group::PixelSamplers, &[]).len(), 4 * 13);
    // c0 だけを書くシェーダーは、画素の範囲を広げない。
    assert_eq!(coverage.grow(&[floats(false, 0, 1)]), []);
    assert_eq!(covered(&coverage, Group::Pixel), []);
    // 整数を書くと広がり、c0 も覚える。
    assert_eq!(coverage.grow(&[floats(false, 0, 1), ints(0)]), [Group::Pixel]);
    assert_eq!(covered(&coverage, Group::Pixel), [(0, 1), (1, 1)]);
    assert_eq!(coverage.grow(&[floats(false, 6, 1), Call::Texture(257, 0)]), [Group::Pixel, Group::VertexSamplers]);
    assert_eq!(covered(&coverage, Group::Pixel), [(0, 7), (1, 1)]);
    assert_eq!(coverage.grow(&[floats(false, 6, 1), Call::Texture(2, 0)]), []);
}

fn kept(technique: u32, group: Group) -> Slot {
    Slot { technique, group, role: Role::Kept }
}

fn actions(items: &[Item]) -> Vec<(Group, Action)> {
    items.iter().filter_map(|item| if let Item::Block(slot, action) = item { Some((slot.group, *action)) } else { None }).collect()
}

#[test]
fn begin_captures_and_end_applies_in_the_measured_order() {
    let coverage = Coverage::default();
    let blocks = BTreeMap::new();
    let groups = [Group::Vertex, Group::Pixel, Group::VertexSamplers, Group::PixelSamplers, Group::Rest];
    for (flags, wanted) in [(0, &groups[..]), (2, &groups[2..]), (4, &[Group::Vertex, Group::Pixel, Group::Rest][..]), (6, &groups[4..]), (1, &[][..])] {
        let saving = Saving { technique: 0, flags, coverage: &coverage, rest: &[] };
        // 作った組の一時のブロックを除くと、覚える順は組の順。
        let (items, nested) = saving.begin(&blocks, (&coverage, &[]));
        assert!(!nested);
        let begun: Vec<Group> = actions(&items).into_iter().filter(|(_, action)| *action == Action::Capture).map(|(group, _)| group).collect();
        assert_eq!(begun.get(begun.len().saturating_sub(wanted.len())..), Some(wanted), "{flags}");
        // シェーダーとサンプラーの組は、二つ作って初めのものを適用して返す。
        let released = actions(&items).into_iter().filter(|(_, action)| *action == Action::Release).count();
        assert_eq!(released, [4, 2, 4, 2].get(sake_num::host_len(flags / 2)).copied().filter(|_| flags != 1).unwrap_or(0), "{flags}");
        // End は Begin の作ったブロックを戻し、返して無くなったブロックは戻さない。
        let recorded: BTreeMap<Slot, u32> = items.iter().filter_map(|item| if let Item::EndRecord(slot) = item { Some((*slot, 7)) } else { None }).collect();
        let mut ended: Vec<Group> = actions(&saving.end(&recorded)).into_iter().map(|(group, _)| group).collect();
        ended.reverse();
        assert_eq!(ended, wanted, "{flags}");
        assert_eq!(saving.end(&blocks), [], "{flags}");
        // BeginPass は無い組だけを作り、残りの組は作らない。
        let kept: BTreeMap<Slot, u32> = saving.keep(&blocks).iter().filter_map(|item| if let Item::EndRecord(slot) = item { Some((*slot, 7)) } else { None }).collect();
        assert!(kept.keys().all(|slot| slot.group != Group::Rest), "{flags}");
        assert_eq!(saving.keep(&recorded), [], "{flags}");
    }
}

#[test]
fn a_grown_block_keeps_the_old_values() {
    let coverage = Coverage::default();
    let blocks: BTreeMap<Slot, u32> = std::iter::once((Slot { technique: 1, group: Group::Pixel, role: Role::Old }, 7)).collect();
    let saving = Saving { technique: 1, flags: 0, coverage: &coverage, rest: &[] };
    let items = saving.grow(&[Group::Pixel]);
    assert!(items.contains(&Item::Retire(kept(1, Group::Pixel))));
    let wanted = [Action::Capture, Action::Apply, Action::Capture, Action::Apply, Action::Release, Action::Release];
    assert_eq!(actions(&items).into_iter().map(|(_, action)| action).collect::<Vec<_>>(), wanted);
    assert_eq!(actions(&dropped(&blocks).state), [(Group::Pixel, Action::Release)]);
}

proptest::proptest! {
    #[test]
    fn coverage_never_shrinks_and_reaches_every_write(writes in proptest::collection::vec((proptest::bool::ANY, 0_u32..200, 1_u32..5), 1..12)) {
        let mut coverage = Coverage::default();
        for (vertex, start, count) in writes {
            coverage.grow(&[floats(vertex, start, count)]);
            let group = if vertex { Group::Vertex } else { Group::Pixel };
            let held = covered(&coverage, group).first().map_or(1, |&(_, registers)| registers);
            proptest::prop_assert!(held >= sake_num::host_len(start.saturating_add(count)).max(1));
        }
    }
}
