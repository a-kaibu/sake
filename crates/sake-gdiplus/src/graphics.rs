//! GDI+ の描く先 (GpGraphics) の状態と、その関数の表。関数は、作る・消す (`create`)、設定を読む (`getters`)・替える (`setters`)、
//! 保存と入れ物 (`states`)、ワールド変換 (`world`) に分けて置く。
//!
//! 作れなかったときの他は、どの関数も最後のエラーを変えない (guest/gdipgfx.golden)。

use sake_save::Save;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use crate::Gdiplus;
use sake_gdiplus_rules::matrix::Matrix;
use sake_gdiplus_rules::clip::Area;
use sake_gdiplus_rules::page::Page;
use sake_gdiplus_rules::states::Stack;
use crate::objects;
use crate::status::{Answer, Status};

mod create;
mod getters;
mod setters;
mod states;
mod world;

use create::{create_from_dc, create_from_window, delete_graphics, flush, get_image_graphics_context};
use getters::{get_compositing_mode, get_compositing_quality, get_interpolation_mode, get_page_scale, get_page_unit, get_rendering_origin, get_smoothing_mode, get_text_contrast, get_text_rendering_hint};
use setters::{set_compositing_mode, set_compositing_quality, set_interpolation_mode, set_page_scale, set_page_unit, set_rendering_origin, set_smoothing_mode, set_text_contrast, set_text_rendering_hint};
use states::{save_graphics, begin_container, begin_rect_container, begin_rect_container_i, restore_graphics, end_container};
use world::{get_world_transform, set_world_transform, multiply_world_transform, reset_world_transform, rotate_world_transform, scale_world_transform, translate_world_transform};

/// 描く先の関数。
pub static APIS: [Api; 36] = [
    api!(Gdiplus, "GdipGetWorldTransform", get_world_transform),
    api!(Gdiplus, "GdipMultiplyWorldTransform", multiply_world_transform),
    api!(Gdiplus, "GdipResetWorldTransform", reset_world_transform),
    api!(Gdiplus, "GdipRotateWorldTransform", rotate_world_transform),
    api!(Gdiplus, "GdipScaleWorldTransform", scale_world_transform),
    api!(Gdiplus, "GdipSetWorldTransform", set_world_transform),
    api!(Gdiplus, "GdipTranslateWorldTransform", translate_world_transform),
    api!(Gdiplus, "GdipBeginContainer", begin_rect_container),
    api!(Gdiplus, "GdipBeginContainer2", begin_container),
    api!(Gdiplus, "GdipBeginContainerI", begin_rect_container_i),
    api!(Gdiplus, "GdipEndContainer", end_container),
    api!(Gdiplus, "GdipRestoreGraphics", restore_graphics),
    api!(Gdiplus, "GdipSaveGraphics", save_graphics),
    api!(Gdiplus, "GdipCreateFromHDC", create_from_dc),
    api!(Gdiplus, "GdipCreateFromHWND", create_from_window),
    api!(Gdiplus, "GdipDeleteGraphics", delete_graphics),
    api!(Gdiplus, "GdipFlush", flush),
    api!(Gdiplus, "GdipGetCompositingMode", get_compositing_mode),
    api!(Gdiplus, "GdipGetCompositingQuality", get_compositing_quality),
    api!(Gdiplus, "GdipGetImageGraphicsContext", get_image_graphics_context),
    api!(Gdiplus, "GdipGetInterpolationMode", get_interpolation_mode),
    api!(Gdiplus, "GdipGetPageScale", get_page_scale),
    api!(Gdiplus, "GdipGetPageUnit", get_page_unit),
    api!(Gdiplus, "GdipGetRenderingOrigin", get_rendering_origin),
    api!(Gdiplus, "GdipGetSmoothingMode", get_smoothing_mode),
    api!(Gdiplus, "GdipGetTextContrast", get_text_contrast),
    api!(Gdiplus, "GdipGetTextRenderingHint", get_text_rendering_hint),
    api!(Gdiplus, "GdipSetCompositingMode", set_compositing_mode),
    api!(Gdiplus, "GdipSetCompositingQuality", set_compositing_quality),
    api!(Gdiplus, "GdipSetInterpolationMode", set_interpolation_mode),
    api!(Gdiplus, "GdipSetPageScale", set_page_scale),
    api!(Gdiplus, "GdipSetPageUnit", set_page_unit),
    api!(Gdiplus, "GdipSetRenderingOrigin", set_rendering_origin),
    api!(Gdiplus, "GdipSetSmoothingMode", set_smoothing_mode),
    api!(Gdiplus, "GdipSetTextContrast", set_text_contrast),
    api!(Gdiplus, "GdipSetTextRenderingHint", set_text_rendering_hint),
];

