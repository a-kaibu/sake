//! 64 ビットの位置の動かし方 (`moved`)、二つの半分 (`split`・`join`)、ハンドルのファイルの種類 (`file_type`) の性質。Windows 実機との
//! 照合は guest/fileinfo.c・guest/seek.c の縦断試験。

use super::{FILE_TYPE_CHAR, FILE_TYPE_PIPE, Kernel32Case, Object, file_type, join, moved, split};
use crate::host::Stream;

/// 動かした位置は、数としての和が 0 から 2^63 - 1 までのときだけあり、その和。
#[kani::proof]
#[kani::unwind(1)]
fn seek_position() {
    let (origin, distance): (u64, i64) = (kani::any(), kani::any());
    let sum = origin as i128 + distance as i128;
    let expected = if sum >= 0 && sum <= i64::MAX as i128 { Some(sum as u64) } else { None };
    assert_eq!(moved(origin, distance), expected);
}

/// 分けた半分は元の値の下と上で、繋げば元に戻る。
#[kani::proof]
#[kani::unwind(1)]
fn file_size_halves() {
    let size: u64 = kani::any();
    let (low, high) = split(size);
    assert!(low == size as u32 && high == (size >> 32) as u32);
    assert_eq!(join(low, high), size);
}

/// 標準入力は端末、標準出力と標準エラーは流れで、他の DLL のものは断り、残りは種類が無い。
#[kani::proof]
#[kani::unwind(5)]
fn file_types() {
    let value: u32 = kani::any();
    assert_eq!(file_type(Some(Object::ConsoleInput)), Ok(Some(FILE_TYPE_CHAR)));
    for stream in [Stream::Out, Stream::Err] {
        assert_eq!(file_type(Some(Object::ConsoleOutput(stream))), Ok(Some(FILE_TYPE_PIPE)));
    }
    for other in [Object::Desktop, Object::Station] {
        assert_eq!(file_type(Some(other)), Err(Kernel32Case::RegistryKeyHandle));
    }
    for own in [None, Some(Object::Thread(value)), Some(Object::Process(value))] {
        assert_eq!(file_type(own), Ok(None));
    }
}
