//! 保存の形の台帳が、前の保存を読めなくする変更を全て見つけること。

use sake_ordered::BTreeMap;

use proptest::prelude::*;
use sake_save::shape::{Field, Ledger, Number, Shape, Shapes, State};
use sake_save::{LoadError, Nested, Save, read, write};

/// 入口が `T` 一つの台帳。
fn ledger<T: Save>() -> Ledger {
    let shapes = Shapes::default();
    let root = T::shape(&shapes);
    Ledger::new(BTreeMap::from([("save".to_owned(), root)]), shapes)
}

/// `Old` の台帳を、`New` の型が読めないとする所の数。
fn broken<New: Save, Old: Save>() -> usize {
    ledger::<New>().cannot_read(&ledger::<Old>()).len()
}

#[derive(Save, Default)]
struct First {
    #[save(1)]
    id: u16,
    #[save(2)]
    list: Vec<u8>,
}

/// 幅を広げ、一つをやめ、一つを足した。
#[derive(Save)]
#[save(retired(2))]
struct Second {
    #[save(1)]
    id: u32,
    #[save(3, absent = 0)]
    added: u8,
}

/// `absent` を忘れた。
#[derive(Save)]
#[save(retired(2))]
struct Forgot {
    #[save(1)]
    id: u32,
    #[save(3)]
    added: u8,
}

/// やめた欄の番号を忘れた。
#[derive(Save)]
struct Dropped {
    #[save(1)]
    id: u16,
}

/// 番号を入れ替えた。
#[derive(Save)]
struct Swapped {
    #[save(2)]
    id: u16,
    #[save(1)]
    list: Vec<u8>,
}

/// [`Second`] がやめた番号を使い回した。
#[derive(Save)]
struct Reused {
    #[save(1)]
    id: u32,
    #[save(2, absent = 0)]
    other: u8,
    #[save(3, absent = 0)]
    added: u8,
}

#[test]
fn only_changes_that_keep_the_numbers_are_accepted() {
    assert_eq!(broken::<Second, First>(), 0);
    assert_eq!(broken::<Forgot, First>(), 1);
    assert_eq!(broken::<Forgot, Second>(), 1, "もっと前の保存に無い欄");
    assert_eq!(broken::<Dropped, First>(), 1);
    assert_eq!(broken::<Swapped, First>(), 2);
    assert_eq!(broken::<Reused, Second>(), 1);
    assert_eq!(broken::<First, Second>(), 3, "狭めた数、やめた番号の使い回し、知らない欄");
}

#[derive(Save)]
enum Step {
    #[save(1)]
    Idle,
    #[save(2)]
    Inner(#[save(1)] Option<Box<Step>>),
}

#[derive(Save)]
enum More {
    #[save(1)]
    Idle,
    #[save(2)]
    Inner(#[save(1)] Option<Box<More>>),
    #[save(3)]
    Last(#[save(1)] u32),
}

#[test]
fn a_type_may_hold_itself_and_gain_kinds() {
    assert_eq!(broken::<More, Step>(), 0);
    assert_eq!(broken::<Step, More>(), 1);
    assert_eq!(ledger::<Step>().to_string().lines().count(), 5);
}

#[derive(Save)]
#[save(transparent)]
struct Handle(u32);

#[test]
fn ways_of_writing_are_told_apart() {
    // 包んだ数の並びは区切って書くので、詰めた数の並びとは読み合えない。
    assert_eq!((broken::<Vec<Handle>, Vec<u32>>(), broken::<Vec<u32>, Vec<Handle>>()), (1, 1));
    assert_eq!((broken::<Handle, u32>(), broken::<Vec<u16>, Vec<u8>>()), (0, 1));
    assert_eq!((broken::<u64, usize>(), broken::<usize, u64>(), broken::<usize, u32>(), broken::<u32, usize>()), (0, 1, 0, 1));
    assert_eq!((broken::<i32, u32>(), broken::<f32, u32>(), broken::<u128, u64>(), broken::<String, Vec<u8>>()), (1, 1, 1, 1));
    assert_eq!((broken::<Vec<u8>, [u8; 4]>(), broken::<[u8; 4], Vec<u8>>(), broken::<[u8; 4], [u8; 5]>()), (0, 1, 1));
    assert_eq!((broken::<u32, core::num::NonZeroU32>(), broken::<core::num::NonZeroU32, u32>()), (0, 1));
    assert_eq!((broken::<Option<u32>, u32>(), broken::<Nested<Second>, Nested<First>>(), broken::<Nested<Dropped>, Nested<First>>()), (1, 0, 1));
}

#[test]
fn a_save_inside_a_save_waits_for_its_reader() {
    let inner: Nested<First> = read(&write(&Nested::new(&First { id: 7, list: vec![1] }))).unwrap();
    assert_eq!(inner.read_with(&[]).map(|first| (first.id, first.list)), Ok((7, vec![1])));
    let other: Nested<Step> = read(&write(&Nested::new(&First::default()))).unwrap();
    assert!(matches!(other.read_with(&[]), Err(LoadError::Malformed | LoadError::Newer)));
    assert!(ledger::<Nested<First>>().fits("save", &write(&Nested::new(&First::default()))).is_ok());
    assert!(ledger::<Nested<Step>>().fits("save", &write(&Nested::new(&First::default()))).is_err());
}

#[test]
fn broken_ledgers_are_refused() {
    for text in ["save", "save = ", "save = u32", "save = {1 u32};", "save = {1 u32, 1 u8,};", "save = u32; save = u8;", "= u32;", "save = [name u8,];", "`open = u8;", "save = packed;", "save = array x u8;", "save = {99999999999999999999 u8,};"] {
        assert!(text.parse::<Ledger>().is_err(), "{text}");
    }
    let lost: Ledger = "save = `gone`;".parse().unwrap();
    assert_eq!(lost.cannot_read(&lost).len(), 1);
}

/// やめた名前は、中身を問わずに読み飛ばす。やめた名前をまた使うことと、黙って消すことは断る。
#[test]
fn a_retired_name_is_skipped_and_never_reused() {
    let ledger = |text: &str| text.parse::<Ledger>().unwrap();
    let kept = ledger("save = [`a` u32, `b` text,];");
    let retired = ledger("save = [`a` u32, `b` retired,];");
    assert!(retired.cannot_read(&kept).is_empty());
    assert!(retired.cannot_read(&retired).is_empty());
    assert_eq!(kept.cannot_read(&retired).len(), 1);
    assert_eq!(ledger("save = [`a` u32,];").cannot_read(&retired).len(), 1);
    assert_eq!(ledger("save = [`a` u32, `b` retired, `c` u8,];").cannot_read(&kept), Vec::<String>::new());
}

fn number() -> impl Strategy<Value = Number> {
    prop_oneof![Just(8u32), Just(16), Just(32), Just(64)].prop_flat_map(|bits| prop_oneof![Just(Number::Unsigned(bits)), Just(Number::Signed(bits)), Just(Number::Float(bits)), Just(Number::Size), Just(Number::Bool)])
}

fn field(shape: impl Strategy<Value = Shape>) -> impl Strategy<Value = Field> {
    (0..3u8, shape).prop_map(|(kind, shape)| match kind {
        0 => Field::Always(shape),
        1 => Field::Optional(shape),
        _ => Field::Retired,
    })
}

fn shape() -> impl Strategy<Value = Shape> {
    let leaf = prop_oneof![number().prop_map(Shape::Number), number().prop_map(Shape::NonZero), number().prop_map(Shape::Packed), Just(Shape::Text), Just(Shape::Type("a::B<c::D, 3>".to_owned()))];
    leaf.prop_recursive(4, 24, 4, |inner| {
        prop_oneof![
            inner.clone().prop_map(Shape::list),
            (any::<usize>(), inner.clone()).prop_map(|(count, item)| Shape::Array(count, Box::new(item))),
            inner.clone().prop_map(|item| Shape::Nested(Box::new(item))),
            prop::collection::btree_map(any::<u64>(), field(inner.clone()), 0..4).prop_map(|rows| Shape::Fields(rows.into_iter().collect())),
            prop::collection::btree_map(any::<u64>(), inner.clone(), 0..4).prop_map(|rows| Shape::Kinds(rows.into_iter().collect())),
            prop::collection::btree_map("[a-z0-9_-]{1,8}", prop_oneof![inner.prop_map(State::Kept), Just(State::Retired)], 0..4).prop_map(|rows| Shape::Named(rows.into_iter().collect())),
        ]
    })
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::default() })]