/// 描いた画素の行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Target {
    /// 絵のポインタ。
    #[save(1)]
    Image(#[save(1)] u32),
    /// GDI の DC。
    #[save(2)]
    Dc(#[save(1)] u32),
    /// ウィンドウ。0 は画面。
    #[save(3)]
    Window(#[save(1)] u32),
}

/// 描く先。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(crate) struct Graphics {
    /// 画素の行き先。
    #[save(1)]
    pub(super) target: Target,
    /// 長さの単位と倍率。
    #[save(2)]
    pub(super) page: Page,
    /// 色の混ぜ方の質 (`CompositingQuality`)。
    #[save(3)]
    pub(super) quality: u32,
    /// 補間の仕方 (`InterpolationMode`)。3 から 7。
    #[save(4)]
    pub(super) interpolation: u32,
    /// 縁の滑らかさ (`SmoothingMode`)。3 から 5。
    #[save(5)]
    pub(super) smoothing: u32,
    /// 文字の滑らかさ (`TextRenderingHint`)。0 から 5。
    #[save(6)]
    pub(super) hint: u32,
    /// 文字の濃さの強め方 (`TextContrast`)。0 から 12。
    #[save(7)]
    pub(super) contrast: u32,
    /// 網かけと誤差の散らしの原点。
    #[save(8)]
    pub(super) origin: [u32; 2],
    /// 保存した設定と、開いている入れ物。
    #[save(9, absent = Stack::default())]
    states: Stack<Settings>,
    /// ワールド変換。
    #[save(10, absent = Matrix::IDENTITY)]
    pub(super) world: Matrix,
    /// 切り抜きの領域 (装置の画素)。
    #[save(11, absent = Area::everything())]
    pub(super) clip: Area,
    /// 開いている入れ物の外の切り抜き。`clip` と重ねて描く。
    #[save(12, absent = Area::everything())]
    pub(super) outer: Area,
    /// 開いている入れ物の外の変換 (移動は画素)。
    #[save(13, absent = Matrix::IDENTITY)]
    base: Matrix,
    /// 合成の仕方 (`CompositingMode`)。1 (SourceCopy) は筆の色で置き換える。
    #[save(14, absent = 0)]
    pub(super) mode: u32,
    /// 作ったときの DC の切り抜き。後で DC に選ぶ切り抜きは、描くのにも見える範囲にも効かない。
    #[save(15, absent = Area::everything())]
    pub(super) device: Area,
}

/// 保存と入れ物が覚えて戻す設定。描く関数もこれを読む。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Settings {
    /// 長さの単位と倍率。
    #[save(1)]
    pub(super) page: Page,
    /// 色の混ぜ方の質 (`CompositingQuality`)。
    #[save(2)]
    pub(super) quality: u32,
    /// 補間の仕方 (`InterpolationMode`)。
    #[save(3)]
    pub(super) interpolation: u32,
    /// 縁の滑らかさ (`SmoothingMode`)。
    #[save(4)]
    pub(super) smoothing: u32,
    /// 文字の滑らかさ (`TextRenderingHint`)。
    #[save(5)]
    pub(super) hint: u32,
    /// 文字の濃さの強め方 (`TextContrast`)。
    #[save(6)]
    pub(super) contrast: u32,
    /// 網かけと誤差の散らしの原点。
    #[save(7)]
    pub(super) origin: [u32; 2],
    /// ワールド変換。
    #[save(8, absent = Matrix::IDENTITY)]
    pub(super) world: Matrix,
    /// 切り抜きの領域。
    #[save(9, absent = Area::everything())]
    pub(super) clip: Area,
    /// 開いている入れ物の外の切り抜き。
    #[save(10, absent = Area::everything())]
    pub(super) outer: Area,
    /// 開いている入れ物の外の変換 (移動は画素)。
    #[save(11, absent = Matrix::IDENTITY)]
    base: Matrix,
    /// 合成の仕方 (`CompositingMode`)。
    #[save(12, absent = 0)]
    pub(super) mode: u32,
}

