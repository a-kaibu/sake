//! ファイルの位置の移動 ([`moved`]) と長さの半分 ([`split`])、ハンドルの種類 ([`file_type`]) の性質。Windows 実機との照合は guest/seek.c と guest/seekex.c の縦断試験。

use super::{FILE_TYPE_CHAR, FILE_TYPE_PIPE, file_type, join, moved, split};
use crate::host::Stream;
use crate::win::handles::Object;

/// 64 ビットの全ての位置と動く長さで、答えは数の和で、0 以上で符号つきの 64 ビットに収まるときだけある。
#[kani::proof]
#[kani::unwind(1)]
fn seek_moves_within_signed_positions() {
    let origin: u64 = kani::any();
    let distance: i64 = kani::any();
    let sum = i128::from(origin) + i128::from(distance);
    match moved(origin, distance) {
        Some(position) => assert_eq!(i128::from(position), sum),
        None => assert!(sum < 0 || sum > i128::from(i64::MAX)),
    }
    assert_eq!(moved(origin, distance).is_some(), (0..=i128::from(i64::MAX)).contains(&sum));
}

/// どの 64 ビットの位置と長さも、分けた二つの半分から元に戻る。NUL と標準の出力の種類は決まっていて、無いハンドルには無い。
#[kani::proof]
#[kani::unwind(1)]
fn file_kinds_and_halves() {
    let value: u64 = kani::any();
    let (low, high) = split(value);
    assert_eq!(join(low, high), value);
    let stream = if kani::any() { Stream::Out } else { Stream::Err };
    assert_eq!(file_type(Some(Object::Null)).ok(), Some(Some(FILE_TYPE_CHAR)));
    assert_eq!(file_type(Some(Object::ConsoleOutput(stream))).ok(), Some(Some(FILE_TYPE_PIPE)));
    assert_eq!(file_type(None).ok(), Some(None));
}