    /// どの台帳も、字句にして読むと同じ台帳になり、自分の保存を読める。
    #[test]
    fn ledgers_return(root in shape(), other in shape()) {
        let ledger: Ledger = format!("save = {root}; `a::B<c::D, 3>` = {other};").parse().unwrap();
        prop_assert_eq!(ledger.to_string().parse::<Ledger>(), Ok(ledger.clone()));
        prop_assert!(ledger.to_string().contains(&root.to_string()));
        // 自分だけを指す型は、値を作れない。
        prop_assert!(matches!(other, Shape::Type(_)) || ledger.cannot_read(&ledger).is_empty());
    }

    /// 書いた値は、その型の形をしている。
    #[test]
    fn values_fit_their_shape(id: u16, list: Vec<u8>, rows: Vec<(u32, (String, Option<i64>))>, answer: Result<[u16; 3], bool>, wide: Vec<u128>, sizes: Vec<usize>, flags: [bool; 2], range in 0u32..9) {
        type All = (First, (BTreeMap<u32, (String, Option<i64>)>, Result<[u16; 3], bool>), (Vec<u128>, Vec<usize>), ([bool; 2], core::ops::Range<u32>));
        let map: BTreeMap<_, _> = rows.into_iter().collect();
        let value: All = (First { id, list }, (map, answer), (wide, sizes), (flags, 0..range));
        prop_assert_eq!(ledger::<All>().fits("save", &write(&value)), Ok(()));
    }

    /// 台帳が読めるとした変更では、前の保存を実際に読める。
    #[test]
    fn accepted_changes_do_read(id: u16, list: Vec<u8>) {
        let second = read::<Second>(&write(&First { id, list })).map(|second| (second.id, second.added));
        prop_assert_eq!(second, Ok((u32::from(id), 0)));
    }
}

/// 構造体 [`First`] だった所を、[`First`] の欄のままか 9 番の欄一つかにした型。
struct Widened;

impl Save for Widened {
    fn save(&self, out: &mut sake_save::Writer) {
        out.field(9, &1_u8);
    }

    fn load(_: sake_save::Input<'_>) -> Result<Self, LoadError> {
        Ok(Self)
    }

    fn shape(shapes: &Shapes) -> Shape {
        shapes.widened::<Self, First>(&[(9, u8::shape)])
    }
}

/// 広げた形は、前の構造体の保存を読める。広げた形の保存は、前の構造体では読めない。
#[test]
fn a_widened_struct_reads_the_struct_it_was() {
    assert_eq!(broken::<Widened, First>(), 0);
    assert_ne!(broken::<First, Widened>(), 0);
}
