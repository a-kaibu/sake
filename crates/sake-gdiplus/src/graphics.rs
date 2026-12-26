//! GDI+ の描く先 (GpGraphics) を作る・消す関数と、描き方の設定の 21 個の関数。
//!
//! 作れなかったときの他は、どの関数も最後のエラーを変えない (guest/gdipgfx.golden)。


use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use crate::cases::GdiplusCase;
use sake::win::args::{Coord, EnumNumber, GpGraphics, GpImage, GpMatrix, Hdc, Number};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::Gdiplus;
use sake_gdiplus_rules::matrix::{Matrix, Order};
use sake_gdiplus_rules::clip::Area;
use sake_gdiplus_rules::page::{Page, Unit};
use sake_gdiplus_rules::states::{Kind, Stack};
use crate::image;
use crate::needs;
use crate::objects;
use sake_vector::real::Real;
use crate::status::{Answer, Status};
use sake::win::args::Hwnd;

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
    ///
    /// 篩型で絞らない: 整数を受け取らない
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

    /// 今の設定を番号 `id` で保存する。
    pub(super) fn save(&mut self, id: u32) {
        let held = self.settings();
        self.states.push(id, Kind::Saved, held);
    }

    /// 番号 `id` の入れ物を開ける。中は描き方を始めの設定にする。描く先と原点は外のまま。中の切り抜きは限り無しで、外の切り抜きと重ねて描く。
    /// 外の変換は中の描画に掛かり続ける。
    ///
    /// # 契約
    /// - 後: 単位と倍率と描き方は [`Graphics::on`] のもので、原点は変わらない @test(sake::guests gdipstate::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも
    pub(super) fn open(&mut self, id: u32) {
        let base = self.world.contained(&self.base, self.page.dots());
        self.open_under(id, base);
    }

    /// 番号 `id` の入れ物を、外の変換 (移動は画素) を `base` にして開ける。
    fn open_under(&mut self, id: u32, base: Matrix) {
        let held = self.settings();
        let (outer, origin) = (held.seen(), held.origin);
        self.states.push(id, Kind::Contained, held);
        let fresh = Graphics::on(self.target).settings();
        self.take(Settings { origin, outer, ..fresh });
        self.base = base;
    }

    /// 番号 `id` の `kind` の積みを戻す。無ければ何も起きない。
    pub(super) fn close(&mut self, id: u32, kind: Kind) {
        if let Some(held) = self.states.pop(id, kind) {
            self.take(held);
        }
    }

    /// 補間の仕方を替える。
    ///
    /// # 契約
    /// - 拒む: 番号が範囲の外なら InvalidParameter
    /// - 後: 直した番号を持つ @test(sake::guests gdipgfx::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はゲストの値でどの値でも
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Status>)]
    const fn set_interpolation(&mut self, value: u32) -> Result<(), Status> {
        self.interpolation = match value {
            0 | 1 => 3,
            2 => 7,
            3..=7 => value,
            8.. => return Err(Status::InvalidParameter),
        };
        Ok(())
    }

    /// 縁の滑らかさを替える。
    ///
    /// # 契約
    /// - 拒む: 番号が範囲の外なら InvalidParameter
    /// - 後: 直した番号を持つ @test(sake::guests gdipgfx::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はゲストの値でどの値でも
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Status>)]
    const fn set_smoothing(&mut self, value: u32) -> Result<(), Status> {
        self.smoothing = match value {
            0 | 1 => 3,
            2 => 4,
            3..=5 => value,
            6.. => return Err(Status::InvalidParameter),
        };
        Ok(())
    }

    /// 文字の滑らかさを替える。
    ///
    /// # 契約
    /// - 拒む: 番号が範囲の外なら InvalidParameter
    /// - 後: その番号を持つ @test(sake::guests gdipgfx::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はゲストの値でどの値でも
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Status>)]
    const fn set_hint(&mut self, value: u32) -> Result<(), Status> {
        if value > 5 {
            return Err(Status::InvalidParameter);
        }
        self.hint = value;
        Ok(())
    }

    /// 文字の濃さの強め方を替える。
    ///
    /// # 契約
    /// - 拒む: 12 より大きければ InvalidParameter
    /// - 後: その値を持つ @test(sake::guests gdipstr::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 値はゲストの値でどの値でも
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Status>)]
    const fn set_contrast(&mut self, value: u32) -> Result<(), Status> {
        if value > 12 {
            return Err(Status::InvalidParameter);
        }
        self.contrast = value;
        Ok(())
    }

    /// 長さの単位を替える。
    ///
    /// # 契約
    /// - 拒む: 番号が範囲の外なら InvalidParameter
    /// - 後: その番号の単位を持つ @test(sake::guests gdipgfx::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はゲストの値でどの値でも
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Status>)]
    fn set_unit(&mut self, value: u32) -> Result<(), Status> {
        self.page.unit = Unit::of(value).ok_or(Status::InvalidParameter)?;
        Ok(())
    }

    /// 倍率を替える。
    ///
    /// # 契約
    /// - 拒む: [`Page::accepts`] の拒む倍率なら InvalidParameter
    /// - 後: その倍率を持つ @test(sake::guests gdipgfx::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 倍率はゲストの値でどの値でも
    #[flux_rs::spec(fn(&mut Self, Real) -> Result<(), Status>)]
    const fn set_scale(&mut self, value: Real) -> Result<(), Status> {
        if !Page::accepts(value) {
            return Err(Status::InvalidParameter);
        }
        self.page.scale = value;
        Ok(())
    }
}

