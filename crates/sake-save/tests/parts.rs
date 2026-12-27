//! 欄・種類・区切り・表の読み方を、書いた列をそのまま持つモデルと比べる。

use core::any::Any;

use proptest::prelude::*;
use sake_save::{Input, LoadError, Save, Writer, fields, read, read_with, variant, write};

/// 二つの欄の、書いた中身。何個でも書ける。
#[derive(Debug, PartialEq)]
struct Written(Vec<Vec<u8>>);

impl Save for Written {
    fn save(&self, out: &mut Writer) {
        for body in &self.0 {
            out.field(body);
        }
    }

    fn load(input: Input<'_>) -> Result<Self, LoadError> {
        let found: [Input<'_>; 2] = fields(input)?;
        Ok(Written(found.into_iter().map(|body| body.bytes().to_vec()).collect()))
    }
}

/// 種類の番号と、区切りの並びの中身。
#[derive(Clone, Debug, PartialEq)]
struct Kind(u64, Vec<Vec<u8>>);

impl Save for Kind {
    fn save(&self, out: &mut Writer) {
        out.tag(self.0);
        self.1.iter().for_each(|part| out.field(part));
    }

    fn load(input: Input<'_>) -> Result<Self, LoadError> {
        let (tag, mut body) = variant(input)?;
        let mut parts = Vec::new();
        while let Some(part) = body.take()? {
            parts.push(part.bytes().to_vec());
        }
        Ok(Kind(tag, parts))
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
}

/// 区切りの中身 (長さの数が二バイトになるものも)。
fn body() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![4 => prop::collection::vec(any::<u8>(), 0..6), 1 => prop::collection::vec(any::<u8>(), 120..140)]
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::with_cases(500) })]

    /// 欄は書いた順に戻る。型の欄の数と違えば拒む。
    #[test]
    fn fields_come_back_in_order(written in prop::collection::vec(body(), 0..5)) {
        let bytes = write(&Written(written.clone()));
        let wanted = if written.len() == 2 { Ok(Written(written)) } else { Err(LoadError::Malformed) };
        prop_assert_eq!(read::<Written>(&bytes), wanted);
    }

    /// 種類の番号と、中の区切りは、書いた順に戻る。後ろに半端な区切りが付けば、形が違う。
    #[test]
    fn a_kind_and_its_parts_come_back_in_order(tag in any::<u64>(), parts in prop::collection::vec(body(), 0..5), extra in any::<u8>()) {
        let kind = Kind(tag, parts);
        let bytes = write(&kind);
        prop_assert_eq!(read::<Kind>(&bytes), Ok(kind.clone()));
        prop_assert_eq!(read::<Kind>(&[&bytes[..], &[extra | 1]].concat()), Err(LoadError::Malformed));
        // 途中で切れば、読めないか、前の方の区切りだけになる。
        for end in 0..bytes.len() {
            if let Ok(cut) = read::<Kind>(&bytes[..end]) {
                prop_assert!(cut.0 == kind.0 && cut.1.len() < kind.1.len() && kind.1.starts_with(&cut.1));
            }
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
}
