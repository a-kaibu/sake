//! ExtTextOutA と ExtTextOutW: 選択肢の矩形・進みの列・グリフの番号を読んで、文字列を描く。

use crate::win::args::{Coord, DataLength, Flags, Hdc};
use super::{Opts, Text, draw_text, drawn_bytes, read_units};
use super::laid::Pace;
use super::super::widths::is_no_dc;
use crate::end::End;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::Gdi32Case;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;
use crate::win::gdi32::surface::Area;
use crate::win::{Reply, WinError};

/// ETO_OPAQUE: 渡した矩形を背景の色で塗る。
const OPAQUE: u32 = 2;
/// ETO_CLIPPED: 渡した矩形で文字を切る。
const CLIPPED: u32 = 4;
/// ETO_GLYPH_INDEX: 文字列は面のグリフの番号。
const GLYPH_INDEX: u32 = 0x10;
/// ETO_IGNORELANGUAGE: 文字の並べ替えをしない。
const IGNORE_LANGUAGE: u32 = 0x1000;
/// ETO_PDY: 進みの列は横と上への組。
const PAIRS: u32 = 0x2000;
/// 答えも画素も変えない選択肢: 1 と、ETO_NUMERICSLOCAL・ETO_NUMERICSLATIN と、ETO_REVERSE_INDEX_MAP。
const IDLE: u32 = 0x1_0C01;

/// ExtTextOut の、文字列の他の引数。
struct Request {
    dc: u32,
    at: (i64, i64),
    options: u32,
    rect: u32,
    len: u32,
    steps: u32,
}

impl Request {
    /// ExtTextOut の、文字列の他の引数から作る。
    fn new((dc, x, y): (Hdc, Coord, Coord), options: Flags, rect: Va, len: DataLength, steps: Va) -> Request {
        Request { dc: dc.0, at: (i64::from(x.0.cast_signed()), i64::from(y.0.cast_signed())), options: options.0, rect: rect.get(), len: len.0, steps: steps.get() }
    }

    /// 選択肢の矩形と進みの列を読む。
    ///
    /// # 契約
    /// - 拒む: 測っていない選択肢なら `OtherTextOutOptions`、読めない矩形・進みの列なら `End`
    /// - 後: ETO_OPAQUE と ETO_CLIPPED の矩形 (角はどちらの順でも入れ替える。NULL ならどちらも無い) と進みの列 @test(sake::guests gdidraw::the_default_host_matches_windows) @test(sake::guests textoutw::the_default_host_matches_windows) @test(sake::guests textpace::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 読むために借りる
    fn read(&self, ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str) -> Result<Opts, End> {
        if self.options & !(OPAQUE | CLIPPED | GLYPH_INDEX | IGNORE_LANGUAGE | PAIRS | IDLE) != 0 {
            return Err(unsupported(api, Gdi32Case::OtherTextOutOptions));
        }
        let area = if self.rect == 0 {
            None
        } else {
            let [x0, y0, x1, y1] = abi::read_value::<[u32; 4]>(ctx.core().process, ctx.env(), Va::new(self.rect)).or_unsupported(api, Gdi32Case::UnreadableRectangle)?.map(|word| i64::from(word.cast_signed()));
            Some(Area { left: x0.min(x1), top: y0.min(y1), right: x0.max(x1), bottom: y0.max(y1) })
        };
        Ok(Opts { opaque: area.filter(|_| self.options & OPAQUE != 0), clip: area.filter(|_| self.options & CLIPPED != 0), pace: self.pace(ctx, api)? })
    }

    /// 文字列 `text` を描いて答える。
    ///
    /// # 契約
    /// - 拒む: [`Request::read`]・[`draw_text`] の拒むものなら `End`
    /// - 後: 進みの列の無い ETO_PDY は何もせず FALSE。他は選択肢に従って描いて TRUE。最後のエラーは、空でない文字列を ETO_GLYPH_INDEX・ETO_IGNORELANGUAGE・ETO_PDY のどれも無く描くと 0、他は変えない @test(sake::guests textoutw::the_default_host_matches_windows) @test(sake::guests textoutg::the_default_host_matches_windows) @test(sake::guests textpace::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 描きかけで止まることがある
    fn draw(&self, ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, text: &Text) -> Result<Reply, End> {
        let opts = self.read(ctx, api)?;
        if self.options & PAIRS != 0 && self.steps == 0 {
            return Ok(Reply::Return(0));
        }
        draw_text(ctx, api, self.dc, self.at, text, &opts)?;
        if self.len != 0 && self.options & (GLYPH_INDEX | IGNORE_LANGUAGE | PAIRS) == 0 {
            ctx.set_last_error(WinError::SUCCESS)?;
        }
        Ok(Reply::Return(1))
    }

