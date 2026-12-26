//! DrawText と DrawTextLayout: レイアウトの Draw に、自分の描き手を渡す。
//!
//! 決まりは Windows 実機 (guest/d2dlayout.golden) で測った:
//! - DrawText は渡された書式から、長方形の幅と高さのレイアウトを作り、左上を原点に DrawTextLayout と同じに描く。
//! - D2D1_DRAW_TEXT_OPTIONS_CLIP は、原点からレイアウトの幅と高さの長方形で切り抜く。切り抜きは今の滑らかさに従う。
//! - 下線と取り消し線は、FillRectangle と同じに塗る長方形。

use sake::end::End;
use sake::guest::{Va, le_bytes};
use sake::win::Reply;
use sake::win::api::{Dll, unsupported};
use sake::win::args::{ComObject, DataLength, EnumNumber, SingleBits};
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{S_OK, guid};
use sake::win::state;
use sake_save::Save;
use sake_vector::cover::hinted;
use sake_vector::matrix::IDENTITY;
use sake_vector::paint::{Canvas, Clip};
use sake_vector::real::Real;

use super::D2d1;
use super::cases::D2d1Case;
use super::draw::{inked, paint, ready};
use super::factory::reals;
use super::object::{Object, create, given, release, stranger, wanted_iid};
use super::queue::Step as Drawn;
use super::target::{change, target};
use super::text::glyph_run;

/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// DrawText の名前。
const TEXT: &str = "ID2D1RenderTarget::DrawText";
/// DrawTextLayout の名前。
const LAYOUT: &str = "ID2D1RenderTarget::DrawTextLayout";

/// IDWriteFactory::CreateTextLayout の番号。
const CREATE_TEXT_LAYOUT: u32 = 18;
/// IDWriteFactory::CreateGdiCompatibleTextLayout の番号。
const CREATE_GDI_LAYOUT: u32 = 19;
/// DWRITE_MEASURING_MODE_GDI_NATURAL。
const NATURAL_GDI: u32 = 2;
/// IDWriteTextLayout::Draw の番号。
const DRAW: u32 = 58;
/// IDWriteTextLayout::GetMetrics の番号。
const GET_METRICS: u32 = 60;
/// IUnknown::Release の番号。
const RELEASE: u32 = 2;

/// D2D1_DRAW_TEXT_OPTIONS_NO_SNAP。
const NO_SNAP: u32 = 1;
/// D2D1_DRAW_TEXT_OPTIONS_CLIP。
const CLIP: u32 = 2;

/// IDWriteFactory の IID。
const FACTORY: [u8; 16] = guid(0xb859_ee5a, 0xd838, 0x4b5b, [0xa2, 0xe8, 0x1a, 0xdc, 0x7d, 0x93, 0xdb, 0x48]);
/// IUnknown・IDWritePixelSnapping・IDWriteTextRenderer の IID。
const ANSWERED: [[u8; 16]; 3] = [
    guid(0, 0, 0, [0xc0, 0, 0, 0, 0, 0, 0, 0x46]),
    guid(0xeaf3_a2da, 0xecf4, 0x4d24, [0xb6, 0x44, 0xb3, 0x4f, 0x68, 0x42, 0x02, 0x4b]),
    guid(0xef8a_8135, 0x5cc6, 0x45fe, [0x88, 0x25, 0xc5, 0xa0, 0x72, 0x4e, 0xb8, 0x19]),
];

/// 描き手の持つもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Painter {
    /// 描画先。
    #[save(1)]
    target: u32,
    /// ブラシ。
    #[save(2)]
    brush: u32,
    /// 画素に揃えないか。
    #[save(3)]
    unsnapped: bool,
}

/// 描くレイアウトと置き場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// 描画先。
    #[save(1)]
    target: u32,
    /// ブラシ。
    #[save(2)]
    brush: u32,
    /// レイアウト。
    #[save(3)]
    layout: u32,
    /// 原点 (float のビット)。
    #[save(4)]
    origin: [u32; 2],
    /// D2D1_DRAW_TEXT_OPTIONS。
    #[save(5)]
    options: u32,
    /// DrawText の作った工場 (DrawTextLayout なら無い)。
    #[save(6)]
    factory: Option<u32>,
}

