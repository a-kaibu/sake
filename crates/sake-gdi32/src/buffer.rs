//! 他の DLL の描画のバッファ (uxtheme の BeginBufferedPaint) にする、画素のメモリ・ビットマップ・メモリ DC の一組。

use sake_raster::geom::{Point, Size};
use sake_save::Save;
use sake::win::args::{Blend, Coord, Extent, Hdc, RasterOp};
use kome::Resource;

use sake::end::End;
use sake::guest::Va;
use sake::win::api::{TRUE, unsupported};
use crate::cases::Gdi32Case;
use sake::win::ctx::Ctx;
use sake::win::geom::Rect;
use sake::win::{Reply, state};

use super::api::{dib_bits, dib_mapped};
use super::surface::{Depth, Layout, Quad};
use super::{Dib, Gdi, Lent};

/// SRCCOPY。
const SRCCOPY: u32 = 0x00CC_0020;
/// 白黒のバッファの色表 (0 が白、1 が黒。Windows 実機 guest/bufpaint.golden の topdownmono)。
const MONO: [Quad; 2] = [Quad { blue: 0xFF, green: 0xFF, red: 0xFF, reserved: 0 }, Quad { blue: 0, green: 0, red: 0, reserved: 0 }];

/// 描画のバッファ。写せないので、返せるのは一度だけ。
#[derive(Debug, PartialEq, Eq, Save)]
pub struct Buffer {
    /// 画素のメモリの先頭 (返すときに要る)。
    #[save(1)]
    bits: Va,
    /// 画素の並び。
    #[save(2)]
    layout: Layout,
    /// ビットマップを選んだメモリ DC。
    #[save(3)]
    lent: Lent,
}

impl Buffer {
    /// バッファの DC のハンドル。
    ///
    /// # 契約
    /// - 後: ゲストへ渡すハンドル @test(sake::guests bufpaint::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (返すだけ)
    #[must_use]
    pub const fn dc(&self) -> u32 {
        self.lent.handle()
    }

    /// 画素のメモリの先頭。
    ///
    /// # 契約
    /// - 後: 並びの初めの行の番地 @test(sake::guests bufpaint::the_default_host_matches_windows)
    #[must_use]
    pub const fn bits(&self) -> Va {
        self.bits
    }

    /// 画素の並び。
    ///
    /// # 契約
    /// - 後: 幅・高さ・行の順・ビット数 @test(sake::guests bufpaint::the_default_host_matches_windows)
    #[must_use]
    pub const fn layout(&self) -> Layout {
        self.layout
    }
}

/// 画素 0 のバッファを作り、その DC の論理座標の原点を `origin` にする。`height` が負なら上の行から並ぶ。
///
/// # 契約
/// - 前: `depth` は 32 ビットか 1 ビット @caller
/// - 拒む: 大きさの並びを作れなければ `api` の `Unsupported`。場所やオブジェクトが尽きれば `Limit`
/// - 後: 画素のメモリと、そのビットマップを選んだメモリ DC (属性は作ったときのまま、ウィンドウの原点だけが `origin`) @test(sake::guests bufpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素のメモリを確保した後で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (作れなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Point<i32>, Size<i32>, Depth) -> Result<Buffer, End>)]
pub fn open(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, origin: Point<i32>, Size { width, height }: Size<i32>, depth: Depth) -> Result<Buffer, End> {
    let layout = Layout::new(Size { width, height }, depth).ok_or(unsupported(api, Gdi32Case::DibBadSize))?;
    let bits = dib_bits(ctx, layout)?;
    let palette = if depth == Depth::Indexed1 { MONO.to_vec() } else { Vec::new() };
    let mapped = dib_mapped(layout)?.get();
    let lent = ctx.dll_mut().lend(Dib { bits, mapped, layout, palette }).ok_or(End::Limit(Resource::Objects))?;
    ctx.dll_mut().dc_state_mut(lent.dc).ok_or(state("描画のバッファの DC"))?.remap(|map| map.set_origin(sake_raster::gdi::map::Side::Window, origin));
    Ok(Buffer { bits, layout, lent })
}

/// バッファの `area` を、DC `target` の同じ論理座標へ写す。`blend` (BLENDFUNCTION) があれば混ぜる。
///
/// # 契約
/// - 拒む: BitBlt か AlphaBlend の拒む DC と面なら `End`
/// - 後: `area` の画素を SRCCOPY で写すか、AlphaBlend で混ぜる (AlphaBlend が失敗する混ぜ方なら写さない) @test(sake::guests bufpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
///
/// 篩型で絞らない: 座標はどの値でも (描く側が切る)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Buffer, u32, Rect<i32>, Option<u32>) -> Result<(), End>)]
pub fn show(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, buffer: &Buffer, target: u32, area: Rect<i32>, blend: Option<u32>) -> Result<(), End> {
    let (x, y) = (area.left, area.top);
    let (width, height) = area.size();
    let (width, height) = (width.cast_signed(), height.cast_signed());
    let source = buffer.dc();
    let reply = match blend {
        Some(blend) => super::draw::alpha_blend(ctx, api, (Hdc(target), Coord(x), Coord(y), Extent(width), Extent(height), Hdc(source), Coord(x), Coord(y), Extent(width), Extent(height), Blend(blend)))?,
        None => super::draw::bit_blt(ctx, (Hdc(target), Coord(x), Coord(y), Extent(width), Extent(height), Hdc(source), Coord(x), Coord(y), RasterOp(SRCCOPY)))?,
    };
    match reply {
        Reply::Return(TRUE) => Ok(()),
        // 混ぜ方が正しくなければ AlphaBlend は FALSE で何も描かず、EndBufferedPaint はそれを見ない。
        Reply::Return(_) if blend.is_some() => Ok(()),
        Reply::Return(_) | Reply::Return64(_) | Reply::ReturnSingle(_) | Reply::Block(_) | Reply::Ended | Reply::Raise(_) | Reply::Call(_) | Reply::Seh(_) | Reply::Fiber(_) => Err(state("描画のバッファの転送")),
    }
}

/// バッファの DC・ビットマップ・画素のメモリを消す。
///
/// # 契約
/// - 拒む: 画素のメモリを返せなければ `End`
/// - 後: バッファの全てが無い @test(sake::guests bufpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC とビットマップを消した後で止まる
pub fn close(ctx: &mut Ctx<'_, '_, Gdi>, buffer: Buffer) -> Result<(), End> {
    let Buffer { bits, layout: _, lent } = buffer;
    ctx.dll_mut().take_back(&lent);
    ctx.free_pages(bits)
}
