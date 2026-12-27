//! 欄・種類・区切り・表の読み方を、書いた列をそのまま持つモデルと比べる。

use core::any::Any;

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_save::shape::{Field, Shape, Shapes, State};
use sake_save::{Input, LoadError, Save, Writer, fields, read, read_with, required, variant, write};

/// 読む番号。
const KNOWN: [u64; 4] = [1, 2, 200, u64::MAX];
/// やめた番号。
const RETIRED: [u64; 2] = [3, 300];

/// 書いた順の欄。読むと、[`KNOWN`] の順の中身になる。
#[derive(Debug, PartialEq)]
struct Written(Vec<(u64, Vec<u8>)>);

impl Save for Written {
    fn save(&self, out: &mut Writer) {
        for (number, body) in &self.0 {
            out.field(*number, body);
        }
    }

    fn load(input: Input<'_>) -> Result<Self, LoadError> {
        let found = fields(input, KNOWN, &RETIRED)?;
        Ok(Written(KNOWN.into_iter().zip(found).filter_map(|(number, body)| Some((number, body?.bytes().to_vec()))).collect()))
    }

    fn shape(shapes: &Shapes) -> Shape {
        <Vec<u8> as Save>::shape(shapes)
    }
}

/// 種類の番号と、区切りの並びの中身。
#[derive(Clone, Debug, PartialEq)]
struct Kind(u64, Vec<Vec<u8>>);

impl Save for Kind {
    fn save(&self, out: &mut Writer) {
        out.variant(self.0, |out| self.1.iter().for_each(|part| out.chunk(|out| part.save(out))));
    }

    fn load(input: Input<'_>) -> Result<Self, LoadError> {
        let (tag, mut body) = variant(input)?;
        let mut parts = Vec::new();
        while let Some(part) = body.take()? {
            parts.push(part.bytes().to_vec());
        }
        Ok(Kind(tag, parts))
    }

    fn shape(shapes: &Shapes) -> Shape {
        <Vec<u8> as Save>::shape(shapes)
    }
}

/// 読み手の表から受けた数。
#[derive(Debug, PartialEq)]
struct Given(u32);

impl Save for Given {
    fn save(&self, _: &mut Writer) {}

    fn load(input: Input<'_>) -> Result<Self, LoadError> {
        input.tables::<u32>().map(|given| Given(*given))
    }

    fn shape(shapes: &Shapes) -> Shape {
        <u32 as Save>::shape(shapes)
    }
}

/// 欄の番号 (知っている・やめた・知らないものが混ざる)。
fn number() -> impl Strategy<Value = u64> {
    prop_oneof![8 => prop::sample::select(KNOWN.to_vec()), 3 => prop::sample::select(RETIRED.to_vec()), 1 => any::<u64>()]
}

/// 欄 1 の中身の長さを、要る欄として読んだもの。
struct Needs;

impl Save for Needs {
    fn save(&self, _: &mut Writer) {}

    fn load(input: Input<'_>) -> Result<Self, LoadError> {
        let [first] = fields(input, [1], &[])?;
        required::<Vec<u8>>(first).map(|_| Needs)
    }

    fn shape(_: &Shapes) -> Shape {
        Shape::fields([], &[])
    }
}