/// DrawText の渡した文字列と書式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Asked {
    /// 文字列の番地。
    #[save(1)]
    string: u32,
    /// 文字の数。
    #[save(2)]
    length: u32,
    /// 書式。
    #[save(3)]
    format: u32,
    /// 長方形の幅と高さ (float のビット)。
    #[save(4)]
    size: [u32; 2],
    /// GDI の測り方なら、GDI に合わせたレイアウトの引数。
    #[save(5, absent = None)]
    gdi: Option<Compatible>,
}

/// GDI の測り方の DrawText が、GDI に合わせたレイアウトに渡すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Compatible {
    /// 1 DIP の画素の数 (float のビット)。
    #[save(1)]
    pixels: u32,
    /// 描画先の変換の行列。
    #[save(2)]
    matrix: [u32; 6],
    /// 自然な測り方か。
    #[save(3)]
    natural: bool,
}

/// レイアウトを作る方法の番号と引数。
fn creation(text: Asked) -> (u32, Vec<Arg>) {
    let [width, height] = text.size;
    let mut args = vec![Arg::Value(text.string), Arg::Value(text.length), Arg::Value(text.format), Arg::Value(width), Arg::Value(height)];
    let slot = match text.gdi {
        None => CREATE_TEXT_LAYOUT,
        Some(Compatible { pixels, matrix, natural }) => {
            args.extend([Arg::Value(pixels), Arg::Block(le_bytes(&matrix)), Arg::Value(u32::from(natural))]);
            CREATE_GDI_LAYOUT
        }
    };
    args.push(Arg::Block(vec![0; 4]));
    (slot, args)
}

/// 呼んだ方法の後の続き。
#[derive(Clone, Debug, Save)]
pub enum Step {
    /// DWriteCreateFactory を呼んだ。
    #[save(1)]
    Factory(#[save(1)] Job, #[save(2)] Asked),
    /// CreateTextLayout を呼んだ。
    #[save(2)]
    Made(#[save(1)] Job),
    /// 切り抜くために、レイアウトの寸法を聞いた。
    #[save(3)]
    Measured(#[save(1)] Job),
    /// Draw を呼んだ。
    #[save(4)]
    Painted {
        #[save(1)]
        job: Job,
        /// 渡した描き手。
        #[save(2)]
        renderer: u32,
    },
    /// レイアウトを放した。
    #[save(5)]
    Released(#[save(1)] u32),
    /// 工場を放した。
    #[save(6)]
    Finished,
}

/// 測っていない描き方の終わり。
fn unmeasured(api: &'static str) -> End {
    unsupported(api, D2d1Case::UnmeasuredText)
}

/// ゲストのオブジェクト `object` の `slot` 番の方法を呼び、`step` で続ける。
///
/// # 契約
/// - 拒む: 仮想関数の表が読めなければ access violation
/// - 後: 方法を呼んでいる
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 番号はどの値でも (表から読むだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, u32, u32, Vec<Arg>, Step) -> Result<Reply, End>)]
fn asked(ctx: &mut Ctx<'_, '_, D2d1>, object: u32, slot: u32, args: Vec<Arg>, step: Step) -> Result<Reply, End> {
    match ctx.method_at(ComObject(object), slot)? {
        Ok(function) => {
            let args = core::iter::once(Arg::Value(object)).chain(args).collect();
            Ok(sake::win::leaf::call(ctx, function, args, &super::Next::Layout(step)))
        }
        Err(raised) => Ok(raised),
    }
}

/// ID2D1RenderTarget::DrawTextLayout。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL のレイアウトかブラシ、測っていない選択肢なら `End`
/// - 後: 描いている間でなければ何も描かずに覚える。他はレイアウトを描き手で描く @test(sake::guests d2dlayout::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, SingleBits, SingleBits, ComObject, ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn draw_text_layout(ctx: &mut Ctx<'_, '_, D2d1>, (this, x, y, layout, brush, options): (ComObject, SingleBits, SingleBits, ComObject, ComObject, EnumNumber)) -> Result<Reply, End> {
    if layout.0 == 0 {
        return Err(unsupported(LAYOUT, D2d1Case::NullPointer));
    }
    if !ready(ctx, LAYOUT, this.0, Some(brush.0))? {
        return Ok(Reply::Return(0));
    }
    let job = Job { target: this.0, brush: brush.0, layout: layout.0, origin: [x.0, y.0], options: options.0, factory: None };
    begun(ctx, job)
}

/// レイアウトのできた `job` を描き始める。
///
/// # 契約
/// - 拒む: 測っていない選択肢なら `UnmeasuredText`
/// - 後: 切り抜くならレイアウトの寸法を聞き、他は描き手で描く @test(sake::guests d2dlayout::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描き手を作る途中で止まる
///
/// 篩型で絞らない: 続きはどれでも
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Job) -> Result<Reply, End>)]
fn begun(ctx: &mut Ctx<'_, '_, D2d1>, job: Job) -> Result<Reply, End> {
    if job.options & !(NO_SNAP | CLIP) != 0 {
        return Err(unmeasured(LAYOUT));
    }
    if job.options & CLIP != 0 {
        return asked(ctx, job.layout, GET_METRICS, vec![Arg::Block(vec![0; 36])], Step::Measured(job));
    }
    drawn(ctx, job)
}

