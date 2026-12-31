//! 面の GetDC と ReleaseDC。

use sake_gdi32_core::dc::Lent;
use sake_gdi32_core::state::Dib;
use sake_gdi32_core::surface::{Depth, Layout as GdiLayout, Quad};
use sake_raster::geom::Size;
use sake_raster::surface::plane::Format;
use sake_save::Save;
use sake_winapi::args::{ComObject, Hdc};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::borrow::Surfaces;
use crate::codes::{DD_OK, DDERR_CANTCREATEDC, DDERR_DCALREADYCREATED, DDERR_INVALIDPARAMS, DDERR_NODC};
use crate::device7::broken;
use crate::palette::dc::DC_COLORS;
use crate::planes::Entries;
use crate::transfer::band::pixels_of;

/// PALETTEENTRY (赤・緑・青・フラグ) から GDI の Quad (青・緑・赤・予約) へ。
const fn quad_of(entry: u32) -> Quad {
    let [red, green, blue, flags] = entry.to_le_bytes();
    Quad { blue, green, red, reserved: flags }
}

/// 赤・緑・青を上から並べた 24 ビットの色を、DIB の色へ。
///
/// # 契約
/// - 後: 青・緑・赤と 0 の色 @kani(ddraw_standard_colors_keep_their_channels) @test(sake::guests dddc::the_default_host_matches_windows)
#[must_use]
pub const fn quad_of_rgb(color: u32) -> Quad {
    let [blue, green, red, _] = color.to_le_bytes();
    Quad { blue, green, red, reserved: 0 }
}

/// 面の貸した DC `lent` を、ハンドル `hdc` で返せるか (実機: dddc.golden)。
///
/// # 契約
/// - 拒む: DC を貸していなければ DDERR_NODC、貸していて違うハンドルなら DDERR_INVALIDPARAMS
/// - 後: `Ok` なら `hdc` は貸した DC @kani(ddraw_returnable_dc) @test(sake::guests dddc::the_default_host_matches_windows)
pub const fn returnable(lent: Option<u32>, hdc: u32) -> Result<(), u32> {
    match lent {
        None => Err(DDERR_NODC),
        Some(dc) if dc != hdc => Err(DDERR_INVALIDPARAMS),
        Some(_) => Ok(()),
    }
}

/// GetDC と ReleaseDC の頼み。
#[derive(Debug)]
pub enum DcAsk {
    /// 面の画素を描く先にするメモリ DC を借りる。
    Lend(Box<Dib>),
    /// 借りた DC を返す。
    Return(Lent),
    /// 面が排他の協調レベルの主面なら、画素を画面へ見せる。
    Present(u32),
}

/// 頼みの答え。
#[derive(Debug)]
pub enum DcTold {
    /// 借りた DC。
    Lent(Lent),
    /// 返したか、見せた。
    Done,
}

impl Ask for DcAsk {
    type Reply = DcTold;
}

/// 面の画素を描く先にする DC の中身。
fn dib_of(state: &mut Surfaces<'_>, this: u32) -> Result<Result<Dib, u32>, Halt> {
    let current = state.table.surface(this)?;
    let pixels = pixels_of(current)?;
    // 実機: DuplicateSurface の写しは DC を開けない。
    if !current.owns_backing {
        return Ok(Err(DDERR_CANTCREATEDC));
    }
    // 実機: もう DC が開いていれば DDERR_DCALREADYCREATED (dddc.golden の dc-twice)。
    if current.dc.is_some() {
        return Ok(Err(DDERR_DCALREADYCREATED));
    }
    let plane = current.plane;
    let palette = current.palette;
    let depth = match plane.format() {
        Format::Rgb32 | Format::Argb32 => Depth::Rgb32,
        Format::Rgb24 => Depth::Rgb24,
        Format::Rgb555 | Format::Argb1555 => Depth::Rgb555,
        Format::Rgb565 => Depth::Rgb565,
        Format::Indexed8 => Depth::Indexed8,
        // 実機: GDI の描かない形式は DC を開けない (guest/ddblocks.golden)。
        Format::Argb4444 | Format::Raw(_) => return Ok(Err(DDERR_CANTCREATEDC)),
    };
    let layout = GdiLayout::borrowed(Size { width: plane.width(), height: plane.height() }, depth, plane.pitch()).ok_or(broken("面の並び"))?;
    // 8 ビット: 付けた色表か、付けていなければ標準の色を写す。
    let colors = match (depth, palette) {
        (Depth::Indexed8, Some(palette)) => {
            let Entries::Colors(table) = &state.table.palette_mut(palette)?.entries else { return Err(broken("256 色でない色表を付けた面")) };
            table.iter().map(|entry| quad_of(u32::from_le_bytes(*entry))).collect()
        }
        (Depth::Indexed8, None) => DC_COLORS.iter().map(|color| quad_of_rgb(*color)).collect(),
        (Depth::Rgb32 | Depth::Rgb555 | Depth::Rgb565 | Depth::Rgb24 | Depth::Indexed1 | Depth::Indexed4, _) => Vec::new(),
    };
    Ok(Ok(Dib { bits: Va::new(pixels), mapped: plane.bytes(), layout, palette: colors }))
}

