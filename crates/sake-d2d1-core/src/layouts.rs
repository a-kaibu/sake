//! DrawText と DrawTextLayout: レイアウトの Draw に、自分の描き手を渡す。
//!
//! 決まりは Windows 実機 (guest/d2dlayout.golden) で測った:
//! - DrawText は渡された書式から、長方形の幅と高さのレイアウトを作り、左上を原点に DrawTextLayout と同じに描く。
//! - D2D1_DRAW_TEXT_OPTIONS_CLIP は、原点からレイアウトの幅と高さの長方形で切り抜く。切り抜きは今の滑らかさに従う。
//! - 下線と取り消し線は、FillRectangle と同じに塗る長方形。
//!
//! 途中の残りは続き ([`Waiting`]) に持つので、どこで保存しても続きから動く。

use sake_save::Save;
use sake_vector::real::Real;
use sake_winapi::args::{ComObject, DataLength, EnumNumber, SingleBits};
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::cases::D2d1Case;
use crate::drawing::{given, refused, words};
use crate::paints::{Painter, ready};
use crate::places::{extent, per_dip};

mod steps;
#[cfg(test)]
mod tests;

/// D2D1_DRAW_TEXT_OPTIONS_NO_SNAP。
const NO_SNAP: u32 = 1;
/// D2D1_DRAW_TEXT_OPTIONS_CLIP。
const CLIP: u32 = 2;
/// DWRITE_MEASURING_MODE_GDI_NATURAL。
const NATURAL_GDI: u32 = 2;

/// 描くレイアウトと置き場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// 描画先。
    target: u32,
    /// ブラシ。
    brush: u32,
    /// レイアウト。
    layout: u32,
    /// 原点 (float のビット)。
    origin: [u32; 2],
    /// D2D1_DRAW_TEXT_OPTIONS。
    options: u32,
    /// DrawText の作った工場 (DrawTextLayout なら無い)。
    factory: Option<u32>,
}

/// DrawText の渡した文字列と書式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Text {
    /// 文字列の番地。
    string: u32,
    /// 文字の数。
    length: u32,
    /// 書式。
    format: u32,
    /// 長方形の幅と高さ (float のビット)。
    size: [u32; 2],
    /// GDI の測り方なら、GDI に合わせたレイアウトの引数。
    gdi: Option<Compatible>,
}

/// GDI の測り方の DrawText が、GDI に合わせたレイアウトに渡すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Compatible {
    /// 1 DIP の画素の数 (float のビット)。
    pixels: u32,
    /// 描画先の変換の行列。
    matrix: [u32; 6],
    /// 自然な測り方か。
    natural: bool,
}

/// 頼みの後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Waiting {
    /// DWriteCreateFactory を呼んだ。
    Factory(Job, Text),
    /// CreateTextLayout を呼んだ。
    Made(Job),
    /// 切り抜くために、レイアウトの寸法を聞いた。
    Measured(Job),
    /// 描き手を作った。
    Rendering(Job),
    /// Draw を呼んだ。
    Painted {
        /// 描くもの。
        job: Job,
        /// 渡した描き手。
        renderer: u32,
    },
    /// 描き手を放した。
    Dropped(Job),
    /// レイアウトを放した。
    Released(u32),
    /// 工場を放した。
    Finished,
}

/// 文字を描くまでの頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Laying {
    /// ゲストの方法を呼ぶ。
    Call(Invoke),
    /// DWriteCreateFactory を呼ぶ。
    CreateFactory(Vec<Argument>),
    /// 描き手を作る。答えの値はそのポインタ。
    Renderer {
        /// 描画先。
        target: u32,
        /// ブラシ。
        brush: u32,
        /// 画素に揃えないか。
        unsnapped: bool,
    },
    /// 描き手を放す。
    Drop(u32),
}

impl Ask for Laying {
    type Reply = Returned;
}

type Stepped = Result<Step<Laying, Waiting>, Halt>;

/// 何も描かずに 0 を答える。
const fn done() -> Stepped {
    Ok(Step::Done(Answer::new(0)))
}

/// ID2D1RenderTarget::DrawTextLayout。
pub struct DrawTextLayout;

