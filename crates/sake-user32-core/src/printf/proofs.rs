//! wsprintfA・wsprintfW の幅と精度の詰め方 (`padding`) と、文字種・大きさの読み方の、全ての入力についての性質。書式の読み方、引数の
//! 読み込み、出力の上限と Windows 実機との照合は guest/printfint.c・guest/printfend.c・guest/printfset.c の縦断試験。

use sake_kernel32_core::encoding::Encoding;

use super::page::{padding, positive};
use super::render::{character, refused, signed, source};
use super::{Size, ascii};

/// 桁は 64 ビットの 10 進の 20 桁まで。幅と精度は任意の 32 ビットの値。
#[kani::proof]
#[kani::unwind(1)]
fn printf_fill_and_refusal() {
    let digits: i32 = kani::any();
    kani::assume((1..=20).contains(&digits));
    let (width, precision, negative): (i32, i32, bool) = (kani::any(), kani::any(), kani::any());
    let found = padding(width, precision, digits, negative);
    // 拒むのは、-1 より小さい精度に 0 の印か %p が付く組だけ。
    let (zero, pointer): (bool, bool) = (kani::any(), kani::any());
    assert_eq!(refused(precision, zero, pointer), precision <= -2 && (zero || pointer));
    let count: i32 = kani::any();
    assert_eq!(positive(count), if count < 0 { 0 } else { count.unsigned_abs() as usize });
    if width >= 0 && precision >= -1 {
        // 数の範囲では、精度まで 0 を足し、書く長さは幅と元の長さの大きい方。
        let shown = i64::from(digits.max(precision));
        let length = shown + i64::from(negative);
        assert_eq!(i64::from(digits) + found.zeros as i64, shown);
        assert_eq!(length + found.fill as i64, length.max(i64::from(width)));
    }
    if width < 0 && width >= i32::MIN + 21 && precision < 0 && precision >= i32::MIN + 20 {
        assert_eq!((found.zeros, found.fill), (0, 0));
    }
}

fn any_encoding() -> Encoding {
    if kani::any() { Encoding::Ansi } else { Encoding::Wide }
}

/// 文字の単位と大きさ: 任意の単位・引数・大きさと二つの文字種。
#[kani::proof]
#[kani::unwind(1)]
fn printf_units() {
    let unit: u16 = kani::any();
    assert_eq!(ascii(unit).map(u16::from), (unit < 128).then_some(unit));
    let value: u32 = kani::any();
    assert_eq!(u32::from(character(Encoding::Ansi, value)), value % 0x100);
    assert_eq!(u32::from(character(Encoding::Wide, value)), value % 0x1_0000);
    let (encoding, size): (Encoding, Size) = (any_encoding(), kani::any());
    let half = size == Size::Short || (size == Size::Native && encoding == Encoding::Ansi);
    let read = signed(encoding, size, value);
    assert_eq!(read, if half { i32::from(value as u16 as i16) } else { value as i32 });
    // 小文字は大きさが無いか t なら関数と同じ、大文字は大きさが無ければ違う方。h と l は大文字でも変わらない。
    let (small, large) = (source(encoding, size, false), source(encoding, size, true));
    match size {
        Size::Short => assert!(small == Encoding::Ansi && large == Encoding::Ansi),
        Size::Long | Size::Pointer | Size::Quad => assert!(small == Encoding::Wide && large == Encoding::Wide),
        Size::Plain => assert!(small == encoding && large != encoding),
        Size::Native => assert!(small == encoding && large == Encoding::Wide),
    }
}
