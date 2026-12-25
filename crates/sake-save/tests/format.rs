//! 保存の並べ方と、版をまたぐ約束。

use std::collections::VecDeque;
use std::rc::Rc;

use proptest::prelude::*;
use sake_ordered::{BTreeMap, BTreeSet};
use sake_save::shape::{Shape, Shapes};
use sake_save::{Input, LoadError, Save, Writer, read, read_with, write};

/// 今の版の状態。前の版は [`Older`]。
#[derive(Save, Clone, Debug, PartialEq)]
#[save(retired(3))]
struct State {
    #[save(1)]
    id: u32,
    #[save(4, absent = vec![7])]
    added: Vec<u16>,
    #[save(2)]
    step: Step,
    #[save(skip = 0)]
    counted: u32,
}

/// 前の版の状態。
#[derive(Save, Clone, Debug, PartialEq)]
struct Older {
    #[save(1)]
    id: u16,
    #[save(2)]
    step: Step,
    #[save(3)]
    gone: String,
}

#[derive(Save, Clone, Debug, PartialEq)]
enum Step {
    #[save(1)]
    Idle,
    #[save(2)]
    Sent(#[save(1)] Hwnd, #[save(2)] i32),
    #[save(3)]
    Nested {
        #[save(1)]
        inner: Option<Box<Step>>,
    },
}

/// [`Step`] に種類を足した後の版。
#[derive(Save, Debug, PartialEq)]
enum Later {
    #[save(4)]
    Added,
}

#[derive(Save, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[save(transparent)]
struct Hwnd(u32);

/// 偶数だけの値。
#[derive(Save, Debug, PartialEq)]
#[save(through = u32)]
struct Even(u32);

impl From<&Even> for u32 {
    fn from(even: &Even) -> u32 {
        even.0
    }
}

impl TryFrom<u32> for Even {
    type Error = u32;

