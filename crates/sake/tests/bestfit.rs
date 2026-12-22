//! 1252 の似た文字への変換の表の元 (guest/bestfit.golden) の形を確かめる。表の引き方は
//! `sake::win::kernel32::codepage` の試験と guest/mmiowide.c の縦断試験が確かめる。

use sake_testkit::BESTFIT_GOLDEN;

/// 表は、1252 にある 27 文字 (€ など) を含む昇順の単位で、どのバイトも `?` でない一バイト。
#[test]
fn best_fit_lists_single_bytes_in_order() -> Result<(), String> {
    let text = std::str::from_utf8(BESTFIT_GOLDEN).map_err(|error| format!("guest/bestfit.golden が UTF-8 でない: {error}"))?;
    let hex = |word: &str| u32::from_str_radix(word.trim_start_matches("0x"), 16).map_err(|error| format!("{word}: {error}"));
    let mut before = 0x7F;
    let mut found = Vec::new();
    for (first, bytes) in text.lines().filter_map(|line| line.split_once('=')) {
        for (unit, byte) in (hex(first)?..).zip(bytes.split_whitespace()) {
            let byte = hex(byte)?;
            if unit <= before || byte > 0xFF || byte == u32::from(b'?') {
                return Err(format!("単位 {unit:#x} のバイト {byte:#x} が表の形でない (前の単位は {before:#x})"));
            }
            before = unit;
            found.push((unit, byte));
        }
    }
    for expected in [(0x81, 0x81), (0xE9, 0xE9), (0x20AC, 0x80), (0x0178, 0x9F), (0x0100, 0x41), (0xFF41, 0x61)] {
        if !found.contains(&expected) {
            return Err(format!("{expected:?} が無い"));
        }
    }
    Ok(())
}
