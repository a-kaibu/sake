//! アクセラレータの表のハンドル・行の数・行の読み書きの、任意の値についての性質。

use super::{ACCEL_ROW, MAX_ROWS, Row, Text, copied_key, minted, read_row, row_count, stored_key, written_row};
use crate::run::CodePage;
use crate::win::kernel32::codepage::cp932;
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

/// 任意のキー: UTF-16 はどちらの向きもそのまま。ANSI で作るキーは下位のバイトだけで決まり、1252 で写すキーは上位のバイトを残す。
/// ASCII の文字は、どのコードページでも作って写せば下位のバイトに戻る。
#[kani::proof]
#[kani::unwind(29)]
fn user_accel_key_low_byte() {
    let key: u16 = kani::any();
    let [low, high] = key.to_le_bytes();
    assert_eq!((stored_key(Text::Wide, key), copied_key(Text::Wide, key)), (key, key));
    let pages = if kani::any() { CodePage::Western } else { CodePage::Japanese };
    let stored = stored_key(Text::Ansi(pages), key);
    assert_eq!(stored, stored_key(Text::Ansi(pages), u16::from(low)));
    assert!(pages == CodePage::Western || !cp932::is_lead(low) || stored == 0);
    assert_eq!(copied_key(Text::Ansi(CodePage::Western), key).to_le_bytes()[1], high);
    if low.is_ascii() {
        assert_eq!(copied_key(Text::Ansi(pages), stored), u16::from(low));
    }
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