/// ポインタ `graphics` の描く先の設定を `change` で替える。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`objects::held_mut`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter、`change` が拒めばその状態、他は Ok @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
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

/// `GdipCreateFromHDC(DC, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::give_object`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter。DC でなければ NULL を書いて OutOfMemory で、GDI のハンドルでもなければ (NULL も) 最後のエラーは ERROR_INVALID_HANDLE。他は始めの設定の描く先のポインタを書いて Ok @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Hdc, Va)) -> Result<Reply, End>)]
fn create_from_dc(ctx: &mut Ctx<'_, '_, Gdiplus>, (dc, out): (Hdc, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreateFromHDC";
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    match needs::is_dc(ctx, dc.0) {
        Some(true) => {
            let device = needs::program_clip(ctx, dc.0);
            return objects::give_object(ctx, API, Graphics { device, ..Graphics::on(Target::Dc(dc.0)) }, out);
        }
        Some(false) => {}
        None => ctx.set_last_error(WinError::INVALID_HANDLE)?,
    }
    objects::give_nothing(ctx, Status::OutOfMemory, out)
}

/// `GdipCreateFromHWND(ウィンドウ, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::give_object`] と [`needs::absent_window`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter。無いウィンドウなら NULL を書いて OutOfMemory で、最後のエラーは ERROR_INVALID_WINDOW_HANDLE。他 (NULL なら画面) は始めの設定の描く先のポインタを書いて Ok @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Hwnd, Va)) -> Result<Reply, End>)]
fn create_from_window(ctx: &mut Ctx<'_, '_, Gdiplus>, (window, out): (Hwnd, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreateFromHWND";
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    if window.0 == 0 || needs::has_window(ctx, window.0) {
        return objects::give_object(ctx, API, Graphics::on(Target::Window(window.0)), out);
    }
    let error = needs::absent_window(ctx, window.0)?;
    ctx.set_last_error(error)?;
    objects::give_nothing(ctx, Status::OutOfMemory, out)
}

/// `GdipDeleteGraphics(描く先)`。
///
/// # 契約
/// - 拒む: [`objects::discard_object`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter、他は消して Ok。元の絵や DC は残る @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics,)) -> Result<Reply, End>)]
fn delete_graphics(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics,): (GpGraphics,)) -> Result<Reply, End> {
    objects::discard_object::<Graphics>(ctx, "GdipDeleteGraphics", graphics.0)
}

/// `GdipFlush(描く先, 待ち方)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter、他は待ち方の番号によらず Ok。描いたものは呼ぶ前から絵にある @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, EnumNumber)) -> Result<Reply, End>)]
fn flush(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, _intention): (GpGraphics, EnumNumber)) -> Result<Reply, End> {
    let held = objects::held_object::<Graphics>(ctx, "GdipFlush", graphics.0)?;
    Ok(match held {
        Ok(_) => Status::Ok,
        Err(status) => status,
    }
    .reply())
}

