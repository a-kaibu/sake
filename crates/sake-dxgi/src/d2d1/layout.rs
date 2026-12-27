//! DrawText と DrawTextLayout: レイアウトの Draw に、自分の描き手を渡す。
//!
//! 決まりは Windows 実機 (guest/d2dlayout.golden) で測った:
//! - DrawText は渡された書式から、長方形の幅と高さのレイアウトを作り、左上を原点に DrawTextLayout と同じに描く。
//! - D2D1_DRAW_TEXT_OPTIONS_CLIP は、原点からレイアウトの幅と高さの長方形で切り抜く。切り抜きは今の滑らかさに従う。
//! - 下線と取り消し線は、FillRectangle と同じに塗る長方形。

use sake_d2d1_core::places::extent;
use sake::end::End;
use sake::guest::{Va, le_bytes};
use sake::win::Reply;
use sake::win::api::{Dll, unsupported};
use sake::win::args::{ComObject, DataLength, EnumNumber, SingleBits};
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::guid;
use sake_save::Save;
use sake_vector::real::Real;
use super::D2d1;
use super::cases::D2d1Case;
use super::draw::ready;
use super::object::{Object, given, stranger};
use super::target::target;
use self::renderer::dips;
use self::steps::begun;

mod renderer;
mod steps;
pub(super) use renderer::{query_renderer, snapping_disabled, current_transform, pixels_per_dip, renderer_glyph_run, draw_underline, draw_strikethrough};
pub(super) use steps::{returned};

/// DrawText の名前。
pub(super) const TEXT: &str = "ID2D1RenderTarget::DrawText";

/// DrawTextLayout の名前。
pub(super) const LAYOUT: &str = "ID2D1RenderTarget::DrawTextLayout";

/// IDWriteFactory::CreateTextLayout の番号。
const CREATE_TEXT_LAYOUT: u32 = 18;

/// IDWriteFactory::CreateGdiCompatibleTextLayout の番号。
const CREATE_GDI_LAYOUT: u32 = 19;

/// DWRITE_MEASURING_MODE_GDI_NATURAL。
const NATURAL_GDI: u32 = 2;

/// IDWriteTextLayout::Draw の番号。
pub(super) const DRAW: u32 = 58;

/// IDWriteTextLayout::GetMetrics の番号。
pub(super) const GET_METRICS: u32 = 60;

/// IUnknown::Release の番号。
pub(super) const RELEASE: u32 = 2;

/// D2D1_DRAW_TEXT_OPTIONS_NO_SNAP。
pub(super) const NO_SNAP: u32 = 1;

/// D2D1_DRAW_TEXT_OPTIONS_CLIP。
pub(super) const CLIP: u32 = 2;

/// IDWriteFactory の IID。
const FACTORY: [u8; 16] = guid(0xB859EE5A_D838_4B5B_A2E8_1ADC7D93DB48);

/// 描き手の持つもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Painter {
    /// 描画先。
    #[save(1)]
    pub(super) target: u32,
    /// ブラシ。
    #[save(2)]
    pub(super) brush: u32,
    /// 画素に揃えないか。
    #[save(3)]
    pub(super) unsnapped: bool,
}

/// 描くレイアウトと置き場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// 描画先。
    #[save(1)]
    pub(super) target: u32,
    /// ブラシ。
    #[save(2)]
    pub(super) brush: u32,
    /// レイアウト。
    #[save(3)]
    pub(super) layout: u32,
    /// 原点 (float のビット)。
    #[save(4)]
    pub(super) origin: [u32; 2],
    /// D2D1_DRAW_TEXT_OPTIONS。
    #[save(5)]
    pub(super) options: u32,
    /// DrawText の作った工場 (DrawTextLayout なら無い)。
    #[save(6)]
    pub(super) factory: Option<u32>,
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
pub(super) fn creation(text: Asked) -> (u32, Vec<Arg>) {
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
pub(super) fn unmeasured(api: &'static str) -> End {
    unsupported(api, D2d1Case::UnmeasuredText)
}

/// ID2D1RenderTarget::DrawTextLayout。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL のレイアウトかブラシ、測っていない選択肢なら `End`
/// - 後: 描いている間でなければ何も描かずに覚える。他はレイアウトを描き手で描く @test(sake::guests d2dlayout::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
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

/// ID2D1RenderTarget::DrawText。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の文字列か書式かブラシか長方形、知らない測り方なら `End`
/// - 後: 描いている間でなければ何も描かずに覚える。他は DirectWrite の工場を作ってレイアウトを作る。GDI の測り方は、描画先の DPI と変換で GDI に合わせたレイアウトを作る @test(sake::guests d2dlayout::the_default_host_matches_windows) @test(sake::guests d2dgdilayout::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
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
    let [wide, high] = extent([left, top, right, bottom].map(Real::from_bits));
    let job = Job { target: this.0, brush: brush.0, layout: 0, origin: [left, top], options: options.0, factory: None };
    let text = Asked { string: string.get(), length: length.0, format: format.0, size: [wide.bits(), high.bits()], gdi };
    let function = ctx.function_address(Dll::Dwrite, "DWriteCreateFactory")?;
    let args = vec![Arg::Value(0), Arg::Block(FACTORY.to_vec()), Arg::Block(vec![0; 4])];
    Ok(sake::win::leaf::call(ctx, function, args, &super::Next::Layout(Step::Factory(job, text))))
}

/// `this` の描き手。
pub(super) fn painter(ctx: &Ctx<'_, '_, D2d1>, api: &'static str, this: u32) -> Result<Painter, End> {
    match ctx.dll().objects.kind_ref(this) {
        Some(Object::Renderer(painter)) => Ok(*painter),
        _ => Err(stranger(api)),
    }
}
