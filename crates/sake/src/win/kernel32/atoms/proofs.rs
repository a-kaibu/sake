//! アトムの番号と "#10 進" の読み方と、名前の写し方の証明 (`number_of`・`atom_of`・`index_of`・`copy_plan`)。表の中身と
//! ゲストのメモリの読み書きは guest/atoms.c と guest/atomsw.c の縦断試験。

use super::{Copy, FIRST_STRING_ATOM, NAME_MAX, Scope, atom_of, copy_plan, folded, index_of, number_of, same_name};
use crate::win::error::WinError;
use crate::win::kernel32::folders::Chars;

/// 表の位置と番号は 0xC000 から一対一。"#" と 11 桁までの全ての並びで、数字だけなら 10 進の下の 32 ビット、他は数ではない。
#[kani::proof]
#[kani::unwind(13)]
fn atom_numbers() {
    let index: usize = kani::any();
    match atom_of(index) {
        Some(atom) => assert!(atom >= FIRST_STRING_ATOM && index_of(atom) == Some(index)),
        None => assert!(index >= 0x4000),
    }
    let text: [u16; 12] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= text.len());
    let mut total = 0u64;
    let mut digits = len > 1 && text[0] == 0x23;
    for at in 1..12 {
        if at < len {
            digits = digits && (0x30..0x3A).contains(&text[at]);
            if digits {
                total = total * 10 + u64::from(text[at] - 0x30);
            }
        }
    }
    let read = number_of(&text[..len]);
    assert_eq!(read.is_some(), digits);
    if let Some(read) = read {
        assert_eq!(u64::from(read), total % 0x1_0000_0000);
    }
}

/// 全ての表・文字の形・名前の長さ・大きさで、書く文字は入れ物と名前に収まり、終わりの 0 も入れ物に収まる。成功なら書くのは
/// 名前の前からで、足りる大きさなら全て。
#[kani::proof]
#[kani::unwind(1)]
fn atom_copies() {
    let scope = if kani::any() { Scope::Local } else { Scope::Global };
    let chars = if kani::any() { Chars::Ansi } else { Chars::Wide };
    let len: usize = kani::any();
    kani::assume((1..=NAME_MAX).contains(&len));
    let size: u32 = kani::any();
    let Ok(room) = usize::try_from(size) else { panic!("Kani の機械の usize は 64 ビット") };
    match copy_plan(scope, chars, len, size) {
        Copy::Refused(error) => {
            assert!(size <= 1 || size > 0x7FFF_FFFF);
            assert!((error == WinError::MORE_DATA) == (size == 0));
        }
        Copy::Written { kept, ended, whole } => {
            assert!(kept <= len && kept + usize::from(ended) <= room);
            assert!(ended || (scope == Scope::Global && chars == Chars::Wide && kept == room));
            assert!(room <= len || (kept == len && ended && whole));
            assert!(whole || (scope == Scope::Global && chars == Chars::Ansi && room <= len));
        }
    }
}

/// どの 2 文字までの名前でも、同じと見るのは長さが同じで、各々の単位が同じか ASCII の同じ字の大文字と小文字のときだけ。
#[kani::proof]
#[kani::unwind(4)]
fn atom_names() {
    let (a, b): ([u16; 2], [u16; 2]) = (kani::any(), kani::any());
    let (one, other): (usize, usize) = (kani::any(), kani::any());
    kani::assume(one <= 2 && other <= 2);
    let mut same = one == other;
    for at in 0..2 {
        let alike = match (u8::try_from(a[at]), u8::try_from(b[at])) {
            (Ok(x), Ok(y)) => x.eq_ignore_ascii_case(&y),
            (Ok(_), Err(_)) | (Err(_), Ok(_)) => false,
            (Err(_), Err(_)) => a[at] == b[at],
        };
        same = same && (at >= one || alike);
        assert_eq!(folded(a[at]) == folded(b[at]), alike);
    }
    assert_eq!(same_name(&a[..one], &b[..other]), same);
}
