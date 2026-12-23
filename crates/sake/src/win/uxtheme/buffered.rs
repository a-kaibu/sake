//! 描画のバッファ (uxtheme の `BeginBufferedPaint` から `EndBufferedPaint` までと、`BufferedPaintInit`・`BufferedPaintUnInit`)。
//!
//! 全て Windows 実機 (808、guest/bufpaint.golden) で測った。規則は docs/measured/uxtheme.md。

#[cfg(kani)]
mod proofs;
pub(super) mod rules;

use std::collections::BTreeMap;

use kome::Resource;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::UxthemeCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::gdi32::buffer::Buffer;
use crate::win::geom::Rect;
use crate::win::state;
use crate::win::uxtheme::{Uxtheme, needs};

use self::rules::{Change, Form};

/// 描画のバッファの関数。
pub static APIS: [Api; 10] = [
    api!(Uxtheme, "BeginBufferedPaint", begin_buffered_paint),
    api!(Uxtheme, "EndBufferedPaint", end_buffered_paint),
    api!(Uxtheme, "GetBufferedPaintDC", get_buffered_paint_dc),
    api!(Uxtheme, "GetBufferedPaintTargetDC", get_buffered_paint_target_dc),
    api!(Uxtheme, "GetBufferedPaintTargetRect", get_buffered_paint_target_rect),
    api!(Uxtheme, "GetBufferedPaintBits", get_buffered_paint_bits),
    api!(Uxtheme, "BufferedPaintClear", buffered_paint_clear),
    api!(Uxtheme, "BufferedPaintSetAlpha", buffered_paint_set_alpha),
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
#[derive(Debug, Default)]
pub(super) struct Buffered {
    /// BufferedPaintInit の回数から BufferedPaintUnInit の回数を引いた数。
    inits: u32,
    /// 始めたバッファの数 (ハンドルを決める)。
    begun: u32,
    /// 終えていないバッファ。
    paints: BTreeMap<u32, Paint>,
}

/// 終えていない描画のバッファ。
#[derive(Debug)]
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
    ///
    /// 篩型で絞らない: 四角はどの値でも (重なりを取る)
    #[flux_rs::spec(fn(&Self, Option<Rect<i32>>) -> Option<Rect<u32>>)]
    fn part(&self, area: Option<Rect<i32>>) -> Option<Rect<u32>> {
        let part = area.map_or(Some(self.area), |area| self.area.overlap(area))?;
        let left = u32::try_from(part.left.checked_sub(self.area.left)?).ok()?;
        let top = u32::try_from(part.top.checked_sub(self.area.top)?).ok()?;
        let (width, height) = part.size();
        Some(Rect { left, top, right: left.checked_add(width)?, bottom: top.checked_add(height)? })
    }
}

/// uxtheme の IsAppThemed でない関数を呼んだことにする。
///
/// # 契約
/// - 後: その後の、プロセスで最初の IsAppThemed は扱わない
/// - 変える: ctx
fn called(ctx: &mut Ctx<'_, '_, Uxtheme>) {
    ctx.dll_mut().other_asked = true;
}

/// NULL でないポインタの RECT を読む。
///
/// # 契約
/// - 拒む: 読めなければ `api` の `Unsupported`
/// - 後: NULL なら `None`、他ならその RECT
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, &str, u32) -> Result<Option<Rect<i32>>, End>)]
fn rect_at(ctx: &mut Ctx<'_, '_, Uxtheme>, api: &'static str, at: u32) -> Result<Option<Rect<i32>>, End> {
    read_at::<Rect<i32>>(ctx, api, at)
}

/// NULL でないポインタの値を読む。
///
/// # 契約
/// - 拒む: 読めなければ `api` の `Unsupported`
/// - 後: NULL なら `None`、他ならその値
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn<T>(&mut Ctx<Uxtheme>, &str, u32) -> Result<Option<T>, End>)]
fn read_at<T: abi::Layout>(ctx: &mut Ctx<'_, '_, Uxtheme>, api: &'static str, at: u32) -> Result<Option<T>, End> {
    if at == 0 {
        return Ok(None);
    }
    let process = ctx.core().process;
    abi::read_value::<T>(process, ctx.env(), Va::new(at)).or_unsupported(api, UxthemeCase::UnreadablePaintParams).map(Some)
}