/// 区切りの中身 (長さの数が二バイトになるものも)。
fn body() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![4 => prop::collection::vec(any::<u8>(), 0..6), 1 => prop::collection::vec(any::<u8>(), 120..140)]
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::with_cases(500) })]

    /// 欄はどの順に書いても番号で見つかり、やめた欄は消える。前から読んで先に当たる誤りが答え: 同じ欄の二度目か、知らない番号。
    #[test]
    fn fields_are_found_by_their_numbers(written in prop::collection::vec((number(), body()), 0..5)) {
        let mut wanted = Ok(Vec::new());
        for (number, body) in &written {
            if let Ok(found) = &mut wanted {
                if KNOWN.contains(number) {
                    let again = found.iter().any(|(known, _)| known == number);
                    found.push((*number, body.clone()));
                    if again { wanted = Err(LoadError::Malformed); }
                } else if !RETIRED.contains(number) {
                    wanted = Err(LoadError::Newer);
                }
            }
        }
        let wanted = wanted.map(|mut found| { found.sort_unstable(); Written(found) });
        prop_assert_eq!(read::<Written>(&write(&Written(written))), wanted);
    }

    /// 要る欄は、書いてあれば書いた値、無ければ壊れた保存。
    #[test]
    fn a_required_field_is_read_or_refused(written in prop::option::of(any::<u64>())) {
        let bytes = write(&Written(written.iter().map(|value| (1, value.to_le_bytes().to_vec())).collect()));
        let wanted = match written {
            Some(_) => Ok(()),
            None => Err(LoadError::Malformed),
        };
        prop_assert_eq!(read::<Needs>(&bytes).map(|_| ()), wanted);
    }

    /// 種類の番号と、中の区切りは、書いた順に戻る。後ろに何か付けば、形が違う。
    #[test]
    fn a_kind_and_its_parts_come_back_in_order(tag in any::<u64>(), parts in prop::collection::vec(body(), 0..5), extra in any::<u8>()) {
        let kind = Kind(tag, parts);
        let bytes = write(&kind);
        prop_assert_eq!(read::<Kind>(&bytes), Ok(kind));
        prop_assert_eq!(read::<Kind>(&[&bytes[..], &[extra]].concat()), Err(LoadError::Malformed));
        // 途中で切れば、どこで切っても読めない。
        for end in 5..bytes.len() {
            prop_assert_eq!(read::<Kind>(&bytes[..end]), Err(LoadError::Malformed));
        }
    }

    /// 値は、読み手の渡した表のうち、型の合う最初のものから受ける。
    #[test]
    fn a_table_is_found_by_its_type(numbers in prop::collection::vec(any::<u32>(), 0..3), text in any::<u16>()) {
        let mut tables: Vec<&dyn Any> = vec![&text];
        for number in &numbers {
            tables.push(number);
        }
        prop_assert_eq!(read_with::<Given>(&write(&Given(0)), &tables), numbers.first().map(|number| Given(*number)).ok_or(LoadError::Unlinked));
    }

    /// 形の欄は、番号ごとに一つ。やめた番号は中身を持たない。
    #[test]
    fn shapes_keep_every_number(one in 0..9u64, step in 1..9u64, retired in prop::collection::vec(20..40u64, 0..4), name in "[a-z]{1,4}") {
        let other = one.saturating_add(step);
        let Shape::Fields(found) = Shape::fields([(other, Field::Optional(Shape::Text)), (one, Field::Always(Shape::Text))], &retired) else { panic!("欄の形でない") };
        let mut wanted: BTreeMap<u64, Field> = retired.iter().map(|number| (*number, Field::Retired)).collect();
        wanted.insert(one, Field::Always(Shape::Text));
        wanted.insert(other, Field::Optional(Shape::Text));
        prop_assert_eq!(found, wanted);
        let named = BTreeMap::from([(name.clone(), State::Kept(Shape::Text)), ("GONE".to_owned(), State::Retired)]);
        prop_assert_eq!(Shape::named([(&name, Shape::Text)], &["GONE"]), Shape::Named(named));
    }

    /// 型の形は、一度目は作り、二度目からは指す。聞く順は関係しない。
    #[test]
    fn a_type_is_described_once(asked in prop::collection::vec(any::<bool>(), 0..8)) {
        let shapes = Shapes::default();
        for (index, first) in asked.iter().enumerate() {
            let known = if *first { shapes.known::<Written>() } else { shapes.known::<Kind>() };
            prop_assert_eq!(known.is_some(), asked[..index].contains(first));
        }
    }
}
