//! 描画のバッファ (uxtheme の `BeginBufferedPaint` から `EndBufferedPaint` までと、`BufferedPaintInit`・`BufferedPaintUnInit`)。
//!
//! 全て Windows 実機 (808、guest/bufpaint.golden) で測った。規則は docs/measured/uxtheme.md。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_ordered::BTreeMap;

use kome::Resource;

use sake::win::args::{Bool32, BufferFormat, Hdc, PaintBuffer};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use crate::uxtheme::cases::UxthemeCase;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_gdi32::buffer::Buffer;
use sake::win::geom::{Point, Rect};
use crate::uxtheme::{Uxtheme, needs};

use sake_uxtheme_core::buffered::{self as rules, Form};
use sake_gdi32::surface::Depth;

pub(super) mod asking;
pub(super) mod pixels;

/// 描画のバッファを始めて終える関数。
pub static APIS: [Api; 4] = [
    api!(Uxtheme, "BeginBufferedPaint", begin_buffered_paint),
    api!(Uxtheme, "EndBufferedPaint", end_buffered_paint),
    api!(Uxtheme, "BufferedPaintInit", buffered_paint_init),
    api!(Uxtheme, "BufferedPaintUnInit", buffered_paint_un_init),
];

/// S_OK。
const S_OK: u32 = 0;
/// E_FAIL。
const E_FAIL: u32 = 0x8000_4005;
/// E_POINTER。
const E_POINTER: u32 = 0x8000_4003;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;

/// 描画のバッファの状態 (プロセスごと)。
#[derive(Debug, Default, Save)]
pub(super) struct Buffered {
    /// BufferedPaintInit の回数から BufferedPaintUnInit の回数を引いた数。
    inits: u32,
    /// 始めたバッファの数 (ハンドルを決める)。
    begun: u32,
    /// 終えていないバッファ。
    paints: BTreeMap<u32, Paint>,
}

/// 終えていない描画のバッファ。
#[derive(Debug, Save)]
struct Paint {
    /// 写す先の DC。
    target: u32,
    /// 写す先の論理座標の四角。
    area: Rect<i32>,
    /// 写さない四角。
    exclude: Option<Rect<i32>>,
    /// 混ぜ方 (BLENDFUNCTION)。
    blend: Option<u32>,
    /// 画素の形。
    form: Form,
    /// 画素と DC。
    buffer: Buffer,
}

impl Paint {
    /// 画素のうち `area` (写す先の論理座標、`None` なら全体) の行ごとの帯を、バッファの座標の四角で返す。
    ///
    /// # 契約
    /// - 拒む: 重なりが空なら `None`
    /// - 後: 重なりをバッファの左上からの座標にした四角 @test(sake::guests bufpaint::the_default_host_matches_windows)
    fn part(&self, area: Option<Rect<i32>>) -> Option<Rect<u32>> {
        let part = self.area.overlap(area.absent(Absent::Omitted, self.area))?;
        part.relative_to(Point { x: self.area.left, y: self.area.top })
    }
}

/// uxtheme の IsAppThemed でない関数を呼んだことにする。
fn called(ctx: &mut Ctx<'_, '_, Uxtheme>) {
    ctx.dll_mut().other_asked = true;
}

/// NULL でないポインタの RECT を読む。
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, &str, u32) -> Result<Option<Rect<i32>>, End>)]
fn rect_at(ctx: &mut Ctx<'_, '_, Uxtheme>, api: &'static str, at: u32) -> Result<Option<Rect<i32>>, End> {
    read_at::<Rect<i32>>(ctx, api, at)
}

/// NULL でないポインタの値を読む。
#[flux_rs::spec(fn<T>(&mut Ctx<Uxtheme>, &str, u32) -> Result<Option<T>, End>)]
fn read_at<T: abi::Layout>(ctx: &mut Ctx<'_, '_, Uxtheme>, api: &'static str, at: u32) -> Result<Option<T>, End> {
    if at == 0 {
        return Ok(None);
    }
    let process = ctx.process();
    abi::read_value::<T>(process, ctx.env(), Va::new(at)).or_unsupported(api, UxthemeCase::UnreadablePaintParams).map(Some)
}

/// 答え `words` をポインタ `at` へ書く。
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, &str, u32, &[u8]) -> Result<(), End>)]
fn answer_at(ctx: &mut Ctx<'_, '_, Uxtheme>, api: &'static str, at: u32, bytes: &[u8]) -> Result<(), End> {
    let process = ctx.process();
    abi::write_bytes(process, ctx.env(), Va::new(at), bytes).or_unsupported(api, UxthemeCase::UnwritablePaintAnswer)
}

/// 最後のエラーを 0 にして `value` を返す。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 最後のエラーが 0 で、答えが `value` @test(sake::guests bufpaint::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, u32) -> Result<Reply, End>)]
fn cleared(ctx: &mut Ctx<'_, '_, Uxtheme>, value: u32) -> Result<Reply, End> {
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(value))
}

/// NULL でないハンドルのバッファ。
///
/// # 契約
/// - 拒む: 終えていないバッファのハンドルでなければ `api` の `Unsupported`
/// - 後: NULL なら `None`、他ならそのバッファ @test(sake::guests bufpaint::the_default_host_matches_windows)
fn paint<'c>(ctx: &'c Ctx<'_, '_, Uxtheme>, api: &'static str, handle: u32) -> Result<Option<&'c Paint>, End> {
    if handle == 0 {
        return Ok(None);
    }
    ctx.dll().buffered.paints.get(&handle).ok_or(unsupported(api, UxthemeCase::UnknownPaintBuffer)).map(Some)
}

