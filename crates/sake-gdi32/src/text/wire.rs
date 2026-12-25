//! テキストの Win32 ABI のバイト形式。構造体の欄の並びと padding だけを扱い、
//! フォントや文字列の規則は metrics 層に置く。

/// TEXTMETRICA の実測した書き込み形式。x86/x64 の構造体は 56 バイトだが、Windows は構造体の
/// 末尾の padding を書かず、11 個の LONG (44 バイト) と 9 個の BYTE の 53 バイトだけを書く。
///
/// # 契約
/// - 後: 11 個の LONG と 9 個の BYTE の 53 バイト @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
pub(super) fn textmetrica_bytes(longs: [i32; 11], tail: [u8; 9]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(53);
    push_longs(&mut bytes, longs);
    bytes.extend_from_slice(&tail);
    bytes
}

/// TEXTMETRIC の 11 個の LONG の値。32 ビットに収まらない値があれば `None`。
pub(super) fn longs(values: [i64; 11]) -> Option<[i32; 11]> {
    let mut longs = [0; 11];
    for (long, value) in longs.iter_mut().zip(values) {
        *long = i32::try_from(value).ok()?;
    }
    Some(longs)
}

/// TEXTMETRIC の 11 個の LONG を `bytes` の後ろに足す。
///
/// # 契約
/// - 後: 44 バイトを足す @test(sake::guests gditext::the_default_host_matches_windows) @test(sake::guests fontfilew_matches_japanese_windows)
/// - 変える: bytes
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 語はどの値でも (並べるだけ)
#[flux_rs::spec(fn(&mut Vec<u8>, [i32; 11]))]
fn push_longs(bytes: &mut Vec<u8>, longs: [i32; 11]) {
    for word in longs {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
}

/// TEXTMETRICW の 60 バイト: 11 個の LONG、4 つの WCHAR、5 つの BYTE、末尾の padding の 3 バイトは 0
/// (Windows 実機 guest/fontfilew.ja-golden の metrics は padding まで 0 を書く)。
///
/// # 契約
/// - 後: 60 バイト @test(sake::guests fontfilew_matches_japanese_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 語はどの値でも (並べるだけ)
pub(super) fn textmetricw_bytes(longs: [i32; 11], chars: [u16; 4], tail: [u8; 5]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(60);
    push_longs(&mut bytes, longs);
    for char in chars {
        bytes.extend_from_slice(&char.to_le_bytes());
    }
    bytes.extend_from_slice(&tail);
    bytes.extend_from_slice(&[0; 3]);
    bytes
}

/// SIZE の 8 バイト (cx, cy)。
///
/// # 契約
/// - 後: 2 つの LONG の 8 バイト @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
pub(super) fn size_bytes(width: i32, height: i32) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(8);
    bytes.extend_from_slice(&width.to_le_bytes());
    bytes.extend_from_slice(&height.to_le_bytes());
    bytes
}

/// GLYPHMETRICS の 20 バイト。gmCellIncX・gmCellIncY は SHORT。
///
/// # 契約
/// - 拒む: 欄に収まらない値があれば `None`
/// - 後: 黒い箱の幅と高さ・原点・進みの 20 バイト @test(sake::guests gdifont::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
pub(super) fn glyphmetrics_bytes((width, height): (i64, i64), (x, y): (i64, i64), advance: i64) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(20);
    bytes.extend(u32::try_from(width).ok()?.to_le_bytes());
    bytes.extend(u32::try_from(height).ok()?.to_le_bytes());
    bytes.extend(i32::try_from(x).ok()?.to_le_bytes());
    bytes.extend(i32::try_from(y).ok()?.to_le_bytes());
    bytes.extend(i16::try_from(advance).ok()?.to_le_bytes());
    bytes.extend(0i16.to_le_bytes());
    Some(bytes)
}

#[cfg(kani)]
mod proofs;