/// `GdipGetCompositingMode(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::tell`] の拒むもの
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は合成の仕方を書いて Ok @test(sake::guests gdipmode::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va)) -> Result<Reply, End>)]
fn get_compositing_mode(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, out): (GpGraphics, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetCompositingMode", graphics.0, out, |held: &Graphics| Ok(held.mode))
}

/// `GdipSetCompositingMode(描く先, 合成の仕方)`。
///
/// # 契約
/// - 拒む: [`adjust`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter。合成の仕方は、どの番号も持って Ok @test(sake::guests gdipmode::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, EnumNumber)) -> Result<Reply, End>)]
fn set_compositing_mode(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, value): (GpGraphics, EnumNumber)) -> Result<Reply, End> {
    adjust(ctx, "GdipSetCompositingMode", graphics.0, |held| {
        held.mode = value.0;
        Ok(())
    })
}

/// `GdipGetCompositingQuality(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::tell`] の拒むもの
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は色の混ぜ方の質を書いて Ok @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va)) -> Result<Reply, End>)]
fn get_compositing_quality(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, out): (GpGraphics, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetCompositingQuality", graphics.0, out, |held: &Graphics| Ok(held.quality))
}

/// `GdipGetImageGraphicsContext(絵, 出力先)`。
///
/// # 契約
/// - 拒む: [`image::paintable`] と [`objects::give_object`] の拒むもの
/// - 後: 絵か出力先が NULL なら InvalidParameter で出力先に触れない。描けない色の並びなら NULL を書いて OutOfMemory、他は始めの設定の描く先のポインタを書いて Ok。絵を貸し出していても、描く先が既にあってもよい @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, Va)) -> Result<Reply, End>)]
fn get_image_graphics_context(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, out): (GpImage, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetImageGraphicsContext";
    if out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    match image::paintable(ctx, API, image.0)? {
        Ok(true) => objects::give_object(ctx, API, Graphics::on(Target::Image(image.0)), out),
        Ok(false) => objects::give_nothing(ctx, Status::OutOfMemory, out),
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipGetInterpolationMode(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、kome の失敗なら `End`
/// - 後: 描く先が NULL なら InvalidParameter、他は補間の仕方の番号を書いて Ok。出力先は NULL でも確かめずに書いて access violation @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va)) -> Result<Reply, End>)]
fn get_interpolation_mode(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, out): (GpGraphics, Va)) -> Result<Reply, End> {
    match objects::held_object::<Graphics>(ctx, "GdipGetInterpolationMode", graphics.0)? {
        Ok(held) => Ok(Reply::after(ctx.write_or_raise(out, &held.interpolation.to_le_bytes())?, Status::Ok.reply())),
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipGetPageScale(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::tell`] の拒むもの
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は倍率を書いて Ok @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va)) -> Result<Reply, End>)]
fn get_page_scale(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, out): (GpGraphics, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetPageScale", graphics.0, out, |held: &Graphics| Ok(held.page.scale.bits()))
}

/// `GdipGetPageUnit(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::tell`] の拒むもの
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は長さの単位を書いて Ok @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va)) -> Result<Reply, End>)]
fn get_page_unit(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, out): (GpGraphics, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetPageUnit", graphics.0, out, |held: &Graphics| Ok(held.page.unit.number()))
}

/// `GdipGetRenderingOrigin(描く先, x の出力先, y の出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、kome の失敗なら `End`
/// - 後: どれかが NULL なら InvalidParameter、他は原点を書いて Ok。書けなければ access violation @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va, Va)) -> Result<Reply, End>)]
fn get_rendering_origin(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, across, down): (GpGraphics, Va, Va)) -> Result<Reply, End> {
    let [x, y] = match objects::held_for_output::<Graphics>(ctx, "GdipGetRenderingOrigin", graphics.0, across)? {
        Ok(held) => held.origin,
        Err(status) => return Ok(status.reply()),
    };
    if down.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    objects::tell_pair(ctx, [(across, x), (down, y)])
}

/// `GdipGetSmoothingMode(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::tell`] の拒むもの
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は縁の滑らかさを書いて Ok @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va)) -> Result<Reply, End>)]
fn get_smoothing_mode(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, out): (GpGraphics, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetSmoothingMode", graphics.0, out, |held: &Graphics| Ok(held.smoothing))
}

/// `GdipGetTextContrast(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::tell`] の拒むもの
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は文字の濃さの強め方を書いて Ok @test(sake::guests gdipstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va)) -> Result<Reply, End>)]
fn get_text_contrast(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, out): (GpGraphics, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetTextContrast", graphics.0, out, |held: &Graphics| Ok(held.contrast))
}