/// 描き手を作って、レイアウトの Draw を呼ぶ。
///
/// # 契約
/// - 拒む: 描き手の区画を作れなければ `End`
/// - 後: Draw を呼んでいる @test(sake::guests d2dlayout::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描き手を作る途中で止まる
///
/// 篩型で絞らない: 続きはどれでも
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Job) -> Result<Reply, End>)]
fn drawn(ctx: &mut Ctx<'_, '_, D2d1>, job: Job) -> Result<Reply, End> {
    let painter = Painter { target: job.target, brush: job.brush, unsnapped: job.options & NO_SNAP != 0 };
    let renderer = create(ctx, LAYOUT, Object::Renderer(painter))?;
    let [x, y] = job.origin;
    asked(ctx, job.layout, DRAW, vec![Arg::Value(0), Arg::Value(renderer), Arg::Value(x), Arg::Value(y)], Step::Painted { job, renderer })
}

/// 渡した寸法の区画の `at` 番目の語。
fn metric(contents: &[Vec<u8>], at: usize) -> Option<u32> {
    let bytes = contents.first()?.get(at.checked_mul(4)?..)?.first_chunk()?;
    Some(u32::from_le_bytes(*bytes))
}

/// レイアウトの寸法 `metrics` (DWRITE_TEXT_METRICS) の幅と高さで切り抜きを積んでから描く。
///
/// # 契約
/// - 拒む: 寸法が足りないか、切り抜きの作れない原点なら `End`
/// - 後: 切り抜きを積んで、Draw を呼んでいる @test(sake::guests d2dlayout::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描き手を作る途中で止まる
///
/// 篩型で絞らない: 中身はどれでも
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Job, &[Vec<u8>]) -> Result<Reply, End>)]
fn clipped(ctx: &mut Ctx<'_, '_, D2d1>, job: Job, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let (Some(width), Some(height)) = (metric(contents, 5), metric(contents, 6)) else { return Err(state("レイアウトの寸法を書く場所")) };
    let [x, y] = reals(job.origin);
    let [width, height] = reals([width, height]);
    let held = change(ctx, LAYOUT, job.target)?;
    let canvas = held.canvas();
    let clip = Clip::new(&canvas, [x, y, x + width, y + height]).map_err(|case| unsupported(LAYOUT, D2d1Case::from(case)))?;
    held.scene.push();
    held.queue.add(Drawn::Push(clip));
    drawn(ctx, job)
}

