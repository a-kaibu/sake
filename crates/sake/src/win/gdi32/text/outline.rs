//! W の文字の関数: 輪郭の書体の寸法 (GetOutlineTextMetricsW)。
//!
//! 日本語の Windows (808 の PC、guest/widefont.ja-golden) で、体験版 47d8 と同じ高さ 64・幅 32・太さ 100・文字集合
//! DEFAULT_CHARSET・品質 PROOF の「ＭＳ ゴシック」を 8 ビットの DIB の DC に選んで測った。測った形
//! ([`system::bilevel::measured`]) の他は断る。

use crate::win::gdi32::text::TextDc;
use crate::guest::Va;
use crate::win::args::{DataLength, Hdc};
use super::outlinetm::wide_whole;
use super::system::{self, SHIFTJIS_CHARSET, SystemError};
use super::{sysfont_of, system_error, system_longs, wire, written_true};
use crate::end::End;
use crate::run::CodePage;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Gdi32Case;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;
use crate::win::gdi32::api::dc_ref_of;

/// 輪郭の書体の寸法の W の関数。
pub static APIS: [Api; 1] = [
    api!(Gdi32, "GetOutlineTextMetricsW", get_outline_text_metrics_w),
];

/// 大きさの足りない出力先の、測った大きさ。
const TRUNCATED: u32 = 212;

/// GetOutlineTextMetricsW: 輪郭の書体の寸法と名前。
///
/// # 契約
/// - 拒む: DC でないハンドル、機械のフォントでないか測った形 ([`system::bilevel::measured`]) でないフォント、932 でない画面、SHIFTJIS_CHARSET (932 の DEFAULT_CHARSET も) の他の文字集合、
///   NULL の出力先の 0 でない大きさ、216 と名前の全体の大きさと 212 の他の大きさ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら全体の大きさ。他は大きさの分だけ書いて、大きさ (全体が収まれば全体の大きさ) を返す。最後のエラーは変えない @test(sake::guests widefont_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, DataLength, Va)) -> Result<Reply, End>)]
fn get_outline_text_metrics_w(ctx: &mut Ctx<'_, '_, Gdi>, (dc, size, out): (Hdc, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "GetOutlineTextMetricsW";
    ctx.dll_mut().font_used(dc.0);
    let unmeasured = || unsupported(API, Gdi32Case::UnmeasuredWideFont);
    dc_ref_of(ctx.dll(), API, dc.0)?;
    let code_page = ctx.core().code_page;
    let (at, logical) = sysfont_of(ctx.dll(), TextDc::new(ctx.dll(), API, dc.0)?).ok_or_else(unmeasured)?;
    let refuse = |error: SystemError| system_error(API, error);
    let files = &ctx.dll().system;
    let found = system::bilevel::measured(files, at, logical).map_err(refuse)?;
    let m = system::metrics(files, at, logical).map_err(refuse)?;
    if m.charset != SHIFTJIS_CHARSET || code_page != CodePage::Japanese {
        return Err(unmeasured());
    }
    let chars = m.chars.wide(m.charset, code_page).ok_or_else(unmeasured)?;
    let text = wire::textmetricw_bytes(wire::longs(system_longs(&m)).ok_or_else(unmeasured)?, chars, [0, 0, 0, m.pitch_and_family, m.charset]);
    let bytes = wide_whole(found.face, found.size.square().ok_or_else(unmeasured)?, found.bold, &text, code_page).map_err(refuse)?;
    let whole = u32::try_from(bytes.len()).map_err(|_| unmeasured())?;
    match (out.get(), size.0) {
        (0, 0) => Ok(Reply::Return(whole)),
        (0, _) => Err(unmeasured()),
        (_, size) if size == whole || size == TRUNCATED => {
            let written = usize::try_from(size).ok().and_then(|size| bytes.get(..size)).ok_or_else(unmeasured)?;
            written_true(ctx, API, out.get(), written)?;
            Ok(Reply::Return(size))
        }
        _ => Err(unmeasured()),
    }
}