/// IDirectDrawSurface::GetDC。
///
/// # 契約
/// - 拒む: 面でない、主面 (画素を持たない)、書けない出力先なら扱わない使い方
/// - 後: DuplicateSurface の写しは DDERR_CANTCREATEDC、もう DC が開いていれば DDERR_DCALREADYCREATED。面の画素のメモリを描く先にするメモリ DC (面の幅・高さ・行の幅・形式、8 ビットなら付けた色表か標準のパレット) を作り、そのハンドルを書いて DD_OK。DC の描画は面のメモリに直に届く @test(sake::guests ddcopies::the_default_host_matches_windows) @test(sake::guests dddc::the_default_host_matches_windows)
/// - 順序: DC を作ってから番地を書き、最後に面の印を付ける
pub struct GetDc;

/// GetDC の DC を待つ間に持つもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Opening {
    this: u32,
    out: Va,
}

impl Operation for GetDc {
    type Args = (ComObject, Va);
    type State<'a> = Surfaces<'a>;
    type Ask = DcAsk;
    type Next = Opening;

    fn start(mut state: Surfaces<'_>, (this, out): Self::Args) -> Result<Step<DcAsk, Opening>, Halt> {
        Ok(match dib_of(&mut state, this.0)? {
            Ok(dib) => Step::Ask(DcAsk::Lend(Box::new(dib)), Opening { this: this.0, out }),
            Err(error) => Step::Done(Answer::new(error)),
        })
    }

    fn resume(mut state: Surfaces<'_>, Opening { this, out }: Opening, told: DcTold) -> Result<Step<DcAsk, Opening>, Halt> {
        let DcTold::Lent(dc) = told else { return Err(broken("DC を借りる続きに別の答えが届いた")) };
        state.put(out, &dc.handle().to_le_bytes())?;
        state.table.surface_mut(this)?.dc = Some(dc);
        Ok(Step::Done(Answer::new(DD_OK)))
    }
}

/// IDirectDrawSurface::ReleaseDC。
///
/// # 契約
/// - 後: DC を開いていなければ DDERR_NODC、開いていて違うハンドルなら DDERR_INVALIDPARAMS。DC を返し (画素のメモリは面のものなので解放しない)、一意さの数を一つ増やし、主面なら見せ直して DD_OK @test(sake::guests ddunique::the_default_host_matches_windows)
pub struct ReleaseDc;

impl Operation for ReleaseDc {
    type Args = (ComObject, Hdc);
    type State<'a> = Surfaces<'a>;
    type Ask = DcAsk;
    type Next = Option<u32>;

    fn start(state: Surfaces<'_>, (this, hdc): Self::Args) -> Result<Step<DcAsk, Option<u32>>, Halt> {
        let current = state.table.surface_mut(this.0)?;
        if let Err(error) = returnable(current.dc.as_ref().map(Lent::handle), hdc.0) {
            return Ok(Step::Done(Answer::new(error)));
        }
        let lent = current.dc.take().ok_or(broken("確かめた DC が無い"))?;
        current.rewritten();
        Ok(Step::Ask(DcAsk::Return(lent), Some(this.0)))
    }

    fn resume(_: Surfaces<'_>, present: Option<u32>, _: DcTold) -> Result<Step<DcAsk, Option<u32>>, Halt> {
        Ok(match present {
            Some(surface) => Step::Ask(DcAsk::Present(surface), None),
            None => Step::Done(Answer::new(DD_OK)),
        })
    }
}