/// 呼んだ方法の答え `result` と、引数の中身 `contents` を受けて続ける。
///
/// # 契約
/// - 拒む: 失敗した HRESULT は `UnmeasuredText`
/// - 後: 次の方法を呼ぶか、呼び出し元へ戻る @test(sake::guests d2dlayout::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 続きの失敗
///
/// 篩型で絞らない: 答えはどの値でも
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Step, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(super) fn returned(ctx: &mut Ctx<'_, '_, D2d1>, step: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let made = |at: usize| contents.get(at).and_then(|bytes| bytes.first_chunk()).map(|word| u32::from_le_bytes(*word)).filter(|_| result & 0x8000_0000 == 0).ok_or(unmeasured(TEXT));
    match step {
        Step::Factory(job, text) => {
            let factory = made(1)?;
            let (slot, args) = creation(text);
            asked(ctx, factory, slot, args, Step::Made(Job { factory: Some(factory), ..job }))
        }
        Step::Made(job) => {
            // 作ったレイアウトは、終わりの引数。
            let layout = contents.last().and_then(|bytes| bytes.first_chunk()).map(|word| u32::from_le_bytes(*word)).filter(|_| result & 0x8000_0000 == 0).ok_or(unmeasured(TEXT))?;
            begun(ctx, Job { layout, ..job })
        }
        Step::Measured(job) => {
            if result & 0x8000_0000 != 0 {
                return Err(unmeasured(LAYOUT));
            }
            clipped(ctx, job, contents)
        }
        Step::Painted { job, renderer } => {
            if result & 0x8000_0000 != 0 {
                return Err(unmeasured(LAYOUT));
            }
            release(ctx, (ComObject(renderer),))?;
            if job.options & CLIP != 0 {
                let held = change(ctx, LAYOUT, job.target)?;
                if held.scene.pop(held.state.tags) {
                    held.queue.add(Drawn::Pop);
                }
            }
            match job.factory {
                Some(factory) => asked(ctx, job.layout, RELEASE, Vec::new(), Step::Released(factory)),
                None => Ok(Reply::Return(0)),
            }
        }
        Step::Released(factory) => asked(ctx, factory, RELEASE, Vec::new(), Step::Finished),
        Step::Finished => Ok(Reply::Return(0)),
    }
}

/// ID2D1RenderTarget::DrawText。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の文字列か書式かブラシか長方形、知らない測り方なら `End`
/// - 後: 描いている間でなければ何も描かずに覚える。他は DirectWrite の工場を作ってレイアウトを作る。GDI の測り方は、描画先の DPI と変換で GDI に合わせたレイアウトを作る @test(sake::guests d2dlayout::the_default_host_matches_windows) @test(sake::guests d2dgdilayout::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, DataLength, ComObject, Va, ComObject, EnumNumber, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn draw_text(ctx: &mut Ctx<'_, '_, D2d1>, (this, string, length, format, rect, brush, options, measuring): (ComObject, Va, DataLength, ComObject, Va, ComObject, EnumNumber, EnumNumber)) -> Result<Reply, End> {
    given(TEXT, &[string, rect])?;
    if format.0 == 0 {
        return Err(unsupported(TEXT, D2d1Case::NullPointer));
    }
    let [left, top, right, bottom] = match ctx.read_or_raise::<[u32; 4]>(rect)? {
        Ok(words) => words,
        Err(raised) => return Ok(raised),
    };
    if !ready(ctx, TEXT, this.0, Some(brush.0))? {
        return Ok(Reply::Return(0));
    }
    if measuring.0 > NATURAL_GDI {
        return Err(unmeasured(TEXT));
    }
    let held = target(ctx.dll(), TEXT, this.0)?;
    let gdi = (measuring.0 != 0).then(|| Compatible { pixels: dips(held.dots).bits(), matrix: held.state.matrix, natural: measuring.0 == NATURAL_GDI });
    let [wide, high] = [Real::from_bits(right) - Real::from_bits(left), Real::from_bits(bottom) - Real::from_bits(top)];
    let job = Job { target: this.0, brush: brush.0, layout: 0, origin: [left, top], options: options.0, factory: None };
    let text = Asked { string: string.get(), length: length.0, format: format.0, size: [wide.bits(), high.bits()], gdi };
    let function = ctx.function_address(Dll::Dwrite, "DWriteCreateFactory")?;
    let args = vec![Arg::Value(0), Arg::Block(FACTORY.to_vec()), Arg::Block(vec![0; 4])];
    Ok(sake::win::leaf::call(ctx, function, args, &super::Next::Layout(Step::Factory(job, text))))
}