/// `GdipGetTextRenderingHint(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::tell`] の拒むもの
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は文字の滑らかさを書いて Ok @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va)) -> Result<Reply, End>)]
fn get_text_rendering_hint(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, out): (GpGraphics, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetTextRenderingHint", graphics.0, out, |held: &Graphics| Ok(held.hint))
}

/// `GdipSetCompositingQuality(描く先, 色の混ぜ方の質)`。
///
/// # 契約
/// - 拒む: [`adjust`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter。色の混ぜ方の質は、どの番号も持って Ok @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, EnumNumber)) -> Result<Reply, End>)]
fn set_compositing_quality(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, value): (GpGraphics, EnumNumber)) -> Result<Reply, End> {
    adjust(ctx, "GdipSetCompositingQuality", graphics.0, |held| {
        held.quality = value.0;
        Ok(())
    })
}

/// `GdipSetInterpolationMode(描く先, 補間の仕方)`。
///
/// # 契約
/// - 拒む: [`adjust`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter。補間の仕方は、0 と 1 は 3 (Bilinear)、2 は 7 (HighQualityBicubic) に直し、7 より大きければ InvalidParameter で変えない @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, EnumNumber)) -> Result<Reply, End>)]
fn set_interpolation_mode(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, value): (GpGraphics, EnumNumber)) -> Result<Reply, End> {
    adjust(ctx, "GdipSetInterpolationMode", graphics.0, |held| held.set_interpolation(value.0))
}

/// `GdipSetPageScale(描く先, 倍率)`。
///
/// # 契約
/// - 拒む: [`adjust`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter。倍率は、[`Page::accepts`] の拒む倍率なら InvalidParameter で変えない @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Real)) -> Result<Reply, End>)]
fn set_page_scale(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, value): (GpGraphics, Real)) -> Result<Reply, End> {
    adjust(ctx, "GdipSetPageScale", graphics.0, |held| held.set_scale(value))
}

/// `GdipSetPageUnit(描く先, 長さの単位)`。
///
/// # 契約
/// - 拒む: [`adjust`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter。長さの単位は、1 から 6 の他は InvalidParameter で変えない @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, EnumNumber)) -> Result<Reply, End>)]
fn set_page_unit(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, value): (GpGraphics, EnumNumber)) -> Result<Reply, End> {
    adjust(ctx, "GdipSetPageUnit", graphics.0, |held| held.set_unit(value.0))
}

/// `GdipSetRenderingOrigin(描く先, x, y)`。
///
/// # 契約
/// - 拒む: [`adjust`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter、他は網かけと誤差の散らしの原点を替えて Ok @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Coord, Coord)) -> Result<Reply, End>)]
fn set_rendering_origin(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, x, y): (GpGraphics, Coord, Coord)) -> Result<Reply, End> {
    adjust(ctx, "GdipSetRenderingOrigin", graphics.0, |held| {
        held.origin = [x.0, y.0].map(i32::cast_unsigned);
        Ok(())
    })
}

/// `GdipSetSmoothingMode(描く先, 縁の滑らかさ)`。
///
/// # 契約
/// - 拒む: [`adjust`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter。縁の滑らかさは、0 と 1 は 3 (None)、2 は 4 (AntiAlias8x4) に直し、5 より大きければ InvalidParameter で変えない @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, EnumNumber)) -> Result<Reply, End>)]
fn set_smoothing_mode(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, value): (GpGraphics, EnumNumber)) -> Result<Reply, End> {
    adjust(ctx, "GdipSetSmoothingMode", graphics.0, |held| held.set_smoothing(value.0))
}