/// 答え `words` をポインタ `at` へ書く。
///
/// # 契約
/// - 拒む: 書けなければ `api` の `Unsupported`
/// - 後: `bytes` を書く
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書ける所まで書いて止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, &str, u32, &[u8]) -> Result<(), End>)]
fn answer_at(ctx: &mut Ctx<'_, '_, Uxtheme>, api: &'static str, at: u32, bytes: &[u8]) -> Result<(), End> {
    let process = ctx.core().process;
    abi::write_bytes(process, ctx.env(), Va::new(at), bytes).or_unsupported(api, UxthemeCase::UnwritablePaintAnswer)
}

/// 最後のエラーを 0 にして `value` を返す。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 最後のエラーが 0 で、答えが `value` @test(sake::guests bufpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 答えはどの値でも (返すだけ)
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
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Uxtheme>, &str, u32) -> Result<Option<&Paint>, End>)]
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — バッファを作った後で `dc` を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn begin_buffered_paint(ctx: &mut Ctx<'_, '_, Uxtheme>, (target, rect, format, params, dc): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "BeginBufferedPaint";
    called(ctx);
    if dc == 0 {
        return Ok(Reply::Return(0));
    }
    let area = rect_at(ctx, API, rect)?.filter(|area| !area.is_empty());
    let params = read_at::<[u32; 4]>(ctx, API, params)?;
    let [size, _, exclude, blend] = params.unwrap_or([rules::PARAMS_SIZE, 0, 0, 0]);
    let (Some(area), Some(form), true, true) = (area, rules::form(format), target != 0, size == rules::PARAMS_SIZE) else {
        answer_at(ctx, API, dc, &0u32.to_le_bytes())?;
        return cleared(ctx, 0);
    };
    let exclude = rect_at(ctx, API, exclude)?;
    let blend = read_at::<u32>(ctx, API, blend)?;
    if exclude.is_some_and(Rect::is_empty) {
        answer_at(ctx, API, dc, &0u32.to_le_bytes())?;
        return cleared(ctx, 0);
    }
    if !needs::is_dc(ctx, target) {
        return Err(unsupported(API, UxthemeCase::UnknownPaintTarget));
    }
    let size = rules::dib_size(form, area).ok_or(unsupported(API, UxthemeCase::PaintAreaTooLarge))?;
    let buffer = needs::open_buffer(ctx, API, (area.left, area.top), size, form.depth())?;
    let shown = buffer.dc();
    let buffered = &mut ctx.dll_mut().buffered;
    let handle = rules::handle(buffered.begun).ok_or(End::Limit(Resource::Objects))?;
    buffered.begun = buffered.begun.saturating_add(1);
    buffered.paints.insert(handle, Paint { target, area, exclude, blend, form, buffer });
    answer_at(ctx, API, dc, &shown.to_le_bytes())?;
    cleared(ctx, handle)
}

/// `EndBufferedPaint(paint, update)`。
///
/// # 契約
/// - 拒む: 知らないハンドルは `Unsupported`。写す先へ描けないか、バッファを消せなければ `End`
/// - 後: NULL なら最後のエラーを変えずに E_INVALIDARG。`update` が FALSE でなければ、除く四角の外の画素を写す先の同じ論理座標へ写すか混ぜる。バッファを消し、最後のエラーを 0 にして S_OK @test(sake::guests bufpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中か、消す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, (u32, u32)) -> Result<Reply, End>)]
fn end_buffered_paint(ctx: &mut Ctx<'_, '_, Uxtheme>, (handle, update): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "EndBufferedPaint";
    called(ctx);
    if handle == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let ended = ctx.dll_mut().buffered.paints.remove(&handle).ok_or(unsupported(API, UxthemeCase::UnknownPaintBuffer))?;
    if update != 0 {
        for piece in rules::pieces(ended.area, ended.exclude) {
            needs::show_buffer(ctx, API, &ended.buffer, ended.target, piece, ended.blend)?;
        }
    }
    needs::close_buffer(ctx, ended.buffer)?;
    cleared(ctx, S_OK)
}