/// `this` の描き手。
fn painter(ctx: &Ctx<'_, '_, D2d1>, api: &'static str, this: u32) -> Result<Painter, End> {
    match ctx.dll().objects.kind_ref(this) {
        Some(Object::Renderer(painter)) => Ok(*painter),
        _ => Err(stranger(api)),
    }
}

/// IDWriteTextRenderer::QueryInterface。
///
/// # 契約
/// - 拒む: 描き手でないポインタ、NULL の IID か出力先なら `End`
/// - 後: IUnknown・IDWritePixelSnapping・IDWriteTextRenderer には自分と S_OK、他は NULL と E_NOINTERFACE @test(sake::guests d2dlayout::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn query_renderer(ctx: &mut Ctx<'_, '_, D2d1>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextRenderer::QueryInterface";
    painter(ctx, API, this.0)?;
    let iid = match wanted_iid(ctx, API, iid, out)? {
        Ok(iid) => iid,
        Err(raised) => return Ok(raised),
    };
    let (answer, code) = if ANSWERED.contains(&iid) { (this.0, S_OK) } else { (0, E_NOINTERFACE) };
    if answer != 0 {
        ctx.dll_mut().objects.add_ref(answer, stranger(API))?;
    }
    Ok(Reply::after(ctx.write_or_raise(out, &answer.to_le_bytes())?, Reply::Return(code)))
}

/// `value` の語を `out` へ書いて S_OK。
fn told(ctx: &mut Ctx<'_, '_, D2d1>, out: Va, value: &[u32]) -> Result<Reply, End> {
    Ok(Reply::after(ctx.write_or_raise(out, &le_bytes(value))?, Reply::Return(S_OK)))
}

/// IDWritePixelSnapping::IsPixelSnappingDisabled。
///
/// # 契約
/// - 拒む: 描き手でないポインタか NULL の出力先なら `End`
/// - 後: D2D1_DRAW_TEXT_OPTIONS_NO_SNAP なら TRUE @test(sake::guests d2dlayout::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn snapping_disabled(ctx: &mut Ctx<'_, '_, D2d1>, (this, _context, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextRenderer::IsPixelSnappingDisabled";
    let painter = painter(ctx, API, this.0)?;
    given(API, &[out])?;
    told(ctx, out, &[u32::from(painter.unsnapped)])
}

/// IDWritePixelSnapping::GetCurrentTransform。
///
/// # 契約
/// - 拒む: 描き手でないポインタか NULL の出力先なら `End`
/// - 後: 描画先の変換の行列 @test(sake::guests d2dlayout::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn current_transform(ctx: &mut Ctx<'_, '_, D2d1>, (this, _context, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextRenderer::GetCurrentTransform";
    let painter = painter(ctx, API, this.0)?;
    given(API, &[out])?;
    let matrix = target(ctx.dll(), API, painter.target)?.state.matrix;
    told(ctx, out, &matrix)
}

/// 一インチの点の数 `dots` の、1 DIP の画素の数 (横)。
fn dips([across, _]: [Real; 2]) -> Real {
    across / Real::from_int(96)
}

/// IDWritePixelSnapping::GetPixelsPerDip。
///
/// # 契約
/// - 拒む: 描き手でないポインタか NULL の出力先なら `End`
/// - 後: 描画先の横の DPI ÷ 96 @test(sake::guests d2dlayout::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn pixels_per_dip(ctx: &mut Ctx<'_, '_, D2d1>, (this, _context, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextRenderer::GetPixelsPerDip";
    let painter = painter(ctx, API, this.0)?;
    given(API, &[out])?;
    let dots = target(ctx.dll(), API, painter.target)?.dots;
    told(ctx, out, &[dips(dots).bits()])
}