/// `BeginBufferedPaint(target, rect, format, params, dc)`。
///
/// # 契約
/// - 拒む: 読めない引数、DC でない写す先、大きすぎる四角、書けない `dc` は `Unsupported`。gdi32 のバッファを作れなければ `End`
/// - 後: `dc` が NULL なら最後のエラーを変えずに 0。始められない引数 ([`rules::form`] の拒む形、NULL の写す先と四角、空の四角、空の除く四角) は `dc` へ NULL を書いて 0。他は画素 0 のバッファを作り、その DC を書いてハンドルを返す。`dc` があれば最後のエラーは 0 @test(sake::guests bufpaint::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, (Hdc, Va, BufferFormat, Va, Va)) -> Result<Reply, End>)]
fn begin_buffered_paint(ctx: &mut Ctx<'_, '_, Uxtheme>, (target, rect, format, params, dc): (Hdc, Va, BufferFormat, Va, Va)) -> Result<Reply, End> {
    const API: &str = "BeginBufferedPaint";
    called(ctx);
    if dc.get() == 0 {
        return Ok(Reply::Return(0));
    }
    let area = rect_at(ctx, API, rect.get())?.filter(|area| !area.is_empty());
    let params = read_at::<[u32; 4]>(ctx, API, params.get())?;
    let [size, _, exclude, blend] = params.absent(Absent::Omitted, [rules::PARAMS_SIZE, 0, 0, 0]);
    let (Some(area), Some(form), true, true) = (area, rules::form(format.0), target.0 != 0, size == rules::PARAMS_SIZE) else {
        answer_at(ctx, API, dc.get(), &0u32.to_le_bytes())?;
        return cleared(ctx, 0);
    };
    let exclude = rect_at(ctx, API, exclude)?;
    let blend = read_at::<u32>(ctx, API, blend)?;
    if exclude.is_some_and(Rect::is_empty) {
        answer_at(ctx, API, dc.get(), &0u32.to_le_bytes())?;
        return cleared(ctx, 0);
    }
    if !needs::is_dc(ctx, target.0) {
        return Err(unsupported(API, UxthemeCase::UnknownPaintTarget));
    }
    let size = rules::dib_size(form, area).ok_or(unsupported(API, UxthemeCase::PaintAreaTooLarge))?;
    let buffer = needs::open_buffer(ctx, API, Point { x: area.left, y: area.top }, size, if form.mono() { Depth::Indexed1 } else { Depth::Rgb32 })?;
    let shown = buffer.dc();
    let buffered = &mut ctx.dll_mut().buffered;
    let handle = rules::handle(buffered.begun).ok_or(End::Limit(Resource::Objects))?;
    buffered.begun = buffered.begun.saturating_add(1);
    buffered.paints.insert(handle, Paint { target: target.0, area, exclude, blend, form, buffer });
    answer_at(ctx, API, dc.get(), &shown.to_le_bytes())?;
    cleared(ctx, handle)
}

/// `EndBufferedPaint(paint, update)`。
///
/// # 契約
/// - 拒む: 知らないハンドルは `Unsupported`。写す先へ描けないか、バッファを消せなければ `End`
/// - 後: NULL なら最後のエラーを変えずに E_INVALIDARG。`update` が FALSE でなければ、除く四角の外の画素を写す先の同じ論理座標へ写すか混ぜる。バッファを消し、最後のエラーを 0 にして S_OK @test(sake::guests bufpaint::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, (PaintBuffer, Bool32)) -> Result<Reply, End>)]
fn end_buffered_paint(ctx: &mut Ctx<'_, '_, Uxtheme>, (handle, update): (PaintBuffer, Bool32)) -> Result<Reply, End> {
    const API: &str = "EndBufferedPaint";
    called(ctx);
    if handle.0 == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let ended = ctx.dll_mut().buffered.paints.remove(&handle.0).ok_or(unsupported(API, UxthemeCase::UnknownPaintBuffer))?;
    if update.0 != 0 {
        for piece in rules::pieces(ended.area, ended.exclude) {
            needs::show_buffer(ctx, API, &ended.buffer, ended.target, piece, ended.blend)?;
        }
    }
    needs::close_buffer(ctx, ended.buffer)?;
    cleared(ctx, S_OK)
}

/// `BufferedPaintInit()`。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 数を一つ増やして S_OK。最後のエラーは 0 @test(sake::guests bufpaint::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, ()) -> Result<Reply, End>)]
fn buffered_paint_init(ctx: &mut Ctx<'_, '_, Uxtheme>, (): ()) -> Result<Reply, End> {
    called(ctx);
    let buffered = &mut ctx.dll_mut().buffered;
    buffered.inits = rules::entered(buffered.inits);
    cleared(ctx, S_OK)
}

/// `BufferedPaintUnInit()`。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: BufferedPaintInit の数が残っていれば一つ減らして S_OK、無ければ E_FAIL。最後のエラーは 0 @test(sake::guests bufpaint::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, ()) -> Result<Reply, End>)]
fn buffered_paint_un_init(ctx: &mut Ctx<'_, '_, Uxtheme>, (): ()) -> Result<Reply, End> {
    called(ctx);
    let buffered = &mut ctx.dll_mut().buffered;
    let result = match rules::left(buffered.inits) {
        Some(left) => {
            buffered.inits = left;
            S_OK
        }
        None => E_FAIL,
    };
    cleared(ctx, result)
}