/// `GetBufferedPaintDC(paint)`。
///
/// # 契約
/// - 拒む: 知らないハンドルは `Unsupported`、最後のエラーを書けなければ `End`
/// - 後: バッファの DC、NULL なら 0。最後のエラーは 0 @test(sake::guests bufpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, (u32,)) -> Result<Reply, End>)]
fn get_buffered_paint_dc(ctx: &mut Ctx<'_, '_, Uxtheme>, (handle,): (u32,)) -> Result<Reply, End> {
    called(ctx);
    let dc = paint(ctx, "GetBufferedPaintDC", handle)?.map_or(0, |paint| paint.buffer.dc());
    cleared(ctx, dc)
}

/// `GetBufferedPaintTargetDC(paint)`。
///
/// # 契約
/// - 拒む: 知らないハンドルは `Unsupported`、最後のエラーを書けなければ `End`
/// - 後: 写す先の DC、NULL なら 0。最後のエラーは 0 @test(sake::guests bufpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, (u32,)) -> Result<Reply, End>)]
fn get_buffered_paint_target_dc(ctx: &mut Ctx<'_, '_, Uxtheme>, (handle,): (u32,)) -> Result<Reply, End> {
    called(ctx);
    let dc = paint(ctx, "GetBufferedPaintTargetDC", handle)?.map_or(0, |paint| paint.target);
    cleared(ctx, dc)
}

/// `GetBufferedPaintTargetRect(paint, rect)`。
///
/// # 契約
/// - 拒む: 知らないハンドルと書けない `rect` は `Unsupported`、最後のエラーを書けなければ `End`
/// - 後: `rect` が NULL なら最後のエラーを変えずに E_POINTER。ハンドルが NULL なら書かずに E_FAIL。他は始めたときの四角を書いて S_OK。最後のエラーは 0 @test(sake::guests bufpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `rect` を書いた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, (u32, u32)) -> Result<Reply, End>)]
fn get_buffered_paint_target_rect(ctx: &mut Ctx<'_, '_, Uxtheme>, (handle, rect): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetBufferedPaintTargetRect";
    called(ctx);
    if rect == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    let Some(area) = paint(ctx, API, handle)?.map(|paint| paint.area) else {
        return cleared(ctx, E_FAIL);
    };
    answer_at(ctx, API, rect, &area.bytes())?;
    cleared(ctx, S_OK)
}

/// `GetBufferedPaintBits(paint, bits, row)`。
///
/// # 契約
/// - 拒む: 知らないハンドルと書けないポインタは `Unsupported`、最後のエラーを書けなければ `End`
/// - 後: ポインタが NULL なら最後のエラーを変えずに E_POINTER。ハンドルが NULL なら書かずに E_FAIL。BPBF_COMPATIBLEBITMAP なら NULL と 0 を書いて E_FAIL。他は画素の番地と一行の画素の数を書いて S_OK。最後のエラーは 0 @test(sake::guests bufpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 番地を書いた後で行の数を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, (u32, u32, u32)) -> Result<Reply, End>)]
fn get_buffered_paint_bits(ctx: &mut Ctx<'_, '_, Uxtheme>, (handle, bits, row): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetBufferedPaintBits";
    called(ctx);
    if bits == 0 || row == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    let Some(paint) = paint(ctx, API, handle)? else {
        return cleared(ctx, E_FAIL);
    };
    let (start, width, result) = if paint.form.lends_bits() { (paint.buffer.bits().get(), paint.buffer.layout().width(), S_OK) } else { (0, 0, E_FAIL) };
    answer_at(ctx, API, bits, &start.to_le_bytes())?;
    answer_at(ctx, API, row, &width.to_le_bytes())?;
    cleared(ctx, result)
}

