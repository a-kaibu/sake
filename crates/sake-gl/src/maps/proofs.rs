//! 画素の表の Kani の証明: どの引数でも受け付け方が決めた通りで、書いた番号がそのまま読める。

use super::{Entry, MOST_ENTRIES, MapName};
use crate::error::GlError;

/// glPixelMap は、知っている名前と 0 から 65536 の数だけを受け付け、番号で引く表には 2 の累乗の数だけを受け付ける。
#[kani::proof]
#[kani::unwind(11)]
fn gl_map_sizes() {
    let (word, count): (u32, i32) = kani::any();
    let known = 0xc70 <= word && word <= 0xc79;
    let fits = 0 <= count && count <= 65536 && (word >= 0xc76 || count > 0 && count & (count - 1) == 0);
    match MapName::sized(word, count) {
        Ok((name, held)) => assert!(known && fits && name.word() == word && i64::from(held) == i64::from(count) && held <= MOST_ENTRIES),
        Err(error) => assert!(error == if known { GlError::InvalidValue } else { GlError::InvalidEnum } && !(known && fits)),
    }
}

/// 整数で書いた番号は、同じ型で同じ値に読める。
#[kani::proof]
#[kani::unwind(1)]
fn gl_map_entries() {
    let (long, short): (u32, u16) = kani::any();
    assert!(u32::of_index(long.to_index()) == long && u16::of_index(short.to_index()) == short);
    let level: f32 = kani::any();
    kani::assume((0.0..=1.0).contains(&level));
    assert!(f32::of_level(level) == level);
}
