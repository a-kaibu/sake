use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::portable::{Portable as _, WordOut};
use sake_winapi::step::{Answer, Operation as _};
use sake_winapi::word::Word;

use super::{IN, bytes, memory, one, word};
use crate::format::{GetFontCollection, GetTrimming, SetTrimming, get_font_fallback};
use crate::touching::tests::asked;
use crate::touching::{Touch, Touching};

const OUT: u32 = IN + 0x10;
const OPTIONS: u32 = IN + 0x20;

fn out() -> WordOut {
    WordOut::from_slot(u64::from(OUT), Word::Narrow).unwrap()
}

macro_rules! call {
    ($method:ty, $table:ident, $bytes:ident, $args:expr) => {
        asked(Touching::<$method>::start(memory(&mut $table, &mut $bytes), $args), |plan| Touching::<$method>::resume(memory(&mut $table, &mut $bytes), plan, 0))
    };
}

#[test]
fn a_sign_is_referenced_while_it_is_set() {
    let (mut table, mut bytes) = (one(), bytes());
    let this = ComObject(1);
    for (at, byte) in (OPTIONS..).zip([1_u32, 2, 3].map(u32::to_le_bytes).concat()) {
        bytes.insert(at, byte);
    }
    let done = |value| Ok(Answer::new(value));
    assert_eq!(call!(SetTrimming, table, bytes, (this, Va::new(OPTIONS), ComObject(7))), (vec![Touch::AddRef(7)], done(0)));
    assert_eq!(call!(SetTrimming, table, bytes, (this, Va::new(OPTIONS), ComObject(8))), (vec![Touch::AddRef(8), Touch::Release(7)], done(0)));
    assert_eq!(call!(GetTrimming, table, bytes, (this, Va::new(OUT), out())), (vec![Touch::AddRef(8)], done(0)));
    assert_eq!(word(&mut bytes, OUT), 8);
    assert_eq!(call!(SetTrimming, table, bytes, (this, Va::new(0), ComObject(0))), (Vec::new(), done(0x8007_0057)));
    assert_eq!(call!(GetFontCollection, table, bytes, (this, out())), (vec![Touch::Hold(0)], done(0)));
}

#[test]
fn a_format_has_no_fallback_of_its_own() {
    let (mut table, mut bytes) = (one(), bytes());
    bytes.insert(OUT, 5);
    assert_eq!(get_font_fallback(memory(&mut table, &mut bytes), (ComObject(1), out())), Ok(Answer::new(0)));
    assert_eq!(word(&mut bytes, OUT), 0);
    assert!(get_font_fallback(memory(&mut table, &mut bytes), (ComObject(2), out())).is_err());
}
