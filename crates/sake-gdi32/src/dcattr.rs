//! DC の残りの属性 (gdi32 の `SetICMMode`・`GetDCOrgEx`。色と向きを置いて読む関数は `sake_gdi32_core::dc::calls`)、スレッドの束ねる数 (`GdiSetBatchLimit`・`GdiGetBatchLimit`)、ビットマップの覚え書きの大きさ
//! (`SetBitmapDimensionEx`・`GetBitmapDimensionEx`)。
//!
//! 全て Windows 実機 (guest/dcattr.golden と guest/gdifault.golden) で測った。
//! - 色と向き: 値を確かめずに覚えて前の値を返す。SaveDC で一緒に積む。NULL・消した DC・DC でないハンドルは
//!   ERROR_INVALID_PARAMETER で 0xFFFFFFFF (SetLayout の NULL だけは ERROR_INVALID_HANDLE)。
//! - DC_BRUSH と DC_PEN は、選んだときでなく描くときの DC の色で描く。色の読み方は [`super::colorref::ColorRef::color`]。
//! - 束ねる数: 初めは 20。1 から 20 はその数、0 は 20 にして前の数を返す。20 より大きければ変えずに 0。
//!
//! 処理は [`sake_gdi32_core::icm`] と [`sake_gdi32_core::extras`]。ここは表の行と、Gdi の表の結び付け。

#[cfg(kani)]
mod proofs;

use kome::ThreadId;
use sake_num::{Absent, OrAbsent};
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_gdi32_core::dc::calls;
use sake_gdi32_core::extras::{self, Extras, Kept};
use sake_gdi32_core::icm::{self, Managed, Management};
use super::attrs::dcs;
use super::colorspace::Transform;
use super::pen::Pen;
use super::windowed::Pane;
use super::{Brush, DcState, Gdi, Hgdi, Object, Surface, stock};
use crate::cases::Gdi32Case;

/// DC の残りの属性の関数。
pub static APIS: [Api; 12] = [
    api!(Gdi32, "SetDCBrushColor", pure(dcs) calls::set_dc_brush_color),
    api!(Gdi32, "GetDCBrushColor", pure(dcs) calls::get_dc_brush_color),
    api!(Gdi32, "SetDCPenColor", pure(dcs) calls::set_dc_pen_color),
    api!(Gdi32, "GetDCPenColor", pure(dcs) calls::get_dc_pen_color),
    api!(Gdi32, "SetLayout", pure(dcs) calls::set_layout),
    api!(Gdi32, "GetLayout", pure(dcs) calls::get_layout),
    api!(Gdi32, "SetICMMode", narrow pure(management) icm::set_icm_mode),
    api!(Gdi32, "GetDCOrgEx", narrow pure(extras) extras::get_dc_org_ex),
    api!(Gdi32, "GdiSetBatchLimit", narrow pure(extras) extras::gdi_set_batch_limit),
    api!(Gdi32, "GdiGetBatchLimit", narrow pure(extras) extras::gdi_get_batch_limit),
    api!(Gdi32, "SetBitmapDimensionEx", narrow pure(extras) extras::set_bitmap_dimension_ex),
    api!(Gdi32, "GetBitmapDimensionEx", narrow pure(extras) extras::get_bitmap_dimension_ex),
];

/// DC_BRUSH の番号。
const DC_BRUSH: u32 = 18;
/// DC_PEN の番号。
const DC_PEN: u32 = 19;
/// 既定の色空間の番号。
const COLOR_SPACE: u32 = 20;

/// DC が作られたときに選ばれている色空間。
pub(super) const fn default_color_space() -> Hgdi {
    stock(COLOR_SPACE)
}

/// DC の状態が、画素への効き目を測っていない描画の設定か。
///
/// # 契約
/// - 後: [`sake_gdi32_core::canvas::undrawable`] の答え @kani(gdi_undrawable)
pub(super) fn undrawable(dc: &DcState) -> Option<Gdi32Case> {
    sake_gdi32_core::canvas::undrawable(dc, default_color_space())
}

impl Gdi {
    /// ブラシの中身。選んだブラシを読む口は [`Gdi::brush_on`] だけなので、このファイルの外からは呼べない。
    ///
    /// # 契約
    /// - 拒む: ブラシでなければ `None`
    /// - 後: ブラシ @test(the_gdi_scenario_matches_windows)
    fn brush(&self, handle: Hgdi) -> Option<Brush> {
        match self.objects.get(&handle) {
            Some(Object::Brush(brush)) => Some(*brush),
            _ => None,
        }
    }

    /// ハンドルのペンの中身。選んだペンを読む口は [`Gdi::pen_on`] だけなので、このファイルの外からは呼べない。
    ///
    /// # 契約
    /// - 後: ペンなら中身。違うものか無ければ `None` @test(sake::guests gdiline::the_default_host_matches_windows)
    fn pen(&self, handle: Hgdi) -> Option<Pen> {
        match self.objects.get(&handle) {
            Some(Object::Pen(pen)) => Some(*pen),
            _ => None,
        }
    }