/// `GdipSetTextContrast(描く先, 文字の濃さの強め方)`。
///
/// # 契約
/// - 拒む: [`adjust`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter。文字の濃さの強め方は、12 より大きければ InvalidParameter で変えない @test(sake::guests gdipstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Number)) -> Result<Reply, End>)]
fn set_text_contrast(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, value): (GpGraphics, Number)) -> Result<Reply, End> {
    adjust(ctx, "GdipSetTextContrast", graphics.0, |held| held.set_contrast(value.0))
}

/// `GdipSetTextRenderingHint(描く先, 文字の滑らかさ)`。
///
/// # 契約
/// - 拒む: [`adjust`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter。文字の滑らかさは、5 より大きければ InvalidParameter で変えない @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, EnumNumber)) -> Result<Reply, End>)]
fn set_text_rendering_hint(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, value): (GpGraphics, EnumNumber)) -> Result<Reply, End> {
    adjust(ctx, "GdipSetTextRenderingHint", graphics.0, |held| held.set_hint(value.0))
}

/// 描く先 `graphics` の状態を新しい番号で `put` して、番号を `out` へ書く。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、kome の失敗なら `End`
/// - 後: 描く先か出力先が NULL なら InvalidParameter で何も変えない。他は番号を書いて Ok @test(sake::guests gdipstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
fn stack<F: FnOnce(&mut Graphics, u32)>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (graphics, out): (u32, Va), put: F) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    if let Err(status) = objects::held_object::<Graphics>(ctx, api, graphics)? {
        return Ok(status.reply());
    }
    let id = ctx.dll_mut().objects.state_id();
    if let Err(reply) = ctx.write_or_raise(out, &id.to_le_bytes())? {
        return Ok(reply);
    }
    adjust(ctx, api, graphics, |held| {
        put(held, id);
        Ok(())
    })
}

/// `GdipSaveGraphics(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`stack`] の拒むもの
/// - 後: [`Graphics::save`] した [`stack`] の答え @test(sake::guests gdipstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va)) -> Result<Reply, End>)]
fn save_graphics(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, out): (GpGraphics, Va)) -> Result<Reply, End> {
    stack(ctx, "GdipSaveGraphics", (graphics.0, out), Graphics::save)
}

/// `GdipBeginContainer2(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`stack`] の拒むもの
/// - 後: [`Graphics::open`] した [`stack`] の答え @test(sake::guests gdipstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va)) -> Result<Reply, End>)]
fn begin_container(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, out): (GpGraphics, Va)) -> Result<Reply, End> {
    stack(ctx, "GdipBeginContainer2", (graphics.0, out), Graphics::open)
}

/// 長方形 `src` (単位 `unit`) を `dst` へ移す入れ物を開ける。引数の長方形は四つの 32 ビットの値で、`real` で数にする。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`stack`] の拒むものと、潰れた `dst` は `End`
/// - 後: 単位が画素、ポイント、インチ、ドキュメント、ミリメートルの外か、どれかが NULL なら InvalidParameter。他は [`Matrix::mapping`] の入れ物を開ける [`stack`] の答え @test(sake::guests gdiprectc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 引数はゲストの値でどの値でも
fn open_mapped(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (graphics, dst, src, unit, out): (u32, Va, Va, u32, Va), real: fn(u32) -> Real) -> Result<Reply, End> {
    if let Some(status) = objects::refused_pointers(ctx, &[out, dst, src]) {
        return Ok(status.reply());
    }
    let Some(unit) = Unit::of(unit).filter(|&unit| unit != Unit::Display) else { return Ok(Status::InvalidParameter.reply()) };
    let held = match objects::held_object::<Graphics>(ctx, api, graphics)? {
        Ok(held) => held.settings(),
        Err(status) => return Ok(status.reply()),
    };
    let dst = match ctx.read_or_raise::<[u32; 4]>(dst)? {
        Ok(words) => words.map(real),
        Err(reply) => return Ok(reply),
    };
    let src = match ctx.read_or_raise::<[u32; 4]>(src)? {
        Ok(words) => words.map(real),
        Err(reply) => return Ok(reply),
    };
    let mapping = Matrix::mapping(dst, src, Page { unit, scale: Real::ONE }.dots()).ok_or_else(|| unsupported(api, GdiplusCase::TransformedDrawing))?;
    let base = mapping.mapped(&held.world, &held.base, held.page.dots());
    stack(ctx, api, (graphics, out), |held, id| held.open_under(id, base))
}

