use sake_winapi::args::ComObject;
use proptest::prelude::*;

use super::operation::Kept;
use super::operation::manager::{Opening, concluded};
use super::lookup::{Child, Item, PassAt};
use super::operation::script::{self, Item as Called};
use super::parse::{self, Refusal, TAG};
use super::{Compiled, Effect, Effects, Parameter, Pass, Table, Technique, image};

fn named(name: &[u8], children: Vec<u32>, elements: u32) -> Parameter {
    Parameter { name: name.to_vec(), semantic: name.to_ascii_uppercase(), children, elements, ..Parameter::default() }
}

/// `a` (構造体で欄 `b` を持つ)、`list` (要素二つの配列)、注釈 `n` を持つ `c`、テクニック `t`。
fn sample() -> Table {
    let mut c = named(b"c", Vec::new(), 0);
    c.annotations = vec![5];
    let parameters = vec![named(b"a", vec![1], 0), named(b"b", Vec::new(), 0), named(b"list", vec![3, 4], 2), named(b"list", Vec::new(), 0), named(b"list", Vec::new(), 0), named(b"n", Vec::new(), 0), c];
    let passes = vec![Pass { name: b"p0".to_vec(), annotations: vec![5], ..Pass::default() }, Pass::default()];
    let techniques = vec![Technique { name: b"t".to_vec(), annotations: Vec::new(), passes }, Technique::default()];
    Table { values: Vec::new(), texts: Vec::new(), bound: Vec::new(), creation: vec![0, 1], parameters, top: vec![0, 2, 6], techniques, shaders: vec![Compiled { vertex: true, code: vec![1, 2, 3] }, Compiled { vertex: false, code: vec![4; 8] }] }
}

#[test]
fn paths_reach_fields_and_annotations() {
    let table = sample();
    assert_eq!(table.by_name(None, b"a.b"), Some(1));
    assert_eq!(table.by_name(Some(0), b"b"), Some(1));
    assert_eq!(table.by_name(None, b"list[1]"), Some(4));
    assert_eq!(table.by_name(None, b"list[2]"), None);
    assert_eq!(table.by_name(None, b"c@n"), Some(5));
    assert_eq!(table.by_name(None, b""), None);
    assert_eq!(table.by_name(None, b"C"), None);
    assert_eq!(table.by_semantic(None, b"A"), Some(0));
    assert_eq!(table.by_semantic(None, b"a"), None);
    assert_eq!((table.element(Child { of: 2, at: 0 }), table.element(Child { of: 0, at: 0 }), table.member(Child { of: 0, at: 0 }), table.is_array(2)), (Some(3), None, Some(1), true));
    assert_eq!(table.technique_by_name(b"t"), Some(0));
    assert_eq!(table.pass_by_name(0, b"p0"), Some(0));
    assert_eq!(table.annotation(Item::Pass(PassAt { technique: 0, pass: 0 }), 0), Some(5));
    assert_eq!(table.annotation_by_name(Item::Parameter(6), b"n"), Some(5));
}

#[test]
fn numbers_come_back() {
    let table = sample();
    let count = table.items().unwrap_or_default();
    assert_eq!(count, 11);
    for number in 0..count {
        assert_eq!(table.item(number).and_then(|item| table.number(item)), Some(number));
    }
    assert_eq!(table.item(count), None);
}

#[test]
fn strings_are_where_the_offsets_say() {
    let table = sample();
    let Some((block, offsets)) = image::build(&table) else { return assert!(table.parameters.is_empty()) };
    for (parameter, [name, _]) in table.parameters.iter().zip(&offsets.parameters) {
        let at = name.map(|at| block.get(sake_num::host_len(at)..).and_then(|rest| rest.split(|byte| *byte == 0).next()));
        assert_eq!(at.flatten(), Some(&parameter.name[..]));
    }
    for (code, offset) in table.shaders.iter().zip(&offsets.shaders) {
        assert_eq!(offset % 4, 0);
        assert!(block.get(sake_num::host_len(*offset)..).is_some_and(|rest| rest.starts_with(&code.code)));
    }
}

