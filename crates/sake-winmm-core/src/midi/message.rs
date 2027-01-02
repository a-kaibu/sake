//! 短いメッセージの語から、送るバイトを組む。

/// 語 `word` の送るバイト。`running` は省かれる状態バイトで、チャンネルの状態を覚え、システム共通の状態で忘れる。
///
/// # 契約
/// - 後: 状態バイトとその長さのデータ。状態バイトが無く覚えも無ければ空 @test(a_data_byte_repeats_the_last_status) @test(prop_the_message_starts_with_a_status)
#[must_use]
pub fn short(word: u32, running: &mut Option<u8>) -> Vec<u8> {
    let [first, second, third, _] = word.to_le_bytes();
    let (status, data) = if first >= 0x80 {
        (first, [second, third])
    } else {
        let Some(status) = *running else { return Vec::new() };
        (status, [first, second])
    };
    let length = match status {
        0x80..=0xBF | 0xE0..=0xEF | 0xF2 => 2,
        0xC0..=0xDF | 0xF1 | 0xF3 => 1,
        0xF6 | 0xF8..=0xFF => 0,
        0xF0 | 0xF4 | 0xF5 | 0xF7 | 0..0x80 => return Vec::new(),
    };
    if status < 0xF0 {
        *running = Some(status);
    } else if status < 0xF8 {
        *running = None;
    }
    let mut bytes = vec![status];
    bytes.extend(data.iter().take(length));
    bytes
}

/// midiOutReset が送るバイト: 全てのチャンネルのダンパーを上げ、全ての音を止める。
///
/// # 契約
/// - 後: 16 チャンネルの CC 64 = 0 と CC 123 = 0 @test(reset_silences_every_channel)
#[must_use]
pub fn reset() -> Vec<Vec<u8>> {
    (0xB0..=0xBF_u8).flat_map(|status| [vec![status, 0x40, 0], vec![status, 0x7B, 0]]).collect()
}