    /// 進みの列を読む。
    ///
    /// # 契約
    /// - 拒む: 長さが溢れるか、読めない列なら `End`
    /// - 後: NULL なら文字の幅、ETO_PDY なら横と上への組、他は横の進みの列 @test(sake::guests textpace::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 読むために借りる
    fn pace(&self, ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str) -> Result<Pace, End> {
        if self.steps == 0 {
            return Ok(Pace::Natural);
        }
        let each = if self.options & PAIRS == 0 { 4 } else { 8 };
        let bytes = usize::try_from(self.len).ok().and_then(|len| len.checked_mul(each)).ok_or(unsupported(api, Gdi32Case::TooWide))?;
        let bytes = if bytes == 0 { Vec::new() } else { abi::read_vec(ctx.core().process, ctx.env(), Va::new(self.steps), bytes).or_unsupported(api, Gdi32Case::UnreadableDx)? };
        let steps: Vec<i32> = bytes.as_chunks::<4>().0.iter().map(|word| i32::from_le_bytes(*word)).collect();
        Ok(if self.options & PAIRS == 0 { Pace::Across(steps) } else { Pace::Pairs(steps.as_chunks::<2>().0.to_vec()) })
    }
}

/// GDI の ExtTextOutA: 選択肢つきで文字列を描く。
///
/// # 契約
/// - 前: `text` に長さの分だけゲストのメモリがある。`dx` が NULL でなければ文字の数の INT (ETO_PDY なら組) がある
/// - 拒む: 番号の文字列 (ETO_GLYPH_INDEX)、読めない文字列、[`Request::draw`] の拒むものなら `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で FALSE。他は [`Request::draw`] の答え @test(sake::guests gdidraw::the_default_host_matches_windows) @test(sake::guests textpace::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。描きかけで止まることがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Flags, Va, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn ext_text_out_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, options, rect, text, len, steps): (Hdc, Coord, Coord, Flags, Va, Va, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "ExtTextOutA";
    if dc.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    if options.0 & GLYPH_INDEX != 0 {
        return Err(unsupported(API, Gdi32Case::OtherTextOutOptions));
    }
    let request = Request::new((dc, x, y), options, rect, len, steps);
    let bytes = drawn_bytes(ctx, API, dc.0, text.get(), len.0)?;
    request.draw(ctx, API, &Text::Ansi(bytes))
}

/// GDI の ExtTextOutW: 選択肢つきで UTF-16 の文字列か、面のグリフの番号の列を描く。
///
/// # 契約
/// - 前: `text` に長さの分だけゲストのメモリがある。`dx` が NULL でなければ文字の数の INT (ETO_PDY なら組) がある
/// - 拒む: 負の長さ、読めない文字列、[`Request::draw`] の拒むものなら `End`
/// - 後: DC でないハンドルは ERROR_INVALID_HANDLE で FALSE。長さが正で NULL の文字列は何もせず FALSE。他は [`Request::draw`] の答え @test(sake::guests textoutw::the_default_host_matches_windows) @test(sake::guests textoutg::the_default_host_matches_windows) @test(sake::guests textpace::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。描きかけで止まることがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Flags, Va, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn ext_text_out_w(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, options, rect, text, len, steps): (Hdc, Coord, Coord, Flags, Va, Va, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "ExtTextOutW";
    if is_no_dc(ctx.dll(), dc.0) {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    if text.get() == 0 && len.0 != 0 {
        return Ok(Reply::Return(0));
    }
    let request = Request::new((dc, x, y), options, rect, len, steps);
    let units = read_units(ctx, API, text.get(), len.0)?;
    let text = if options.0 & GLYPH_INDEX == 0 { Text::Wide(units) } else { Text::Glyphs(units) };
    request.draw(ctx, API, &text)
}
