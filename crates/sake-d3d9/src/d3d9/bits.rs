//! d3d9 の引数と画素の、状態に依らない規則。

use sake_save::Save;
use sake_raster::geom::Rect;

/// D3DFMT_A8R8G8B8。
pub(super) const A8R8G8B8: u32 = 21;
/// D3DFMT_X8R8G8B8。
pub(super) const X8R8G8B8: u32 = 22;
/// D3DFMT_R5G6B5。
pub(super) const R5G6B5: u32 = 23;
/// D3DFMT_X1R5G5B5。
pub(super) const X1R5G5B5: u32 = 24;
/// D3DFMT_A1R5G5B5。
pub(super) const A1R5G5B5: u32 = 25;
/// D3DFMT_A4R4G4B4。
pub(super) const A4R4G4B4: u32 = 26;
/// D3DFMT_X4R4G4B4。
pub(super) const X4R4G4B4: u32 = 30;
/// D3DFMT_DXT1。
pub(super) const DXT1: u32 = u32::from_le_bytes(*b"DXT1");
/// D3DFMT_DXT2。
pub(super) const DXT2: u32 = u32::from_le_bytes(*b"DXT2");
/// D3DFMT_DXT3。
pub(super) const DXT3: u32 = u32::from_le_bytes(*b"DXT3");
/// D3DFMT_DXT4。
pub(super) const DXT4: u32 = u32::from_le_bytes(*b"DXT4");
/// D3DFMT_DXT5。
pub(super) const DXT5: u32 = u32::from_le_bytes(*b"DXT5");

/// 深度の面の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum DepthFormat {
    /// D3DFMT_D16。
    #[save(1)]
    D16,
    /// D3DFMT_D24S8。
    #[save(2)]
    D24S8,
    /// D3DFMT_D24X8。
    #[save(3)]
    D24X8,
    /// D3DFMT_D16_LOCKABLE。
    #[save(4)]
    D16Lockable,
    /// D3DFMT_D32F_LOCKABLE。
    #[save(5)]
    D32fLockable,
}

impl DepthFormat {
    /// D3DFORMAT の語 `word` の形式。
    ///
    /// # 契約
    /// - 拒む: 実機が深度の面を作らない形式なら `None` @test(sake::guests d3d9chain::the_default_host_matches_windows)
    /// - 後: [`DepthFormat::word`] の逆 @kani(d3d9_depth_formats)
    ///
    /// 篩型で絞らない: 語はどの値でも (分けるだけ)
    pub(super) const fn from_word(word: u32) -> Option<DepthFormat> {
        match word {
            80 => Some(DepthFormat::D16),
            75 => Some(DepthFormat::D24S8),
            77 => Some(DepthFormat::D24X8),
            70 => Some(DepthFormat::D16Lockable),
            82 => Some(DepthFormat::D32fLockable),
            _ => None,
        }
    }

    /// D3DFORMAT の語。
    ///
    /// # 契約
    /// - 後: [`DepthFormat::from_word`] の逆 @kani(d3d9_depth_formats)
    #[flux_rs::spec(fn(Self) -> u32{v: v == 80 || v == 75 || v == 77 || v == 70 || v == 82})]
    pub(super) const fn word(self) -> u32 {
        match self {
            DepthFormat::D16 => 80,
            DepthFormat::D24S8 => 75,
            DepthFormat::D24X8 => 77,
            DepthFormat::D16Lockable => 70,
            DepthFormat::D32fLockable => 82,
        }
    }

    /// ステンシルを持つ形式か。
    ///
    /// # 契約
    /// - 後: D24S8 だけ真 @test(sake::guests d3d9pure::the_default_host_matches_windows)
    pub(super) const fn has_stencil(self) -> bool {
        match self {
            DepthFormat::D24S8 => true,
            DepthFormat::D16 | DepthFormat::D24X8 | DepthFormat::D16Lockable | DepthFormat::D32fLockable => false,
        }
    }

    /// CPU が Lock できる形式か。
    ///
    /// # 契約
    /// - 後: 名前に LOCKABLE の付く二つだけ真 @kani(d3d9_depth_formats)
    pub(super) const fn lockable(self) -> bool {
        match self {
            DepthFormat::D16Lockable | DepthFormat::D32fLockable => true,
            DepthFormat::D16 | DepthFormat::D24S8 | DepthFormat::D24X8 => false,
        }
    }
}

