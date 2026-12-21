//! d3d9 の引数と画素の、状態に依らない規則。

use crate::win::geom::Rect;

/// D3DFMT_A8R8G8B8。
pub(super) const A8R8G8B8: u32 = 21;
/// D3DFMT_X8R8G8B8。
pub(super) const X8R8G8B8: u32 = 22;
/// D3DFMT_D16。
pub(super) const D16: u32 = 80;

/// 幅 `width`、高さ `height` のテクスチャの全ての段の数 (どちらも 1 になるまで半分にする)。
///
/// # 契約
/// - 後: 大きい方の、最も高い立ったビットの位置に 1 を足した数。両方 0 なら 0 @test(sake::guests d3d9init::the_default_host_matches_windows) @kani(d3d9_level_sizes)
///
/// 篩型で絞らない: 大きさはどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(u32, u32) -> u32)]
pub(super) const fn full_chain(width: u32, height: u32) -> u32 {
    u32::BITS.wrapping_sub((width | height).leading_zeros())
}

/// 段 `level` の一辺の長さ (元の長さ `size` を段の数だけ半分にし、1 より小さくしない)。
///
/// # 契約
/// - 後: `size` を 2 の `level` 乗で割って切り捨て、0 なら 1 @test(sake::guests d3d9init::the_default_host_matches_windows) @kani(d3d9_level_sizes)
///
/// 篩型で絞らない: 長さはどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(u32, u32) -> u32)]
pub(super) const fn level_size(size: u32, level: u32) -> u32 {
    match size.checked_shr(level) {
        Some(0) | None => 1,
        Some(left) => left,
    }
}

/// Clear の旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ClearFlags {
    /// 描く先の色を塗る (D3DCLEAR_TARGET)。
    pub(super) target: bool,
    /// 深度を塗る (D3DCLEAR_ZBUFFER)。
    pub(super) depth: bool,
}

/// Clear の旗 `flags` を、深度の面の有無 `has_depth` の装置で読む。
///
/// 実機 (guest/d3d9init.golden、kikizake の d3d9clear): 塗る物の無い旗、深度の面の無い装置の深度、ステンシルの無い形式 (D16) の
/// ステンシルは D3DERR_INVALIDCALL で何も塗らない。
///
/// # 契約
/// - 拒む: 色も深度も塗らないか、無い深度か、ステンシル (4) を塗るなら `None` @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 後: 色の旗 (1) と深度の旗 (2) @kani(d3d9_clear_flags)
///
/// 篩型で絞らない: 旗はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(u32, bool) -> Option<ClearFlags>)]
pub(super) const fn clear_flags(flags: u32, has_depth: bool) -> Option<ClearFlags> {
    let read = ClearFlags { target: flags & 1 != 0, depth: flags & 2 != 0 };
    let paints = read.target || read.depth;
    if !paints || flags & 4 != 0 || (read.depth && !has_depth) { None } else { Some(read) }
}

/// 面 (幅 `width`、高さ `height`) に収まる、空でない Lock の矩形か。
///
/// # 契約
/// - 後: 左上が 0 以上、右下が面の中で、幅と高さが正なら真 @test(sake::guests d3d9init::the_default_host_matches_windows) @kani(d3d9_lock_rects)
///
/// 篩型で絞らない: 座標はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(&Rect<i32>, u32, u32) -> bool)]
pub(super) fn lockable(rect: &Rect<i32>, width: u32, height: u32) -> bool {
    let (Ok(right), Ok(bottom)) = (u32::try_from(rect.right), u32::try_from(rect.bottom)) else {
        return false;
    };
    rect.left >= 0 && rect.top >= 0 && !rect.is_empty() && right <= width && bottom <= height
}

/// x87 の制御語 `control` の精度の欄 (8 と 9 の桁) を単精度の 0 にした語。
///
/// # 契約
/// - 後: 精度の欄は 0、他の桁は変わらない @kani(d3d9_single_control)
///
/// 篩型で絞らない: 制御語はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(u16) -> u16)]
pub(super) const fn single_control(control: u16) -> u16 {
    control & !0x0300
}