/// `GdipBeginContainer(描く先, 移す先の長方形, 移す元の長方形, 単位, 出力先)`。
///
/// # 契約
/// - 拒む: [`open_mapped`] の拒むもの
/// - 後: [`open_mapped`] の答え @test(sake::guests gdiprectc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va, Va, EnumNumber, Va)) -> Result<Reply, End>)]
fn begin_rect_container(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, dst, src, unit, out): (GpGraphics, Va, Va, EnumNumber, Va)) -> Result<Reply, End> {
    open_mapped(ctx, "GdipBeginContainer", (graphics.0, dst, src, unit.0, out), Real::from_bits)
}

/// `GdipBeginContainerI(描く先, 移す先の長方形, 移す元の長方形, 単位, 出力先)`。
///
/// # 契約
/// - 拒む: [`open_mapped`] の拒むもの
/// - 後: 整数の長方形の [`open_mapped`] の答え @test(sake::guests gdiprectc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va, Va, EnumNumber, Va)) -> Result<Reply, End>)]
fn begin_rect_container_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, dst, src, unit, out): (GpGraphics, Va, Va, EnumNumber, Va)) -> Result<Reply, End> {
    open_mapped(ctx, "GdipBeginContainerI", (graphics.0, dst, src, unit.0, out), |word| Real::from_int(word.cast_signed()))
}

/// `GdipRestoreGraphics(描く先, 番号)`。
///
/// # 契約
/// - 拒む: [`adjust`] の拒むもの
/// - 後: 保存の番号なら戻し、他は何もせず、描く先が NULL でなければ Ok @test(sake::guests gdipstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Number)) -> Result<Reply, End>)]
fn restore_graphics(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, id): (GpGraphics, Number)) -> Result<Reply, End> {
    adjust(ctx, "GdipRestoreGraphics", graphics.0, |held| {
        held.close(id.0, Kind::Saved);
        Ok(())
    })
}

/// `GdipEndContainer(描く先, 番号)`。
///
/// # 契約
/// - 拒む: [`adjust`] の拒むもの
/// - 後: 入れ物の番号なら閉じて外の設定に戻し、他は何もせず、描く先が NULL でなければ Ok @test(sake::guests gdipstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Number)) -> Result<Reply, End>)]
fn end_container(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, id): (GpGraphics, Number)) -> Result<Reply, End> {
    adjust(ctx, "GdipEndContainer", graphics.0, |held| {
        held.close(id.0, Kind::Contained);
        Ok(())
    })
}

/// ワールド変換を `change` の行列にする。
///
/// # 契約
/// - 拒む: [`adjust`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter、`change` が `None` でも InvalidParameter で変えない。他は Ok @test(sake::guests gdipworld::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
fn turn<F: FnOnce(&Matrix) -> Option<Matrix>>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, graphics: u32, change: F) -> Result<Reply, End> {
    adjust(ctx, api, graphics, |held| {
        held.world = change(&held.world).ok_or(Status::InvalidParameter)?;
        Ok(())
    })
}

/// 逆にできる行列だけを通す。
fn regular(matrix: Matrix) -> Option<Matrix> {
    matrix.inverted().map(|_| matrix)
}

