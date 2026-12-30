//! 道筋をつなぐ処理の性質。

use proptest::prelude::{ProptestConfig, prop_assert_eq, proptest};
use sake_ordered::BTreeMap;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer as Reply, Operation, Step};

use super::{Append, Canonicalize, Combine, Wide};
use crate::path::calls::Walking;
use crate::path::{self as rules, Buffer, Form};
use crate::testing::{place, process, texts};

const OUT: u32 = 0x3000;

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn bytes(units: &[u16]) -> Vec<u8> {
    units.iter().flat_map(|unit| unit.to_le_bytes()).collect()
}

/// `left` と `right` を置いたメモリ。
fn memory(left: &str, right: &str) -> BTreeMap<u32, u8> {
    let mut memory = BTreeMap::new();
    for (at, text) in [(0x1000, left), (0x2000, right)] {
        let mut string = units(text);
        string.push(0);
        place(&mut memory, Va::new(at), &bytes(&string));
    }
    place(&mut memory, Va::new(OUT), &[0xCC; 1024]);
    memory
}

fn written(memory: &mut BTreeMap<u32, u8>, out: &Buffer) -> bool {
    Guest::new(memory, process()).read_vec(Va::new(OUT), out.units().len().saturating_mul(2)) == Ok(bytes(out.units()))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn dots_are_folded_into_the_output(left in "[a-b.\\\\]{1,8}", right in "[a-b.\\\\]{1,8}") {
        let mut space = memory(&left, &right);
        let mut out = Buffer::blank();
        let done = rules::canonicalize(Form::Wide, &units(&left), &mut out);
        let step = Walking::<Canonicalize<Wide>>::start(texts(&mut space), (Va::new(OUT), Va::new(0x1000)));
        prop_assert_eq!(matches!(step, Ok(Step::Done(_))), true);
        prop_assert_eq!(written(&mut space, &out), true);
        prop_assert_eq!(done || step != Ok(Step::Done(Reply::new(1))), true);

        let mut space = memory(&left, &right);
        let mut out = Buffer::blank();
        let done = rules::combine(Form::Wide, &units(&left), &units(&right), &mut out);
        let step = Walking::<Combine<Wide>>::start(texts(&mut space), (Va::new(OUT), Va::new(0x1000), Va::new(0x2000)));
        prop_assert_eq!(step, Ok(Step::Done(Reply::new(if done { OUT } else { 0 }))));
        prop_assert_eq!(written(&mut space, &out), true);

        let mut space = memory(&left, &right);
        let mut out = Buffer::new(&units(&left));
        let done = rules::append(Form::Wide, &units(&left), &units(&right), &mut out);
        place(&mut space, Va::new(OUT), &bytes(&[units(&left), vec![0]].concat()));
        let step = Walking::<Append<Wide>>::start(texts(&mut space), (Va::new(OUT), Va::new(0x2000)));
        prop_assert_eq!(step, Ok(Step::Done(Reply::new(u32::from(done)))));
        prop_assert_eq!(written(&mut space, &out), true);
    }
}
