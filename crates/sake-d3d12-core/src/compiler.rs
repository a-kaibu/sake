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

/// 区画を収める入れ物の、全体のバイト数。
#[derive(Clone, Copy, Debug)]
pub struct Total(pub u32);

/// 区画の位置と中身の大きさ。
#[derive(Clone, Copy, Debug)]
pub struct Span {
    /// 区画の先頭。
    pub at: u32,
    /// 中身のバイト数。
    pub size: u32,
}

/// D3DCreateBlob の引数。
#[derive(Clone, Copy, Debug)]
pub struct BlobAsk {
    /// 頼んだバイト数。
    pub size: u32,
    /// 出力先の番地。
    pub out: u32,
}

/// 位置 `at` の区画の頭 (8 バイト) が `total` の入れ物に収まるか。
///
/// # 契約
/// - 後: 頭の終わりが全体の大きさを超えないときだけ真 @test(sake::guests d3dbox::the_default_host_matches_windows) @kani(d3dcompiler_chunk_ends)
///
/// 篩型で絞らない: 位置はどの値でも (外を拒むのが仕事)
#[must_use]
pub const fn head_fits(at: u32, total: Total) -> bool {
    match at.checked_add(8) {
        Some(end) => end <= total.0,
        None => false,
    }
}

/// 区画 `span` の終わり (次の区画の位置)。
///
/// # 契約
/// - 拒む: 32 ビットで足した終わりが区画の先頭より前か、全体の大きさ `total` を 2 バイト以上超えれば `None`
/// - 後: 32 ビットで足した終わり @test(sake::guests d3dbox::the_default_host_matches_windows) @kani(d3dcompiler_chunk_ends)
///
/// 篩型で絞らない: 大きさはどの値でも (外を拒むのが仕事)
#[must_use]
pub const fn chunk_end(span: Span, total: Total) -> Option<u32> {
    let Span { at, size } = span;
    let end = at.wrapping_add(8).wrapping_add(size);
    if end >= at && end.saturating_sub(1) <= total.0 { Some(end) } else { None }
}

/// D3DCreateBlob が、ヒープに頼む前に断る答え。
///
/// # 契約
/// - 拒む: なし
/// - 後: NULL の出力先は D3DERR_INVALIDCALL、オブジェクトの頭を足して 32 ビットをあふれる大きさは E_OUTOFMEMORY、他は `None` @test(sake::guests d3dparts::the_default_host_matches_windows) @kani(d3dcompiler_blob_refusals)
///
/// 篩型で絞らない: 大きさも出力先もどの値でも
#[must_use]
pub const fn blob_refused(asked: BlobAsk) -> Option<u32> {
    let BlobAsk { size, out } = asked;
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

/// ゲストのメモリの中の入れ物。番地の計算は 32 ビットで折り返す。
#[derive(Clone, Copy)]
pub struct Placed {
    /// 入れ物の初めの番地。
    pub data: u32,
}

impl Placed {
    /// `entry` 番目の区画の位置を書いた語の番地。
    ///
    /// # 契約
    /// - 後: 頭のすぐ後ろから 4 バイトずつ @test(a_placed_container_addresses_its_table_and_chunks)
    ///
    /// 篩型で絞らない: 番地と番号はどの値でも (折り返す)
    #[must_use]
    pub const fn entry(self, entry: u32) -> u32 {
        self.data.wrapping_add(HEAD).wrapping_add(entry.wrapping_mul(4))
    }

    /// 入れ物の初めから `offset` バイトの番地。
    ///
    /// # 契約
    /// - 後: 32 ビットで折り返す和 @test(a_placed_container_addresses_its_table_and_chunks)
    ///
    /// 篩型で絞らない: 番地と位置はどの値でも (折り返す)
    #[must_use]
    pub const fn at(self, offset: u32) -> u32 {
        self.data.wrapping_add(offset)
    }
}

/// `D3DDisassemble` に渡した塊の初めの語が、9 の代までのシェーダーの本体の版か。
///
/// # 契約
/// - 後: 上の 16 ビットが画素 (0xFFFF)・頂点 (0xFFFE)・効果 (0x4C50、0x4C56) の印なら真 @test(old_programs_are_known_by_their_upper_half)
///
/// 篩型で絞らない: 語はどの値でも
#[must_use]
pub const fn old_program(head: u32) -> bool {
    matches!(head >> 16, 0xFFFF | 0xFFFE | 0x4C50 | 0x4C56)
}

/// スレッドの組の大きさ。
#[derive(Clone, Copy)]
pub struct Group {
    /// x、y、z の順。
    pub sides: [u32; 3],
}

impl Group {
    /// 組のスレッドの数。`GetThreadGroupSize` が返す。
    ///
    /// # 契約
    /// - 後: 三つの大きさの 32 ビットで折り返す積 @test(a_group_counts_the_product_of_its_sides)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (折り返す)
    #[must_use]
    pub const fn threads(self) -> u32 {
        let [x, y, z] = self.sides;
        x.wrapping_mul(y).wrapping_mul(z)
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