    fn try_from(value: u32) -> Result<Even, u32> {
        if value.is_multiple_of(2) { Ok(Even(value)) } else { Err(value) }
    }
}

/// 始まりが終わりを越えない範囲。
#[derive(Save, Debug, PartialEq)]
#[save(valid = |range: &Range| range.start <= range.end)]
struct Range {
    #[save(1)]
    start: u32,
    #[save(2)]
    end: u32,
}

/// 0 でない値。
#[derive(Save, Debug, PartialEq)]
#[save(transparent, valid = |some: &Nonzero| some.0 != 0)]
struct Nonzero(u32);

#[test]
fn values_that_break_the_promise_of_their_type_are_refused() {
    let kept = Range { start: 1, end: 1 };
    assert_eq!(read(&write(&kept)), Ok(kept));
    assert_eq!(read::<Range>(&write(&Range { start: 2, end: 1 })), Err(LoadError::Malformed));
    assert_eq!(read(&write(&Nonzero(3))), Ok(Nonzero(3)));
    assert_eq!(read::<Nonzero>(&write(&0u32)), Err(LoadError::Malformed));
}

/// 欄の値の型が引数の型。
#[derive(Save, Clone, Copy, Debug, PartialEq)]
struct Point<T> {
    #[save(1)]
    x: T,
    #[save(2)]
    y: T,
}

fn older() -> Older {
    Older { id: 300, step: Step::Sent(Hwnd(0x10002), -2), gone: "x".to_owned() }
}

#[test]
fn the_layout_never_changes() {
    // 先頭の印と版、1 番の欄 (300)、2 番の欄 (種類 2: 1 番の欄 0x10002、2 番の欄 -2)、3 番の欄 "x"。
    let bytes = [b's', b'a', b'k', b'e', 1, 1, 2, 0xac, 0x02, 2, 10, 2, 8, 1, 3, 0x82, 0x80, 0x04, 2, 1, 3, 3, 1, b'x'];
    assert_eq!(write(&older()), bytes);
    assert_eq!(read(&bytes), Ok(older()));
}

#[test]
fn a_later_version_opens_an_older_save() {
    let state = State { id: 300, added: vec![7], step: Step::Sent(Hwnd(0x10002), -2), counted: 0 };
    assert_eq!(read(&write(&older())), Ok(state));
}

#[test]
fn an_older_version_names_a_later_save() {
    let state = State { id: 1, added: Vec::new(), step: Step::Idle, counted: 5 };
    assert_eq!(read::<Older>(&write(&state)), Err(LoadError::Newer), "知らない欄");
    assert_eq!(read::<Step>(&write(&Later::Added)), Err(LoadError::Newer), "知らない種類");
    assert_eq!(read::<u32>(b"sake\x02\x00"), Err(LoadError::Newer), "知らない並べ方");
}

#[test]
fn another_shape_is_refused() {
    let whole = write(&older());
    for len in 0..whole.len() {
        let cut = whole.get(..len).unwrap_or_default();
        assert_eq!(read::<Older>(cut), Err(LoadError::Malformed), "{len} バイトで切れた保存");
    }
    for (body, why) in [
        (&[1u8, 1, 5, 1, 1, 5][..], "同じ欄が二つ"),
        (&[1, 2, 0x85, 0x00][..], "最も短い形でない数"),
        (&[1, 10, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x02][..], "64 ビットを超える数"),
        (&[1, 11, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x01][..], "終わらない数"),
        (&[1, 2, 5, 5][..], "値の後ろの余り"),
    ] {
        assert_eq!(read::<Option<u64>>(&[b"sake\x01", body].concat()), Err(LoadError::Malformed), "{why}");
    }
    assert_eq!(read::<u8>(&write(&256u32)), Err(LoadError::Malformed), "欄の幅を超える数");
    assert_eq!(read::<bool>(&write(&2u32)), Err(LoadError::Malformed));
    assert_eq!(read::<core::num::NonZeroU32>(&write(&0u32)), Err(LoadError::Malformed));
    assert_eq!(read::<Vec<u32>>(&write(&vec![1u8; 5])), Err(LoadError::Malformed));
    assert_eq!(read::<[u8; 4]>(&write(&vec![1u8; 5])), Err(LoadError::Malformed));
    assert_eq!(read::<String>(&write(&vec![0xffu8])), Err(LoadError::Malformed));
    assert_eq!(read::<BTreeSet<u32>>(&write(&vec![2u32, 2])), Err(LoadError::Malformed), "同じ値が二つの集合");
    assert_eq!(read::<BTreeMap<u32, u32>>(&write(&vec![(2u32, 0u32), (1, 0)])), Err(LoadError::Malformed), "順の違う表");
    assert_eq!(read::<Step>(&[&write(&Step::Idle)[..], &[0]].concat()), Err(LoadError::Malformed), "種類の後ろの余り");
}

/// 成否の種類は `Ok` が 1 番、`Err` が 2 番で、値は 1 番の欄。
#[test]
fn a_result_is_written_as_two_kinds() {
    assert_eq!(write(&Ok::<u8, u8>(5)), b"sake\x01\x01\x03\x01\x01\x05");
    assert_eq!(write(&Err::<u8, u8>(5)), b"sake\x01\x02\x03\x01\x01\x05");
    assert_eq!(read::<Result<u8, u8>>(b"sake\x01\x03\x03\x01\x01\x05"), Err(LoadError::Newer), "知らない種類");
    assert_eq!(read::<Result<u8, u8>>(b"sake\x01\x01\x00"), Err(LoadError::Malformed), "値が無い");
}

/// 静的な表の行。
#[derive(Debug, PartialEq)]
struct Row {
    name: &'static str,
}

/// 読み手が渡す表。
struct Table(&'static [Row]);

/// 名前で書き、読み手の表から引く。
impl Save for &'static Row {
    fn save(&self, out: &mut Writer) {
        String::from(self.name).save(out);
    }

    fn load(input: Input<'_>) -> Result<&'static Row, LoadError> {
        let name = String::load(input)?;
        input.tables::<Table>()?.0.iter().find(|row| row.name == name).ok_or(LoadError::Newer)
    }

    fn shape(shapes: &Shapes) -> Shape {
        String::shape(shapes)
    }
}

#[test]
fn a_row_of_a_table_is_found_in_the_readers_table() {
    static OLD: [Row; 2] = [Row { name: "first" }, Row { name: "second" }];
    static NEW: [Row; 3] = [Row { name: "added" }, Row { name: "second" }, Row { name: "first" }];
    let [first, second] = &OLD;
    // 入れ物の中の値にも、同じ表が届く。
    let state = write(&(BTreeMap::from([(1u32, vec![Some(first)])]), [second]));
    let [_, moved, kept] = &NEW;
    let loaded = read_with::<(BTreeMap<u32, Vec<Option<&'static Row>>>, [&'static Row; 1])>(&state, &[&Table(&NEW)]);
    let Ok((map, [last])) = loaded else { panic!("{loaded:?}") };
    assert!(map.get(&1).is_some_and(|rows| matches!(rows[..], [Some(row)] if core::ptr::eq(row, kept))));
    assert!(core::ptr::eq(last, moved));
    assert_eq!(read_with::<&'static Row>(&write(&second), &[&Table(&OLD[..1])]), Err(LoadError::Newer), "表に無い行");
    assert_eq!(read::<&'static Row>(&write(&second)), Err(LoadError::Unlinked), "表を渡していない");
}

#[test]
fn a_value_that_breaks_its_type_is_refused() {
    assert_eq!(write(&Even(4)), write(&4u32));
    assert_eq!(read(&write(&4u32)), Ok(Even(4)));
    assert_eq!(read::<Even>(&write(&5u32)), Err(LoadError::Malformed));
}

#[test]
fn bytes_are_written_as_they_are() {
    assert_eq!(write(&vec![9u8; 1000]).len(), 1005);
    assert_eq!(write(&vec![9u32; 1000]).len(), 4005);
}

/// 値を書いて読むと同じ値に戻る。
fn returns<T: Save + PartialEq + core::fmt::Debug>(value: &T) -> Result<(), TestCaseError> {
    let bytes = write(value);
    let loaded = read::<T>(&bytes);
    prop_assert_eq!(loaded.as_ref(), Ok(value));
    prop_assert_eq!(loaded.map(|again| write(&again)), Ok(bytes));
    Ok(())
}

fn step() -> impl Strategy<Value = Step> {
    let leaf = prop_oneof![Just(Step::Idle), any::<(u32, i32)>().prop_map(|(hwnd, value)| Step::Sent(Hwnd(hwnd), value))];
    leaf.prop_recursive(6, 12, 1, |inner| proptest::option::of(inner).prop_map(|inner| Step::Nested { inner: inner.map(Box::new) }))
}

proptest! {
    #[test]
    fn states_return(id: u32, added: Vec<u16>, step in step()) {
        returns(&State { id, added, step, counted: 0 })?;
    }

    #[test]
    fn numbers_return(unsigned: (u8, u16, u32, u64), signed: (i8, i16, i32, i64), wide: [u128; 2], flag: bool) {
        returns(&unsigned)?;
        returns(&(wide, wide[0]))?;
        returns(&signed)?;
        returns(&(flag, [i64::MIN, i64::MAX, signed.3], [u64::MAX, unsigned.3]))?;
        returns(&(i64::MIN, i64::MAX))?;
    }

    #[test]
    fn float_bits_return(single: u32, double: u64) {
        let bytes = write(&(f32::from_bits(single), f64::from_bits(double)));
        let loaded = read::<(f32, f64)>(&bytes).map(|(low, high)| (low.to_bits(), high.to_bits()));
        prop_assert_eq!(loaded, Ok((single, double)));
    }

    #[test]
    fn collections_return(
        text: String,
        rows: Vec<(u16, Vec<i32>)>,
        items: Vec<(u8, i16)>,
        queue: VecDeque<Option<u32>>,
        points in proptest::collection::vec(any::<(i32, i32)>().prop_map(|(x, y)| Point { x, y }), 0..5),
    ) {
        let (map, set): (BTreeMap<_, _>, BTreeSet<_>) = (rows.into_iter().collect(), items.into_iter().collect());
        returns(&(text, map))?;
        returns(&(set, queue))?;
        returns(&points.into_boxed_slice())?;
    }

    #[test]
    fn results_and_places_return(answer: Result<Vec<u8>, u32>, at in 0usize..1 << 31, shared: Vec<u16>) {
        returns(&(answer, at, Rc::<[u16]>::from(shared)))?;
    }

    /// どんなバイト列でも、読めるか、理由を付けて拒む。読めたものは書き直すと同じ列になるとは限らない (欄の順) が、同じ値に戻る。
    #[test]
    fn any_bytes_are_answered(body: Vec<u8>) {
        if let Ok(state) = read::<State>(&[b"sake\x01", &body[..]].concat()) {
            returns(&state)?;
        }
    }
}
