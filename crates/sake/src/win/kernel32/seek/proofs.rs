//! ファイルの位置の移動 ([`moved`])、二つの半分 (`split`・`join`)、ハンドルのファイルの種類 (`file_type`) の性質。Windows 実機との照合は
//! guest/seek.c・guest/seekex.c・guest/fileinfo.c の縦断試験。

use super::{FILE_TYPE_CHAR, FILE_TYPE_PIPE, Kernel32Case, Object, file_type, join, moved, split};
use crate::win::handles::ThreadRef;
use crate::host::Stream;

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
    for own in [None, Some(Object::Thread(ThreadRef { id: value, access: value })), Some(Object::Process(value))] {
        assert_eq!(file_type(own), Ok(None));
    }
}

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
