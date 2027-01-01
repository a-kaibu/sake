//! `LCMapStringA`: 並べ替えのキーか、大文字と小文字の写し。

use sake_winapi::args::{DataLength, Flags, LocaleNumber};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Collation, asks_for_key, sort_key_of};
use crate::ctype::calls::Typing;
use crate::ctype::calls::ansi::{Mapping, map_bytes};

/// `LCMapStringA` の触る所: 並べ方と、文字の写し。
pub trait Keying: Collation + Typing {}

impl<T: Collation + Typing> Keying for T {}

/// `LCMapStringA(地域, 旗, 列, 長さ, 書き先, 大きさ)`。
///
/// LCMAP_SORTKEY を頼めば [`sort_key_of`]、他は [`map_bytes`] の答え。
///
/// # Errors
///
/// 呼んだ処理の扱わない使い方と、触れられないメモリ。
pub fn lc_map_string_a(state: &mut dyn Keying, args @ (locale, flags, source, source_len, target, target_len): (LocaleNumber, Flags, Va, DataLength, Va, DataLength)) -> Result<Answer, Halt> {
    if asks_for_key(flags.0) {
        return sort_key_of(state, args);
    }
    map_bytes(state, Mapping { locale: locale.0, flags: flags.0, text: source.get(), len: source_len.0, dest: target.get(), room: target_len.0 })
}
