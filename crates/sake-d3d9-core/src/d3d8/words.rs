//! ゲストの語の並びを読み書きする。

use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::cases::D3d8Case;

#[cfg(test)]
mod tests;

/// `from` の `N` 語を読む。
///
/// # 契約
/// - 拒む: 読めなければ `UnreadableArgs` で止まる
/// - 後: 小さい方からのバイトの並びの語 @test(tests::words_come_back)
pub(super) fn read_words<const N: usize>(guest: &mut Guest<'_>, from: Va) -> Result<[u32; N], Halt> {
    let mut words = [0; N];
    let mut at = from.get();
    for word in &mut words {
        *word = u32::from_le_bytes(guest.read(Va::new(at)).map_err(|_| Halt::Refused(D3d8Case::UnreadableArgs.into()))?);
        at = at.wrapping_add(4);
    }
    Ok(words)
}

/// `words` を小さい方からのバイトの並びで `out` へ書く。
///
/// # 契約
/// - 拒む: 書けなければ `UnwritableOut` で止まる (何も書かない)
/// - 後: 書いた @test(tests::words_come_back)
pub(super) fn write_words(guest: &mut Guest<'_>, out: Va, words: &[u32]) -> Result<(), Halt> {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    guest.write(out, &bytes).map_err(|_| Halt::Refused(D3d8Case::UnwritableOut.into()))
}