impl Settings {
    /// 描くのに使う変換 (移動は長さの単位)。
    pub(super) fn placing(&self) -> Matrix {
        self.world.under(&self.base, self.page.dots())
    }

    /// 描いてよい画素。
    pub(super) fn seen(&self) -> Area {
        self.outer.met(&self.clip)
    }
}

impl Graphics {
    /// 始めの設定の描く先。
    ///
    /// # 契約
    /// - 後: 単位は Display、倍率は 1、補間は Bilinear、縁は滑らかにせず、コントラストは 4、他は 0 @test(sake::guests gdipgfx::the_default_host_matches_windows)
    pub(super) fn on(target: Target) -> Graphics {
        Graphics { target, page: Page::FIRST, quality: 0, interpolation: 3, smoothing: 3, hint: 0, contrast: 4, origin: [0, 0], states: Stack::new(), world: Matrix::IDENTITY, clip: Area::everything(), outer: Area::everything(), base: Matrix::IDENTITY, mode: 0, device: Area::everything() }
    }

    /// 今の設定。
    pub(super) fn settings(&self) -> Settings {
        let Graphics { page, quality, interpolation, smoothing, hint, contrast, origin, world, base, mode, .. } = *self;
        Settings { page, quality, interpolation, smoothing, hint, contrast, origin, world, clip: self.clip.clone(), outer: self.outer.clone(), base, mode }
    }

    /// 設定を `held` にする。
    fn take(&mut self, held: Settings) {
        let Settings { page, quality, interpolation, smoothing, hint, contrast, origin, world, clip, outer, base, mode } = held;
        self.mode = mode;
        (self.world, self.clip, self.outer, self.base) = (world, clip, outer, base);
        (self.page, self.quality, self.interpolation, self.smoothing) = (page, quality, interpolation, smoothing);
        (self.hint, self.contrast, self.origin) = (hint, contrast, origin);
    }

    /// 描くのに使う変換 (移動は長さの単位)。
    pub(super) fn placing(&self) -> Matrix {
        self.world.under(&self.base, self.page.dots())
    }

}

/// ポインタ `graphics` の描く先の設定を `change` で替える。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`objects::held_mut`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter、`change` が拒めばその状態、他は Ok @test(sake::guests gdipgfx::the_default_host_matches_windows)
#[flux_rs::spec(fn<F>(&mut Ctx<Gdiplus>, &str, u32, F) -> Result<Reply, End>)]
fn adjust<F: FnOnce(&mut Graphics) -> Result<(), Status>>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, graphics: u32, change: F) -> Result<Reply, End> {
    let mut changed = match objects::held_object::<Graphics>(ctx, api, graphics)? {
        Ok(held) => held,
        Err(status) => return Ok(status.reply()),
    };
    if let Err(status) = change(&mut changed) {
        return Ok(status.reply());
    }
    match objects::held_mut::<Graphics>(ctx, api, graphics)? {
        Ok(held) => {
            *held = changed;
            Ok(Status::Ok.reply())
        }
        Err(status) => Ok(status.reply()),
    }
}

