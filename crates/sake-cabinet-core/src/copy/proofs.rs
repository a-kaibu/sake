//! [`super`] の証明。

use super::{Fault, Method, Room, text};
use sake_winapi::word::Word;

/// 名前は初めの NUL の前。NUL が無ければ名前は無い。
#[kani::proof]
#[kani::unwind(7)]
fn a_name_ends_at_the_first_nul() {
    let bytes: [u8; 5] = kani::any();
    match text(&bytes) {
        Some(name) => {
            assert!(name.len() < bytes.len() && bytes[name.len()] == 0);
            assert!(name.iter().all(|&byte| byte != 0));
        }
        None => assert!(bytes.iter().all(|&byte| byte != 0)),
    }
}

/// どの方式も、入力と出力の二つの置き場を持ち、出力は 32 KiB。LZX の五つ目は窓で、大きさが範囲の外なら拒む。
#[kani::proof]
fn every_method_has_input_and_output() {
    let window: u8 = kani::any();
    let word: Word = kani::any();
    for method in [Method::Stored, Method::MsZip, Method::Lzx { window }] {
        assert!(matches!(method.room(0, word), Room::Alloc(size) if size >= 0x8000));
        assert!(method.room(1, word) == Room::Alloc(0x8000));
    }
    let fifth = Method::Lzx { window }.room(4, word);
    assert_eq!(fifth == Room::BadWindow, !(15..=21).contains(&window));
}

/// 失敗の番号は FDIERROR の 1 から 11 で、成功の 0 にならない。
#[kani::proof]
fn a_fault_has_an_fdierror_number() {
    let at: u8 = kani::any();
    let faults = [Fault::NotFound, Fault::NotCabinet, Fault::Version, Fault::Corrupt, Fault::Alloc, Fault::Compression, Fault::Decompress, Fault::Target, Fault::Reserve, Fault::WrongCabinet, Fault::Abort];
    if let Some(fault) = faults.get(usize::from(at)) {
        assert!(matches!(fault.code(), 1..=11));
    }
}