impl Operation for DrawTextLayout {
    type Args = (ComObject, SingleBits, SingleBits, ComObject, ComObject, EnumNumber);
    type State<'a> = Painter<'a>;
    type Ask = Laying;
    type Next = Waiting;

    /// # 契約
    /// - 拒む: 描画先でないか、NULL のレイアウトかブラシ、測っていない選択肢
    /// - 後: 描いている間でなければ何も描かずに覚える。他はレイアウトを描き手で描く @test(sake_d2d1_core::layouts::tests::a_layout_is_drawn_by_our_renderer) @test(sake::guests d2dlayout::the_default_host_matches_windows)
    fn start(mut painter: Painter<'_>, (this, x, y, layout, brush, options): Self::Args) -> Stepped {
        if layout.0 == 0 {
            return Err(refused(D2d1Case::NullPointer));
        }
        if !ready(painter.painting, this.0, Some(brush.0)).map_err(refused)? {
            return done();
        }
        let job = Job { target: this.0, brush: brush.0, layout: layout.0, origin: [x.0, y.0], options: options.0, factory: None };
        steps::begun(&mut painter, job)
    }

    /// # 契約
    /// - 拒む: 失敗した HRESULT
    /// - 後: 次の頼みか 0 @test(sake_d2d1_core::layouts::tests::a_layout_is_drawn_by_our_renderer)
    fn resume(painter: Painter<'_>, next: Waiting, returned: Returned) -> Stepped {
        steps::resume(painter, next, &returned)
    }
}

/// DrawText の引数。
type TextArgs = (ComObject, Va, DataLength, ComObject, Va, ComObject, EnumNumber, EnumNumber);

/// ID2D1RenderTarget::DrawText。
pub struct DrawText;

impl Operation for DrawText {
    type Args = TextArgs;
    type State<'a> = Painter<'a>;
    type Ask = Laying;
    type Next = Waiting;

    /// # 契約
    /// - 拒む: 描画先でないか、NULL の文字列か書式かブラシか長方形、知らない測り方
    /// - 後: 描いている間でなければ何も描かずに覚える。他は DirectWrite の工場を作る。GDI の測り方は、描画先の DPI と変換で GDI に合わせたレイアウトにする @test(sake_d2d1_core::layouts::tests::text_makes_a_layout_then_releases_it) @test(sake::guests d2dlayout::the_default_host_matches_windows) @test(sake::guests d2dgdilayout::the_default_host_matches_windows)
    fn start(mut painter: Painter<'_>, (this, string, length, format, rect, brush, options, measuring): Self::Args) -> Stepped {
        given(&[string, rect])?;
        if format.0 == 0 {
            return Err(refused(D2d1Case::NullPointer));
        }
        let [left, top, right, bottom] = words::<4>(&mut painter.guest, rect)?;
        if !ready(painter.painting, this.0, Some(brush.0)).map_err(refused)? {
            return done();
        }
        if measuring.0 > NATURAL_GDI {
            return Err(refused(D2d1Case::UnmeasuredText));
        }
        let held = painter.painting.drawn(this.0).ok_or_else(|| refused(D2d1Case::NotObject))?;
        let [across, _] = per_dip(held.drawing_dots());
        let gdi = (measuring.0 != 0).then(|| Compatible { pixels: across.bits(), matrix: held.state.matrix, natural: measuring.0 == NATURAL_GDI });
        let [wide, high] = extent([left, top, right, bottom].map(Real::from_bits));
        let job = Job { target: this.0, brush: brush.0, layout: 0, origin: [left, top], options: options.0, factory: None };
        let text = Text { string: string.get(), length: length.0, format: format.0, size: [wide.bits(), high.bits()], gdi };
        Ok(Step::Ask(Laying::CreateFactory(steps::factory_arguments()), Waiting::Factory(job, text)))
    }

    /// # 契約
    /// - 拒む: 失敗した HRESULT
    /// - 後: 次の頼みか 0 @test(sake_d2d1_core::layouts::tests::text_makes_a_layout_then_releases_it)
    fn resume(painter: Painter<'_>, next: Waiting, returned: Returned) -> Stepped {
        steps::resume(painter, next, &returned)
    }
}
