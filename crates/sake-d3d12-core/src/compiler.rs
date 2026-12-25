//! d3dcompiler_47.dll の計算: シェーダーの入れ物の頭と区画の位置の確かめ、答える HRESULT。
//!
//! 入れ物は 8 語の頭 (印・検査和 4 語・版 1・全体の大きさ・区画の数)、区画の位置の表、位置の表の直後から隙間なく並ぶ区画
//! (印・中身の大きさ・中身) からなる。Windows は番地の計算を 32 ビットのまま行い、最後の区画の終わりが全体の大きさを 1 だけ
//! 超えるのと、大きさがあふれて区画の頭の中に戻るのを断らない (guest/d3dbox.golden)。

/// D3DERR_INVALIDCALL。
pub const INVALID_CALL: u32 = 0x8876_086C;
/// E_OUTOFMEMORY。
const E_OUTOFMEMORY: u32 = 0x8007_000E;
/// ID3DBlob のオブジェクトの頭のバイト数。
pub const BLOB_HEAD: u32 = 0x1F;

/// 頭のバイト数。
pub const HEAD: u32 = 32;

/// 頭の 8 語 `head` を持つ、`size` バイトと言われた入れ物の区画の数と、位置の表の終わり (32 ビットの計算のまま)。
///
/// # 契約
/// - 拒む: 印が DXBC でない、版が 1 でない、全体の大きさが `size` と違う、位置の表が入れ物に収まらなければ `None`
/// - 後: 区画の数と、最初の区画があるはずの位置 @test(sake::guests d3dbox::the_default_host_matches_windows) @kani(d3dcompiler_heads)
///
/// 篩型で絞らない: 頭の語はどの値でも (壊れた入れ物を拒むのが仕事)
#[must_use]
pub const fn head(head: &[u32; 8], size: u32) -> Option<(u32, u32)> {
    let &[magic, _, _, _, _, version, total, count] = head;
    let first = HEAD.wrapping_add(count.wrapping_mul(4));
    if magic == u32::from_le_bytes(*b"DXBC") && version == 1 && total == size && first <= total { Some((count, first)) } else { None }
}

/// 位置 `at` の区画の頭 (8 バイト) が `total` バイトの入れ物に収まるか。
///
/// # 契約
/// - 後: 頭の終わりが全体の大きさを超えないときだけ真 @test(sake::guests d3dbox::the_default_host_matches_windows) @kani(d3dcompiler_chunk_ends)
///
/// 篩型で絞らない: 位置はどの値でも (外を拒むのが仕事)
#[must_use]
pub const fn head_fits(at: u32, total: u32) -> bool {
    match at.checked_add(8) {
        Some(end) => end <= total,
        None => false,
    }
}

/// 位置 `at` の、中身が `size` バイトの区画の終わり (次の区画の位置)。
///
/// # 契約
/// - 拒む: 32 ビットで足した終わりが区画の先頭より前か、全体の大きさ `total` を 2 バイト以上超えれば `None`
/// - 後: 32 ビットで足した終わり @test(sake::guests d3dbox::the_default_host_matches_windows) @kani(d3dcompiler_chunk_ends)
///
/// 篩型で絞らない: 大きさはどの値でも (外を拒むのが仕事)
#[must_use]
pub const fn chunk_end(at: u32, size: u32, total: u32) -> Option<u32> {
    let end = at.wrapping_add(8).wrapping_add(size);
    if end >= at && end.saturating_sub(1) <= total { Some(end) } else { None }
}

/// D3DCreateBlob が、ヒープに頼む前に断る答え。
///
/// # 契約
/// - 拒む: なし
/// - 後: NULL の出力先は D3DERR_INVALIDCALL、オブジェクトの頭を足して 32 ビットをあふれる大きさは E_OUTOFMEMORY、他は `None` @test(sake::guests d3dparts::the_default_host_matches_windows) @kani(d3dcompiler_blob_refusals)
///
/// 篩型で絞らない: 大きさも出力先もどの値でも
#[must_use]
pub const fn blob_refused(size: u32, out: u32) -> Option<u32> {
    if out == 0 {
        return Some(INVALID_CALL);
    }
    if size.checked_add(BLOB_HEAD).is_none() {
        return Some(E_OUTOFMEMORY);
    }
    None
}

/// Win32 のエラー `error` の HRESULT。
///
/// # 契約
/// - 後: 失敗の印と、Win32 の部類と、下の 16 ビット @kani(d3dcompiler_error_results)
///
/// 篩型で絞らない: 番号はどの値でも
#[must_use]
pub const fn failure(error: u32) -> u32 {
    0x8007_0000 | (error & 0xFFFF)
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
