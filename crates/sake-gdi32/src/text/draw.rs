//! GDI のテキスト描画の表と、他の crate が文字を描く口。処理は [`sake_gdi32_core::textdraw`]。

use sake::end::End;
use sake_geom::Point;
use sake::win::api::{Api, api};
use sake::win::args::{Coord, Hdc};
use sake::win::ctx::Ctx;
use sake::win::step::{Guest, ended};
use sake_gdi32_core::textdraw::{self, Writing};

use crate::Gdi;
use crate::draw::Target;
use crate::surface::Rgb;

pub use sake_gdi32_core::textdraw::{Behind, Frame, Smoothing};

/// GDI のテキスト描画の API。
pub static APIS: [Api; 4] = [
    api!(Gdi32, "TextOutA", narrow pure(writing) textdraw::text_out_a),
    api!(Gdi32, "TextOutW", narrow pure(writing) textdraw::text_out_w),
    api!(Gdi32, "ExtTextOutA", pure(writing) textdraw::ext_text_out_a),
    api!(Gdi32, "ExtTextOutW", pure(writing) textdraw::ext_text_out_w),
];

/// 文字を描く関数の借りるもの。
fn writing<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Writing<'a> {
    let (process, code_page) = (ctx.core().process, ctx.core().code_page);
    let (gdi, _, _, env) = ctx.layers();
    Writing { table: gdi, guest: Guest::new(env, process), code_page }
}

/// 選んだフォントで並べた文字列の、幅・行の高さ・行の上の高さ (user32 のコントロールの文字の置き方)。
///
/// # 契約
/// - 拒む: [`textdraw::label_size`] の拒むものなら `End`
/// - 後: [`textdraw::label_size`] の答え @test(sake::guests dxmenu::the_default_host_matches_windows)
pub(crate) fn label_size(gdi: &Gdi, api: &'static str, dc: u32, text: &[u8]) -> Result<(i64, i64, i64), End> {
    textdraw::label_size(gdi, dc, text).map_err(|halt| ended(api, halt))
}

/// DC `dc` の書体の文字列を、面 `target` の左上 `at` に、背景を塗らずに色 `color` で描く (user32 のコントロールの文字)。
///
/// # 契約
/// - 拒む: [`textdraw::label`] の拒むものなら `End`
/// - 後: 文字の画素だけを書く @test(sake::guests dxmenu::the_default_host_matches_windows)
pub(crate) fn label(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, target: &Target, at: (i64, i64), text: &[u8], look: (Rgb, Smoothing)) -> Result<(), End> {
    textdraw::label(writing(ctx), dc, target, Point { x: at.0, y: at.1 }, text, look).map_err(|halt| ended(api, halt))
}

/// 位置 `at` に、グリフの列 `glyphs` を進みの列 `steps` で描く (usp10 の描画)。
///
/// # 契約
/// - 拒む: [`textdraw::glyph_run`] の拒むもの
/// - 後: [`textdraw::glyph_run`] の描画 @test(sake::guests uspdraw::the_default_host_matches_windows) @test(sake::guests uspdrawp::the_default_host_matches_windows)
pub fn glyph_run(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: Hdc, at: (Coord, Coord), run: (Vec<u16>, Vec<i32>), frame: Frame) -> Result<(), End> {
    textdraw::glyph_run(writing(ctx), dc, at, run, frame).map_err(|halt| ended(api, halt))
}