/// `GdipGetWorldTransform(描く先, 行列)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`objects::held_mut`] の拒むもの
/// - 後: どちらかが NULL なら InvalidParameter、他は行列をワールド変換にして Ok @test(sake::guests gdipworld::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpMatrix)) -> Result<Reply, End>)]
fn get_world_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, matrix): (GpGraphics, GpMatrix)) -> Result<Reply, End> {
    const API: &str = "GdipGetWorldTransform";
    let world = match objects::held_object::<Graphics>(ctx, API, graphics.0)? {
        Ok(held) => held.world,
        Err(status) => return Ok(status.reply()),
    };
    match objects::held_mut::<Matrix>(ctx, API, matrix.0)? {
        Ok(matrix) => {
            *matrix = world;
            Ok(Status::Ok.reply())
        }
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipSetWorldTransform(描く先, 行列)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`turn`] の拒むもの
/// - 後: どちらかが NULL か、行列が逆にできなければ InvalidParameter で変えない。他は行列にして Ok @test(sake::guests gdipworld::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpMatrix)) -> Result<Reply, End>)]
fn set_world_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, matrix): (GpGraphics, GpMatrix)) -> Result<Reply, End> {
    const API: &str = "GdipSetWorldTransform";
    match objects::held_object::<Matrix>(ctx, API, matrix.0)? {
        Ok(matrix) => turn(ctx, API, graphics.0, |_| regular(matrix)),
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipMultiplyWorldTransform(描く先, 行列, 順)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`turn`] の拒むもの
/// - 後: 描く先が NULL か順が 0 でも 1 でもないか、積が逆にできなければ InvalidParameter で変えない。行列が NULL なら何もせず Ok @test(sake::guests gdipworld::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpMatrix, EnumNumber)) -> Result<Reply, End>)]
fn multiply_world_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, matrix, order): (GpGraphics, GpMatrix, EnumNumber)) -> Result<Reply, End> {
    const API: &str = "GdipMultiplyWorldTransform";
    if matrix.0 == 0 {
        return adjust(ctx, API, graphics.0, |_| Ok(()));
    }
    match objects::held_object::<Matrix>(ctx, API, matrix.0)? {
        Ok(by) => turn(ctx, API, graphics.0, |world| Order::of(order.0).and_then(|order| regular(world.multiplied(&by, order)))),
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipResetWorldTransform(描く先)`。
///
/// # 契約
/// - 拒む: [`turn`] の拒むもの
/// - 後: 恒等にして Ok @test(sake::guests gdipworld::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics,)) -> Result<Reply, End>)]
fn reset_world_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics,): (GpGraphics,)) -> Result<Reply, End> {
    turn(ctx, "GdipResetWorldTransform", graphics.0, |_| Some(Matrix::IDENTITY))
}

/// `GdipRotateWorldTransform(描く先, 度, 順)`。
///
/// # 契約
/// - 拒む: [`turn`] の拒むもの
/// - 後: 順が 0 でも 1 でもなければ InvalidParameter、他は回して Ok @test(sake::guests gdipworld::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Real, EnumNumber)) -> Result<Reply, End>)]
fn rotate_world_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, degrees, order): (GpGraphics, Real, EnumNumber)) -> Result<Reply, End> {
    turn(ctx, "GdipRotateWorldTransform", graphics.0, |world| Order::of(order.0).map(|order| world.rotated(degrees, order)))
}

/// `GdipScaleWorldTransform(描く先, x の倍率, y の倍率, 順)`。
///
/// # 契約
/// - 拒む: [`turn`] の拒むもの
/// - 後: 順が 0 でも 1 でもないか、結果が逆にできなければ InvalidParameter で変えない。他は拡大して Ok @test(sake::guests gdipworld::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Real, Real, EnumNumber)) -> Result<Reply, End>)]
fn scale_world_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, x, y, order): (GpGraphics, Real, Real, EnumNumber)) -> Result<Reply, End> {
    turn(ctx, "GdipScaleWorldTransform", graphics.0, |world| Order::of(order.0).and_then(|order| regular(world.scaled(x, y, order))))
}

/// `GdipTranslateWorldTransform(描く先, x, y, 順)`。
///
/// # 契約
/// - 拒む: [`turn`] の拒むもの
/// - 後: 順が 0 でも 1 でもなければ InvalidParameter、他は移して Ok。移動の量は確かめない @test(sake::guests gdipworld::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Real, Real, EnumNumber)) -> Result<Reply, End>)]
fn translate_world_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, x, y, order): (GpGraphics, Real, Real, EnumNumber)) -> Result<Reply, End> {
    turn(ctx, "GdipTranslateWorldTransform", graphics.0, |world| Order::of(order.0).map(|order| world.translated(x, y, order)))
}