    /// DC の状態 `dc` で描くときのブラシ `handle`。DC_BRUSH は DC のブラシの色の単色。
    ///
    /// # 契約
    /// - 拒む: ブラシでなければ `None`
    /// - 後: DC_BRUSH なら `dc` のブラシの色の単色、他のブラシはそのまま @test(sake::guests dcattr::the_default_host_matches_windows)
    pub(super) fn brush_on(&self, dc: &DcState, handle: Hgdi) -> Option<Brush> {
        if handle == stock(DC_BRUSH) {
            return Some(Brush::Solid(dc.attributes.brush_color()));
        }
        self.brush(handle)
    }

    /// 赤・緑・青の印の色の、単色のブラシ `handle` の色。
    ///
    /// # 契約
    /// - 拒む: ブラシでないか単色でないか、番号の色か、DC ごとに色の変わる DC_BRUSH なら `None`
    /// - 後: ブラシの色 @test(sake::guests japan::wizpaint::the_japanese_host_matches_windows)
    #[flux_rs::spec(fn(&Gdi, Hgdi) -> Option<super::surface::Rgb>)]
    #[must_use]
    pub fn plain_brush(&self, handle: Hgdi) -> Option<super::surface::Rgb> {
        match self.brush(handle) {
            Some(Brush::Solid(color)) if handle != stock(DC_BRUSH) => color.plain(),
            Some(_) | None => None,
        }
    }

    /// 色空間 `space` を選んでいる DC `dc` を ON にするときの様子。
    ///
    /// # 契約
    /// - 後: DIB セクションを選んでいれば `Section`、一度 ON にできていれば `Before`、他は色空間の変換の作り方 @test(sake::guests dcattr::the_default_host_matches_windows) @test(sake::guests colorspw::the_default_host_matches_windows)
    fn managed_on(&self, dc: Hgdi, space: Hgdi) -> Managed {
        if self.dc_ref(dc).and_then(|state| self.dib_of(state)).is_some() {
            return Managed::Section;
        }
        if self.managed.contains(&dc) {
            return Managed::Before;
        }
        // 選んでいる間は消せないので、色空間は在る (guest/colorsp.golden の held.*)。
        Managed::First(self.color_space(space).map(|found| found.transform(space == default_color_space())).absent(Absent::NotFound, Transform::Unmeasured))
    }

    /// DC の状態 `dc` で描くときの、選んでいるペン。DC_PEN は DC のペンの色。
    ///
    /// # 契約
    /// - 拒む: ペンが無ければ `None`
    /// - 後: DC_PEN なら `dc` のペンの色のペン、他のペンはそのまま @test(sake::guests dcattr::the_default_host_matches_windows)
    pub(super) fn pen_on(&self, dc: &DcState) -> Option<Pen> {
        let mut pen = self.pen(dc.pen.handle())?;
        if dc.pen.handle() == stock(DC_PEN) {
            pen.color = dc.attributes.pen_color();
        }
        Some(pen)
    }
}

/// SetICMMode の借りる状態。
fn management<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> &'a mut dyn Management {
    ctx.dll_mut()
}

/// 原点と束ねる数と覚え書きの大きさの借りる状態。
fn extras<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Extras<'a> {
    let process = ctx.core().process;
    let thread = ctx.thread();
    let (gdi, _, _, env) = ctx.layers();
    Extras { kept: gdi, guest: Guest::new(env, process), thread }
}

impl Management for Gdi {
    fn mode(&self, dc: Hgdi) -> Option<(u32, Hgdi)> {
        self.dc_ref(dc).map(|state| (state.attributes.icm(), state.attributes.color_space()))
    }

    fn managed_on(&self, dc: Hgdi, space: Hgdi) -> Managed {
        Gdi::managed_on(self, dc, space)
    }

    fn set_mode(&mut self, dc: Hgdi, mode: u32) {
        if let Some(current) = self.dc_state_mut(dc) {
            current.attributes.set_icm(mode);
        }
    }

    fn keep_transform(&mut self, dc: Hgdi, kept: bool) {
        if kept {
            self.managed.insert(dc);
        } else {
            self.managed.remove(&dc);
        }
    }

    fn first_profile_name(&mut self) -> bool {
        !std::mem::replace(&mut self.profile_named, true)
    }
}

impl Kept for Gdi {
    fn surface(&self, dc: Hgdi) -> Option<Surface> {
        self.dc_ref(dc).map(DcState::surface)
    }

    fn origin(&self, pane: Pane) -> Option<(i32, i32)> {
        self.windows.origin(pane)
    }

    fn batch(&self, thread: ThreadId) -> Option<u32> {
        self.batches.get(&thread).copied()
    }

    fn set_batch(&mut self, thread: ThreadId, limit: u32) {
        self.batches.insert(thread, limit);
    }

    fn is_bitmap(&self, bitmap: Hgdi) -> bool {
        matches!(self.get(bitmap), Some(Object::Bitmap(..)))
    }

    fn dimension(&self, bitmap: Hgdi) -> Option<[i32; 2]> {
        self.dimensions.get(&bitmap).copied()
    }

    fn set_dimension(&mut self, bitmap: Hgdi, size: [i32; 2]) {
        self.dimensions.insert(bitmap, size);
    }
}