proptest! {
    #[test]
    fn lookups_agree_with_the_table(name in "[abclistt.@\\[\\]0-2]{0,8}", index in 0_u32..10) {
        let table = sample();
        let text = name.as_bytes();
        if let Some(found) = table.by_name(None, text) {
            prop_assert!(sake_num::host_len(found) < table.parameters.len());
        }
        if let Some(found) = table.by_semantic(None, text) {
            prop_assert_eq!(&table.parameters[sake_num::host_len(found)].semantic[..], text);
        }
        if let Some(found) = table.technique_by_name(text) {
            prop_assert_eq!(&table.techniques[sake_num::host_len(found)].name[..], text);
        }
        prop_assert!(table.pass_by_name(index, text).is_none_or(|pass| index == 0 && pass < 2));
        prop_assert_eq!(table.is_array(index), index == 2);
        let effect = Effect { image: image::build(&table).map_or_else(image::Offsets::default, |(_, offsets)| offsets), table, ..Effect::default() };
        prop_assert_eq!(effect.parameter_desc(index).is_some(), index < 7);
    }

    #[test]
    fn a_pass_answers_the_first_failure(results in proptest::collection::vec(any::<u32>(), 0..6), answer: u32) {
        let opening = results.iter().fold(Opening::Accepted, |opening, result| opening.answered(*result));
        let first = results.iter().copied().find(|result| result.cast_signed() < 0);
        let mut effects = Effects::default();
        let mut effect = Effect::default();
        effect.run.open(opening);
        effects.each.insert(1, effect);
        prop_assert_eq!(concluded(&mut effects, ComObject(1), answer), first.unwrap_or(answer));
        prop_assert_eq!(concluded(&mut effects, ComObject(1), answer), answer);
        prop_assert_eq!(Opening::Closed.answered(answer), Opening::Closed);
    }

    #[test]
    fn only_a_string_copy_is_taken_from_the_script(text in proptest::collection::vec(1_u8..=255, 0..8), at in 0_u32..16) {
        let mut effects = Effects::default();
        let effect = Effect { script: vec![Called::Keep { on: None, at, text: text.clone() }, Called::AddRef], ..Effect::default() };
        effects.each.insert(1, effect);
        prop_assert!(script::copy(&mut effects, 1).is_none());
        prop_assert!(effects.each.get_mut(&1).and_then(|effect| effect.script.pop()) == Some(Called::AddRef));
        prop_assert_eq!(script::copy(&mut effects, 1).map(|copied| (copied.at, copied.text)), Some((at, text)));
        prop_assert!(script::copy(&mut effects, 1).is_none());
    }

    #[test]
    fn the_script_makes_and_drops_each_shader_once(count in 0_usize..20) {
        let made = script::created(&(0..u32::try_from(count).unwrap()).collect::<Vec<_>>()).unwrap_or_default();
        let dropped = script::released(count, &[], script::Around::default()).unwrap_or_default();
        for index in 0..u32::try_from(count).unwrap_or_default() {
            prop_assert_eq!(made.iter().filter(|item| **item == Called::Create(index)).count(), 1);
            prop_assert_eq!(dropped.iter().filter(|item| **item == Called::Drop(index)).count(), 1);
        }
        let releases = |items: &[Called]| items.iter().filter(|item| **item == Called::Release).count();
        // 装置の参照は、作るときの AddRef と読み戻しの GetDevice の分を、Release が釣り合わせる。
        prop_assert_eq!(releases(&made), count);
        prop_assert_eq!(releases(&dropped), 1);
    }

    #[test]
    fn any_bytes_parse_without_panic(body in prop::collection::vec(any::<u8>(), 0..400), words in prop::collection::vec(0_u32..40, 0..80)) {
        for tail in [body, words.iter().flat_map(|word| word.to_le_bytes()).collect()] {
            let mut data = TAG.to_le_bytes().to_vec();
            data.extend_from_slice(&tail);
            prop_assert!(parse::parse(&data) != Err(Refusal::Source));
        }
        prop_assert_eq!(parse::parse(b"float a;"), Err(Refusal::Source));
    }
}

proptest! {
    #[test]
    fn a_new_copy_hands_back_the_old_one(first in 1_u32.., second in 1_u32..) {
        let mut effect = super::Effect { values: super::written::Values::new(vec![0; 2]), ..super::Effect::default() };
        prop_assert_eq!(effect.keep_copy(Kept { at: 1, address: first }), None);
        prop_assert_eq!(effect.keep_copy(Kept { at: 1, address: second }), Some(first));
        prop_assert_eq!(effect.values.all(), [0, second]);
    }
}