/// IDWriteTextRenderer::DrawGlyphRun。
///
/// # 契約
/// - 拒む: 描き手でないポインタ、描く効果があるか、DrawGlyphRun の拒む並びなら `End`
/// - 後: 描き手のブラシで ID2D1RenderTarget::DrawGlyphRun と同じに描く @test(sake::guests d2dlayout::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並びを読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Real, Real, EnumNumber, Va, Va, ComObject)) -> Result<Reply, End>)]
pub(super) fn renderer_glyph_run(ctx: &mut Ctx<'_, '_, D2d1>, (this, _context, x, y, measuring, run, _description, effect): (ComObject, Va, Real, Real, EnumNumber, Va, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextRenderer::DrawGlyphRun";
    let painter = painter(ctx, API, this.0)?;
    if effect.0 != 0 {
        return Err(unmeasured(API));
    }
    glyph_run(ctx, painter.target, [x, y], run, painter.brush, measuring.0)
}

/// 下線と取り消し線の長方形を塗る。`words` は幅・太さ・基線からのずれ・読む向き・測り方。GDI の測り方の線は、画素の境に置き、描画先の設定によらず縁をぼかさない。
///
/// # 契約
/// - 拒む: 右から左の線と、[`inked`] の断るブラシなら `End`
/// - 後: 原点の右へ幅、ずれの下へ太さの長方形を塗る @test(sake::guests d2dlayout::the_default_host_matches_windows) @test(sake::guests d2dgdilayout::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
///
/// 篩型で絞らない: 語はどの値でも
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, Painter, [Real; 2], [u32; 5]) -> Result<Reply, End>)]
fn ruled(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, painter: Painter, [x, y]: [Real; 2], [width, thickness, offset, direction, measuring]: [u32; 5]) -> Result<Reply, End> {
    if direction != 0 {
        return Err(unmeasured(api));
    }
    let [width, thickness, offset] = reals([width, thickness, offset]);
    let top = y + offset;
    let rect = [x, top, x + width, top + thickness];
    paint(ctx, api, painter.target, |dll, canvas: Canvas| {
        // GDI の測り方の線は、画素の境に置いて縁をぼかさない。
        let smooth = canvas.smooth && measuring == 0;
        let snapped = if measuring == 0 { None } else { hinted(canvas.matrix, rect) };
        let (canvas, rect) = match snapped {
            Some(snapped) => (Canvas { matrix: IDENTITY, smooth, ..canvas }, snapped),
            None => (Canvas { smooth, ..canvas }, rect),
        };
        inked(dll, api, painter.brush, (&canvas, canvas.place(rect).map_err(D2d1Case::from)))
    })?;
    Ok(Reply::Return(S_OK))
}

/// IDWriteTextRenderer::DrawUnderline。
///
/// # 契約
/// - 拒む: 描き手でないポインタ、描く効果、右から左の線なら `End`
/// - 後: 下線の長方形を塗る @test(sake::guests d2dlayout::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Real, Real, Va, ComObject)) -> Result<Reply, End>)]
pub(super) fn draw_underline(ctx: &mut Ctx<'_, '_, D2d1>, (this, _context, x, y, line, effect): (ComObject, Va, Real, Real, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextRenderer::DrawUnderline";
    let painter = painter(ctx, API, this.0)?;
    given(API, &[line])?;
    if effect.0 != 0 {
        return Err(unmeasured(API));
    }
    match ctx.read_or_raise::<[u32; 8]>(line)? {
        Ok([width, thickness, offset, _height, direction, _flow, _locale, measuring]) => ruled(ctx, API, painter, [x, y], [width, thickness, offset, direction, measuring]),
        Err(raised) => Ok(raised),
    }
}

/// IDWriteTextRenderer::DrawStrikethrough。
///
/// # 契約
/// - 拒む: 描き手でないポインタ、描く効果、右から左の線なら `End`
/// - 後: 取り消し線の長方形を塗る @test(sake::guests d2dlayout::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Real, Real, Va, ComObject)) -> Result<Reply, End>)]
pub(super) fn draw_strikethrough(ctx: &mut Ctx<'_, '_, D2d1>, (this, _context, x, y, line, effect): (ComObject, Va, Real, Real, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextRenderer::DrawStrikethrough";
    let painter = painter(ctx, API, this.0)?;
    given(API, &[line])?;
    if effect.0 != 0 {
        return Err(unmeasured(API));
    }
    match ctx.read_or_raise::<[u32; 7]>(line)? {
        Ok([width, thickness, offset, direction, _flow, _locale, measuring]) => ruled(ctx, API, painter, [x, y], [width, thickness, offset, direction, measuring]),
        Err(raised) => Ok(raised),
    }
}
