//! 生の入力と入力のメッセージの語。

#[cfg(test)]
mod tests;

/// 旗のビットの組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bits(pub u32);

/// `flags` のうち `bits` だけを残す。
///
/// # 契約
/// - 後: 両方にあるビット @test(bits_are_kept_or_cleared)
#[must_use]
pub const fn kept(flags: u32, Bits(bits): Bits) -> u32 {
    flags & bits
}

/// `flags` から `bits` を外す。
///
/// # 契約
/// - 後: `bits` に無いビット @test(bits_are_kept_or_cleared)
#[must_use]
pub const fn cleared(flags: u32, Bits(bits): Bits) -> u32 {
    flags & !bits
}

/// 入力の通し番号 `serial` の生の入力のハンドル (WM_INPUT の lParam)。
///
/// # 契約
/// - 後: 通し番号の下の 31 ビットを 1 ビット上げ、下位を 1 にした値 (0 でない) @test(handles_keep_the_low_serial_bits) @kani(raw_handles)
#[must_use]
pub const fn serial_handle(serial: u64) -> u32 {
    let [a, b, c, d, ..] = serial.to_le_bytes();
    u32::from_le_bytes([a, b, c, d]) << 1 | 1
}

/// ボタンの「押した」の旗 `base` の、押したか離したかでの旗。
///
/// # 契約
/// - 後: 押したら `base`、離したらその倍 @test(releases_use_the_next_bit) @kani(raw_data_layout)
#[must_use]
pub const fn transition(base: u32, down: bool) -> u32 {
    if down { base } else { base << 1 }
}

/// 上の 16 ビットに符号つきの量 `delta`、下に `low` を置いた語 (ホイールの wParam と usButtonFlags)。
///
/// # 契約
/// - 後: `delta` の 16 ビットを 16 ずらして `low` と合わせた値 @test(upper_words_sit_above_the_low_word) @kani(raw_data_layout)
#[must_use]
pub fn wheel_word(delta: i16, low: u32) -> u32 {
    u32::from(delta.cast_unsigned()) << 16 | low
}

/// RAWKEYBOARD の走査コードと旗の語。
///
/// # 契約
/// - 後: 下が走査コード、上が旗 @test(upper_words_sit_above_the_low_word) @kani(raw_data_layout)
#[must_use]
pub fn scan_word(code: u8, flags: u32) -> u32 {
    u32::from(code) | flags << 16
}

/// RAWKEYBOARD の仮想キーの語 (上の 16 ビット)。
///
/// # 契約
/// - 後: 仮想キーを 16 ずらした値 @test(upper_words_sit_above_the_low_word) @kani(raw_data_layout)
#[must_use]
pub fn upper_word(value: u8) -> u32 {
    u32::from(value) << 16
}
