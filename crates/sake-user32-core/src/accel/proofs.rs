//! アクセラレータの表のハンドル・行の数・行の読み書き・キーの合い方の、任意の値についての性質。

use sake_kernel32_core::codepage::cp932::{self, Encoded};
use sake_kernel32_core::codepage::CodePage;

use super::keys::{Input, JAPANESE_DEFAULT, NEVER_TYPED, first_match, japanese_units, matches, typed_bytes};
use super::rows::{ACCEL_ROW, KeyText, MAX_ROWS, ansi_key, ansi_unit, read_row, row_count, written_row};
use super::table::minted;
use super::{FALT, FCONTROL, FSHIFT, FVIRTKEY, Row};

/// 任意の覚えから二度作る: 渡すハンドルは 0 でなく、二つ目は一つ目より大きい。尽きるのは 32 ビットを超えるときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_accel_handles() {
    let next: u32 = kani::any();
    let Some((first, after)) = minted(next) else {
        assert!(next > u32::MAX - 4);
        return;
    };
    assert!(first != 0 && (next == 0 || first == next));
    assert!(after > first);
    if let Some((second, _)) = minted(after) {
        assert!(second > first);
    }
}

/// 任意の数: 作れるのは 1 から 32767 だけ (負の数は 32768 からと同じ)。
#[kani::proof]
#[kani::unwind(1)]
fn user_accel_counts() {
    let count: u32 = kani::any();
    let rows = row_count(count);
    assert_eq!(rows.is_some(), (1..=MAX_ROWS).contains(&count));
    assert!(rows.is_none_or(|rows| u32::try_from(rows) == Ok(count)));
}

/// 任意のバイト: ASCII はそのままの文字、932 の先頭のバイトは 0、0 でない他のバイトは 0 にならない。
#[kani::proof]
#[kani::unwind(28)]
fn user_accel_ansi_unit() {
    let byte: u8 = kani::any();
    let japanese: bool = kani::any();
    let unit = ansi_unit(if japanese { CodePage::Japanese } else { CodePage::Western }, byte);
    assert!(!byte.is_ascii() || unit == u16::from(byte));
    assert_eq!(unit == 0, byte == 0 || japanese && cp932::is_lead(byte));
}

/// 任意の変換の結果と上位のバイト: 一バイトなら上位のバイトが残り、二バイトならその二つだけで決まる。
#[kani::proof]
#[kani::unwind(1)]
fn user_accel_ansi_key() {
    let (first, second, high): (u8, u8, u8) = kani::any();
    assert_eq!(ansi_key(Encoded::One(first), high), u16::from(high) << 8 | u16::from(first));
    assert_eq!(ansi_key(Encoded::Two(first, second), high), u16::from(second) << 8 | u16::from(first));
    assert_eq!(ansi_key(Encoded::Default, high), ansi_key(Encoded::One(b'?'), high));
}

/// 任意の一行のバイト: 仮想キーの行はどの読み方でも、文字の行は UTF-16 なら、終わりの印と詰め物の他が元に戻る。
#[kani::proof]
#[kani::unwind(29)]
fn user_accel_row_round_trip() {
    let bytes: [u8; ACCEL_ROW] = kani::any();
    let virtual_row = bytes[0] & FVIRTKEY != 0;
    let text = if !virtual_row { KeyText::Wide } else { KeyText::Ansi(if kani::any() { CodePage::Western } else { CodePage::Japanese }) };
    let row = read_row(text, bytes);
    assert_eq!(row, Row { flags: bytes[0] & 0x7F, key: u16::from_le_bytes([bytes[2], bytes[3]]), cmd: u16::from_le_bytes([bytes[4], bytes[5]]) });
    assert_eq!(written_row(text, row), [bytes[0] & 0x7F, 0, bytes[2], bytes[3], bytes[4], bytes[5]]);
}

/// 任意の行・キー・修飾: 合うのは、行の種類とキーの種類が同じで、値の全体が等しく、見る修飾が一つずつ等しいときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_accel_matching() {
    let row = Row { flags: kani::any(), key: kani::any(), cmd: kani::any() };
    let (value, held): (u32, u8) = kani::any();
    let same = |flag: u8| (row.flags & flag != 0) == (held & flag != 0);
    let equal = u16::try_from(value) == Ok(row.key);
    let virtual_row = row.flags & FVIRTKEY != 0;
    assert_eq!(matches(row, Input::Virtual(value), held), virtual_row && equal && same(FSHIFT) && same(FCONTROL) && same(FALT));
    assert_eq!(matches(row, Input::Char(value), held), !virtual_row && equal && same(FALT));
}

/// 任意の二バイト: 先頭のバイトから始まれば一つの単位で、二つ目は 0。他は一つ目が次のバイトに依らず、終わりの先頭のバイトは 0。
#[kani::proof]
#[kani::unwind(5)]
fn user_accel_japanese_pair() {
    let (first, second, other): (u8, u8, u8) = kani::any();
    let [unit, next] = japanese_units([first, second]);
    if cp932::is_lead(first) {
        assert_eq!(next, 0);
        assert!(unit != 0);
        if second < 0x40 {
            assert_eq!(unit, JAPANESE_DEFAULT);
        }
    } else {
        assert_eq!(unit, japanese_units([first, other])[0]);
        assert!(!cp932::is_lead(second) || next == 0);
        assert!(!first.is_ascii() || unit == u16::from(first));
    }
}

/// 任意の wParam: 上位の 16 ビットは読むバイトを変えない。日本語の設定の WM_CHAR だけは、最上位のビットが立てばどの文字でもなく、上位のバイトが
/// あればそこから読む。
#[kani::proof]
#[kani::unwind(3)]
fn user_accel_typed_bytes() {
    let (wparam, system): (u32, bool) = kani::any();
    let japanese: bool = kani::any();
    let pages = if japanese { CodePage::Japanese } else { CodePage::Western };
    let (low, high) = ((wparam & 0xFF) as u8, (wparam >> 8 & 0xFF) as u8);
    let read = typed_bytes(pages, wparam, system);
    if japanese && !system {
        assert_eq!(read, (wparam & NEVER_TYPED == 0).then_some(if high == 0 { [low, 0] } else { [high, low] }));
    } else {
        assert_eq!(read, Some([low, high]));
    }
}

/// 任意の二行・キー・修飾: 番号は表の順で最初に合う行のもの。どちらも合わなければ無い。
#[kani::proof]
#[kani::unwind(4)]
fn user_accelerator_first_match() {
    let any_row = || Row { flags: kani::any(), key: kani::any(), cmd: kani::any() };
    let rows = [any_row(), any_row()];
    let (value, held, typed): (u32, u8, bool) = kani::any();
    let input = if typed { Input::Char(value) } else { Input::Virtual(value) };
    let expected = if matches(rows[0], input, held) { Some(rows[0].cmd) } else { matches(rows[1], input, held).then_some(rows[1].cmd) };
    assert_eq!(first_match(&rows, input, held), expected);
}
