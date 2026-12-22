//! アクセラレータの表のハンドル・行の数・行の読み書きの、任意の値についての性質。

use super::{ACCEL_ROW, MAX_ROWS, Row, Text, ansi_key, ansi_unit, minted, read_row, row_count, written_row};
use crate::run::CodePage;
use crate::win::kernel32::codepage::cp932::{self, Encoded};
use crate::win::user32::accel::FVIRTKEY;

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
    let text = if !virtual_row { Text::Wide } else { Text::Ansi(if kani::any() { CodePage::Western } else { CodePage::Japanese }) };
    let row = read_row(text, bytes);
    assert_eq!(row, Row { flags: bytes[0] & 0x7F, key: u16::from_le_bytes([bytes[2], bytes[3]]), cmd: u16::from_le_bytes([bytes[4], bytes[5]]) });
    assert_eq!(written_row(text, row), [bytes[0] & 0x7F, 0, bytes[2], bytes[3], bytes[4], bytes[5]]);
}