/// `BufferedPaintClear(paint, rect)`。
///
/// # 契約
/// - 拒む: 知らないハンドルと読めない `rect` は `Unsupported`、画素を読み書きできなければ `End`
/// - 後: ハンドルが NULL なら E_FAIL。左右か上下の逆の `rect` は E_INVALIDARG。他は `rect` (NULL なら全体) と重なる画素を 0 にして S_OK。最後のエラーは 0 @test(sake::guests bufpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行の途中まで書いて止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, (u32, u32)) -> Result<Reply, End>)]
fn buffered_paint_clear(ctx: &mut Ctx<'_, '_, Uxtheme>, (handle, rect): (u32, u32)) -> Result<Reply, End> {
    repaint(ctx, "BufferedPaintClear", handle, rect, Change::Erase)
}

/// `BufferedPaintSetAlpha(paint, rect, alpha)`。
///
/// # 契約
/// - 拒む: 知らないハンドルと読めない `rect` は `Unsupported`、画素を読み書きできなければ `End`
/// - 後: ハンドルが NULL なら E_FAIL。左右か上下の逆の `rect` は E_INVALIDARG。装置のビットマップと白黒のバッファは E_FAIL。他は `rect` (NULL なら全体) と重なる画素の上の 8 ビットだけを `alpha` にして S_OK。最後のエラーは 0 @test(sake::guests bufpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行の途中まで書いて止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, (u32, u32, u32)) -> Result<Reply, End>)]
fn buffered_paint_set_alpha(ctx: &mut Ctx<'_, '_, Uxtheme>, (handle, rect, alpha): (u32, u32, u32)) -> Result<Reply, End> {
    let [alpha, _, _, _] = alpha.to_le_bytes();
    repaint(ctx, "BufferedPaintSetAlpha", handle, rect, Change::Alpha(alpha))
}

/// 画素の一部を変える ([`buffered_paint_clear`] と [`buffered_paint_set_alpha`])。
///
/// # 契約
/// - 拒む: 知らないハンドルと読めない `rect` は `Unsupported`、画素を読み書きできなければ `End`
/// - 後: 二つの関数の答え @test(sake::guests bufpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行の途中まで書いて止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, &str, u32, u32, Change) -> Result<Reply, End>)]
fn repaint(ctx: &mut Ctx<'_, '_, Uxtheme>, api: &'static str, handle: u32, rect: u32, change: Change) -> Result<Reply, End> {
    called(ctx);
    let area = rect_at(ctx, api, rect)?;
    let Some(paint) = paint(ctx, api, handle)? else {
        return cleared(ctx, E_FAIL);
    };
    if area.is_some_and(rules::turned) {
        return cleared(ctx, E_INVALIDARG);
    }
    if !change.fits(paint.form) {
        return cleared(ctx, E_FAIL);
    }
    let Some(part) = paint.part(area) else {
        return cleared(ctx, S_OK);
    };
    let (start, layout) = (paint.buffer.bits(), paint.buffer.layout());
    let process = ctx.core().process;
    for y in part.top..part.bottom {
        const OUTSIDE: &str = "描画のバッファの画素の帯";
        let band = layout.span(y, part.left, part.right).ok_or(state(OUTSIDE))?;
        let at = start.checked_add(band.offset).ok_or(state(OUTSIDE))?;
        let len = usize::try_from(band.len).map_err(|_| state(OUTSIDE))?;
        let mut bytes = abi::read_vec(process, ctx.env(), at, len).or_unsupported(api, UxthemeCase::UnwritablePaintAnswer)?;
        for x in part.left..part.right {
            let raw = band.get(&bytes, x, y).ok_or(state(OUTSIDE))?;
            band.put(&mut bytes, x, y, change.raw(raw)).ok_or(state(OUTSIDE))?;
        }
        abi::write_bytes(process, ctx.env(), at, &bytes).or_unsupported(api, UxthemeCase::UnwritablePaintAnswer)?;
    }
    cleared(ctx, S_OK)
}

/// `BufferedPaintInit()`。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 数を一つ増やして S_OK。最後のエラーは 0 @test(sake::guests bufpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 数を増やした後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 引数を受け取らない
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 数を減らした後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 引数を受け取らない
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