/// 幅 `width`、高さ `height` のテクスチャの全ての段の数 (どちらも 1 になるまで半分にする)。
///
/// # 契約
/// - 後: 大きい方の、最も高い立ったビットの位置に 1 を足した数。両方 0 なら 0 @test(sake::guests d3d9init::the_default_host_matches_windows) @kani(d3d9_level_sizes)
///
/// 篩型で絞らない: 大きさはどの値でも (全ての語で定まる)
pub(super) const fn full_chain(width: u32, height: u32) -> u32 {
    u32::BITS.wrapping_sub((width | height).leading_zeros())
}

/// 段 `level` の一辺の長さ (元の長さ `size` を段の数だけ半分にし、1 より小さくしない)。
///
/// # 契約
/// - 後: `size` を 2 の `level` 乗で割って切り捨て、0 なら 1 @test(sake::guests d3d9init::the_default_host_matches_windows) @kani(d3d9_level_sizes)
///
/// 篩型で絞らない: 長さはどの値でも (全ての語で定まる)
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

/// Clear の旗 `flags` を、深度の面 `depth` の装置で読む。
///
/// 実機 (guest/d3d9init.golden、kikizake の d3d9clear): 塗る物の無い旗、深度の面の無い装置の深度、ステンシルの無い形式の
/// ステンシルは D3DERR_INVALIDCALL で何も塗らない。
///
/// # 契約
/// - 拒む: 色も深度も塗らないか、無い深度か、無いステンシル (4) を塗るなら `None` @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9pure::the_default_host_matches_windows)
/// - 後: 色の旗 (1) と深度の旗 (2) @kani(d3d9_clear_flags)
///
/// 篩型で絞らない: 旗はどの値でも (全ての語で定まる)
pub(super) const fn clear_flags(flags: u32, depth: Option<DepthFormat>) -> Option<ClearFlags> {
    let read = ClearFlags { target: flags & 1 != 0, depth: flags & 2 != 0 };
    let stencil = flags & 4 != 0;
    let paintable = match depth {
        Some(format) => !stencil || format.has_stencil(),
        None => !stencil && !read.depth,
    };
    if paintable && (read.target || read.depth || stencil) { Some(read) } else { None }
}

/// 左上が負でなく、空でない矩形。
///
/// # 契約
/// - 拒む: 座標のどれかが負か、幅か高さが正でなければ `None`
/// - 後: 同じ座標の矩形 @kani(d3d9_lock_rects)
///
/// 篩型で絞らない: 座標はどの値でも (全ての語で定まる)
fn filled(rect: &Rect<i32>) -> Option<Rect<u32>> {
    let side = |value: i32| u32::try_from(value).ok();
    let given = Rect { left: side(rect.left)?, top: side(rect.top)?, right: side(rect.right)?, bottom: side(rect.bottom)? };
    (!given.is_empty()).then_some(given)
}

/// 面 (幅 `width`、高さ `height`) に収まる、空でない矩形 (AddDirtyRect)。
///
/// # 契約
/// - 拒む: 左上が負か、右下が面の外か、幅か高さが正でなければ `None`
/// - 後: 同じ座標の矩形 @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9tex::the_default_host_matches_windows) @kani(d3d9_lock_rects)
///
/// 篩型で絞らない: 座標はどの値でも (全ての語で定まる)
pub(super) fn lockable(rect: &Rect<i32>, width: u32, height: u32) -> Option<Rect<u32>> {
    filled(rect).filter(|given| given.right <= width && given.bottom <= height)
}

/// 左上が面 (幅 `width`、高さ `height`) の中にある空でない矩形の、面の中の所 (Lock)。右と下は面の端を越えてよい。
///
/// # 契約
/// - 拒む: 左上が負か面の外か、幅か高さが正でなければ `None`
/// - 後: 右と下を面の端までにした矩形。面に収まる矩形なら [`lockable`] と同じ @test(sake::guests d3d9cube::the_default_host_matches_windows) @kani(d3d9_lock_rects)
///
/// 篩型で絞らない: 座標はどの値でも (全ての語で定まる)
pub(super) fn lock_part(rect: &Rect<i32>, width: u32, height: u32) -> Option<Rect<u32>> {
    filled(rect)?.overlap(Rect { left: 0, top: 0, right: width, bottom: height })
}

/// x87 の制御語 `control` の精度の欄 (8 と 9 の桁) を単精度の 0 にした語。
///
/// # 契約
/// - 後: 精度の欄は 0、他の桁は変わらない @kani(d3d9_single_control)
///
/// 篩型で絞らない: 制御語はどの値でも (全ての語で定まる)
pub(super) const fn single_control(control: u16) -> u16 {
    control & !0x0300
}
