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
#[flux_rs::spec(fn([i64; 11], [u8; 9]) -> Vec<u8>)]
pub(super) fn textmetrica_bytes(longs: [i64; 11], tail: [u8; 9]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(53);
    for word in longs {
        bytes.extend_from_slice(&i32::try_from(word).unwrap_or(0).to_le_bytes());
    }
    bytes.extend_from_slice(&tail);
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
#[flux_rs::spec(fn(i32, i32) -> Vec<u8>)]
pub(super) fn size_bytes(width: i32, height: i32) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(8);
    bytes.extend_from_slice(&width.to_le_bytes());
    bytes.extend_from_slice(&height.to_le_bytes());
    bytes
}

/// GLYPHMETRICS の 20 バイト。gmCellIncX・gmCellIncY は SHORT。
///
/// # 契約
/// - 後: 黒い箱の幅と高さ・原点・進みの 20 バイト @test(sake::guests gdifont::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(i64, i64, i64, i64, i64) -> Vec<u8>)]
pub(super) fn glyphmetrics_bytes(bx: i64, by: i64, ox: i64, oy: i64, inc: i64) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(20);
    bytes.extend(u32::try_from(bx).unwrap_or(0).to_le_bytes());
    bytes.extend(u32::try_from(by).unwrap_or(0).to_le_bytes());
    bytes.extend(i32::try_from(ox).unwrap_or(0).to_le_bytes());
    bytes.extend(i32::try_from(oy).unwrap_or(0).to_le_bytes());
    bytes.extend(i16::try_from(inc).unwrap_or(0).to_le_bytes());
    bytes.extend(0i16.to_le_bytes());
    bytes
}
