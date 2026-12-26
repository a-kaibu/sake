//! GDI のテキスト描画: TextOutA・TextOutW と、[`ext`] の ExtTextOutA・ExtTextOutW。選んだフォントがメモリのフォント
//! (AddFontMemResourceEx) のときの画素の規則は Windows 実機 (guest/gdidraw.golden) で測った:
//!
//! - 画素はグリフのアウトラインの走査変換 (textfont.rs)。文字の色で、クリップと面の範囲で切る。
//! - 揃え: TA_RIGHT なら x から幅を引き、TA_CENTER なら半分 (奇数の幅は大きい方、guest/textpace.golden) を引く。TA_BOTTOM なら
//!   y から高さを、TA_BASELINE なら上がりを引く。
//! - 不透明 (OPAQUE) なら文字の範囲 (x, y, 幅, 高さ) を先に背景の色で塗る。
//! - ETO_OPAQUE は、文字の範囲を塗る前に渡した矩形も背景で塗り (角はどちらの順でも)、ETO_CLIPPED は
//!   文字と文字の範囲の背景を矩形で切る (guest/textoutw.golden)。dx の列は文字ごとのペンの進みを取り替える ([`laid`])。
//!
//! 機械のフォント (MS ゴシック) は ClearType で描く ([`super::cleartype`]、guest/textsys.golden): 画素の
//! 三色の濃さで文字の色と下の色を混ぜる。不透明の背景は、文字の範囲の左右を 1 画素ずつ広げた矩形と文字の像の列を
//! 合わせた幅で塗る。

use crate::text::TextDc;
use sake::guest::Va;
use sake::win::args::{Coord, DataLength, Hdc};
use crate::cases::Gdi32Case;
use crate::api::dc_ref_of;
use crate::draw::{Pixels, fill, paint, Target, draw_target, selects_default_bitmap};
use crate::entry::solid_raw;
use crate::surface::{Area, Depth, Region, Rgb, from_raw, to_raw};
use super::cleartype::{self, Levels};
use super::font::Font;
use super::extents::read_units;
use super::ttf::{self, Ttf};
use super::widths::is_no_dc;
use super::raster::raster_of;
use super::smooth::{Trace, bytes_trace, text_trace};
use super::{memfont_of, sysfont_of, system, system_codes, system_error};
use self::ext::{ext_text_out_a, ext_text_out_w};
use self::laid::{Laid, Marks, Pace, arranged, memory_line, raster_line};
pub(super) use self::laid::spaced;
use crate::{Brush, Hgdi, SYSTEM_FONT};
use sake::end::End;
use sake::win::api::{Api, api, unsupported};
use sake::win::{Reply, WinError};
use sake::win::ctx::Ctx;
use crate::Gdi;
use crate::Object;
use crate::windowed::Pane;
use sake::run::CodePage;
use sake::win::args::Hwnd;
use sake::win::geom::Rect;
use sake::win::kernel32::codepage::wide;

/// GDI のテキスト描画の API。
pub static APIS: [Api; 4] = [
    api!(Gdi32, "TextOutA", text_out_a),
    api!(Gdi32, "TextOutW", text_out_w),
    api!(Gdi32, "ExtTextOutA", ext_text_out_a),
    api!(Gdi32, "ExtTextOutW", ext_text_out_w),
];

pub(crate) mod ext;
mod laid;
mod unseen;

/// 文字列のバイトを符号位置に (測ったのは ASCII)。
fn cps_of(bytes: &[u8]) -> Option<Vec<u32>> {
    let mut out = Vec::new();
    for &b in bytes {
        if !(0x20..=0x7E).contains(&b) {
            return None;
        }
        out.push(u32::from(b));
    }
    Some(out)
}

/// 揃えを適用した描画の起点: (左上天揃えの x, y)。
///
/// # 契約
/// - 後: 右揃えは幅、中央は幅の半分 (奇数の幅は大きい方)、下は高さ、基線は上がりだけ戻った起点 @kani(gdi_text_aligned)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
const fn aligned(align: u32, x: i64, y: i64, width: i64, height: i64, ascent: i64) -> (i64, i64) {
    // TA_LEFT 0・TA_RIGHT 2・TA_CENTER 6、TA_TOP 0・TA_BOTTOM 8・TA_BASELINE 24。
    let x = match align & 6 {
        2 => x.wrapping_sub(width),
        6 => x.wrapping_add(width.wrapping_neg() >> 1),
        _ => x,
    };
    let y = match align & 0x18 {
        0x08 => y.wrapping_sub(height),
        0x18 => y.wrapping_sub(ascent),
        _ => y,
    };
    (x, y)
}

/// 文字の画素の決め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Smoothing {
    /// フォントの品質の通り。
    Font,
    /// 品質によらず、白黒の画素 (使えないコントロールの文字は、白黒の面に描いてから色を付けて写される)。
    Never,
}

/// 背景の形が不透明のときに、文字の後ろを塗る範囲。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Behind {
    /// 並べた文字の範囲 (進みの和の左右 1 画素先までと、文字の画素の範囲)。
    #[default]
    Own,
    /// 始まりからこの幅まで (ClearType で描くグリフがあれば、左右へ 1 画素ずつ広い)。
    Row(i32),
    /// 塗らない (行の後ろを先に塗った続きの部分)。
    Nothing,
}

/// テキスト描画の選択肢 (ExtTextOut の拡張分)。
struct Opts {
    /// 背景で塗る矩形 (ETO_OPAQUE)。
    opaque: Option<Area>,
    /// 文字を切る矩形 (ETO_CLIPPED)。
    clip: Option<Area>,
    /// 文字の後ろを塗る範囲。
    behind: Behind,
    /// 文字ごとのペンの進み (dx の列)。
    pace: Pace,
}

impl Opts {
    /// TextOut の選択肢 (何も無い)。
    const PLAIN: Opts = Opts { opaque: None, clip: None, behind: Behind::Own, pace: Pace::Natural };
}

/// 描く文字列。
enum Text {
    /// A の関数のバイト。
    Ansi(Vec<u8>),
    /// W の関数の UTF-16 の単位。
    Wide(Vec<u16>),
    /// 面のグリフの番号 (ETO_GLYPH_INDEX)。
    Glyphs(Vec<u16>),
}

impl Text {
    /// 描く文字が無いか。
    ///
    /// # 契約
    /// - 後: 切れ端が空なら真 @test(sake::guests textkeep::the_default_host_matches_windows)
    const fn is_empty(&self) -> bool {
        match self {
            Text::Ansi(bytes) => bytes.is_empty(),
            Text::Wide(units) | Text::Glyphs(units) => units.is_empty(),
        }
    }

    /// 機械のフォントで描くと残る跡。
    ///
    /// # 契約
    /// - 後: 文字は [`text_trace`]、バイトは [`bytes_trace`]。グリフの番号は文字が分からないので [`Trace::Unsettled`] @test(sake::guests textkeep::the_default_host_matches_windows)
    fn trace(&self) -> Trace {
        match self {
            Text::Ansi(bytes) => bytes_trace(bytes),
            Text::Wide(units) => text_trace(units),
            Text::Glyphs(_) => Trace::Unsettled,
        }
    }
}

/// メモリのフォントで描く文字列のグリフの番号。
///
/// # 契約
/// - 拒む: A の関数の ASCII (0x20 から 0x7E) でないバイトは `NonAsciiChar`、W の関数の面に無い文字は Windows がつないだ別のフォントから描くので `LinkedFontGlyph`
/// - 後: 文字ごとの番号。面に無い ASCII の文字と、番号で渡した面に無い番号は 0 @test(sake::guests gdidraw::the_default_host_matches_windows) @test(sake::guests textoutw::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (表を引くだけ)
fn memory_glyphs(api: &'static str, font: &Ttf, text: &Text) -> Result<Vec<u16>, End> {
    match text {
        Text::Ansi(bytes) => {
            let codes = cps_of(bytes).ok_or(unsupported(api, Gdi32Case::NonAsciiChar))?;
            Ok(codes.into_iter().map(|code| ttf::glyph_of(font, code)).collect())
        }
        Text::Wide(units) => {
            let found = |unit: &u16| font.cmap.iter().find(|(code, _)| *code == u32::from(*unit)).map(|(_, glyph)| *glyph);
            units.iter().map(found).collect::<Option<Vec<u16>>>().ok_or(unsupported(api, Gdi32Case::LinkedFontGlyph))
        }
        Text::Glyphs(glyphs) => Ok(glyphs.iter().map(|&glyph| if glyph < font.num_glyphs { glyph } else { 0 }).collect()),
    }
}

/// 機械のフォントで描く文字列の文字。
///
/// # 契約
/// - 拒む: A の関数の [`system_codes`] の拒むバイト、W の関数の制御文字 (0x00-0x1F・0x7F) は `ControlCharacter`、サロゲートは `UnmeasuredCharacter`
/// - 後: 文字ごとの符号位置か番号 @test(sake::guests textsys::the_default_host_matches_windows) @test(sake::guests textoutg::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
fn system_letters(api: &'static str, face: system::SystemFace, logical: &Font, text: &Text) -> Result<Vec<system::Letter>, End> {
    match text {
        Text::Ansi(bytes) => Ok(system_codes(api, face, logical, bytes)?.into_iter().map(system::Letter::Code).collect()),
        Text::Wide(units) => {
            let mut letters = Vec::with_capacity(units.len());
            for &unit in units {
                match unit {
                    0..=0x1F | 0x7F => return Err(unsupported(api, Gdi32Case::ControlCharacter)),
                    0xD800..=0xDFFF => return Err(unsupported(api, Gdi32Case::UnmeasuredCharacter)),
                    _ => letters.push(system::Letter::Code(u32::from(unit))),
                }
            }
            Ok(letters)
        }
        Text::Glyphs(glyphs) => Ok(glyphs.iter().copied().map(system::Letter::Glyph).collect()),
    }
}

/// 文字列 `text` を、`depth` の画素の面へ、選んだフォントで並べる。
///
/// # 契約
/// - 拒む: メモリのフォントでも機械のフォントでもないフォントは `DrawNonMemoryFont`、[`memory_glyphs`]・[`system_letters`]・[`memory_line`]・[`system::line`] の拒むもの、和の溢れなら `End`
/// - 後: 選んだフォントの並び @test(sake::guests gdidraw::the_default_host_matches_windows) @test(sake::guests textsys::the_default_host_matches_windows) @test(sake::guests widefont_matches_japanese_windows) @test(sake::guests textoutg::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
fn laid(gdi: &Gdi, api: &'static str, dc: u32, text: &Text, (extra, pace): (i32, &Pace), depth: Depth, smoothing: Smoothing) -> Result<Laid, End> {
    if let Some((ttf, logical)) = memfont_of(gdi, TextDc::new(gdi, api, dc)?) {
        return memory_line(api, ttf, logical, &memory_glyphs(api, ttf, text)?, i64::from(extra), pace, smoothing);
    }
    if let (Some(font), Text::Ansi(bytes)) = (raster_of(gdi, TextDc::new(gdi, api, dc)?), text) {
        return raster_line(api, &gdi.system, font, bytes, i64::from(extra), pace);
    }
    let (face, logical) = sysfont_of(gdi, TextDc::new(gdi, api, dc)?).ok_or(unsupported(api, Gdi32Case::DrawNonMemoryFont))?;
    let letters = system_letters(api, face, logical, text)?;
    let line = system::line(&gdi.system, face, logical, &letters, depth == Depth::Indexed8).map_err(|error| system_error(api, error))?;
    arranged(&line, i64::from(extra), pace).ok_or(unsupported(api, Gdi32Case::TooWide))
}

/// 三色の濃さで混ぜた画素の値。
///
/// # 契約
/// - 拒む: 24 ビットと 32 ビットの他の画素は測っていないので `SystemTextDepth`
/// - 後: [`cleartype::mix`] で混ぜた色の生の画素 (32 ビットの上の 8 ビットは 0) @test(sake::guests textsys::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 画素の値はどの値でも (色にして混ぜるだけ)
fn blended(api: &'static str, pixels: &Pixels, ink: Rgb, old: u32, levels: Levels) -> Result<u32, End> {
    let refuse = || unsupported(api, Gdi32Case::SystemTextDepth);
    let depth = pixels.layout().depth();
    match depth {
        Depth::Rgb24 | Depth::Rgb32 => {}
        Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8 | Depth::Rgb555 | Depth::Rgb565 => return Err(refuse()),
    }
    let under = from_raw(old, depth, pixels.palette()).ok_or_else(refuse)?;
    to_raw(cleartype::mix(ink, under, levels), depth, pixels.palette()).ok_or_else(refuse)
}

/// 文字の画素の印 `marks` を、起点 `(ox, oy)` (装置の座標) に色 `color` で、`clip` の中だけに書く。
///
/// # 契約
/// - 拒む: 色が表せない、画素を読み書きできない、[`blended`] の拒むものなら `End`
/// - 後: 印の画素を色で書くか混ぜる。他の画素は変えない @test(sake::guests gdidraw::the_default_host_matches_windows) @test(sake::guests textsys::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の矩形を書いた後で止まる
///
/// 篩型で絞らない: 座標はどの値でも (clip で切る)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Pixels, &Region, &Marks, (i64, i64), Rgb) -> Result<(), End>)]
fn ink(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, pixels: &Pixels, clip: &Region, marks: &Marks, (ox, oy): (i64, i64), color: Rgb) -> Result<(), End> {
    let raw = solid_raw(color, pixels.layout().depth(), pixels.palette()).ok_or(unsupported(api, Gdi32Case::DibEmptyColorTable))?;
    // クリップの矩形ごとに、灯す画素だけ書く。
    let on = |bounds: &Area, (px, py): (i64, i64)| {
        let (px, py) = (px.wrapping_add(ox), py.wrapping_add(oy));
        px >= bounds.left && px < bounds.right && py >= bounds.top && py < bounds.bottom
    };
    for bounds in clip.areas() {
        let reached = match marks {
            Marks::Solid(set) => set.iter().any(|at| on(bounds, *at)),
            Marks::Blended(map) => map.keys().any(|at| on(bounds, *at)),
        };
        if !reached {
            continue;
        }
        paint(ctx, pixels, *bounds, |px, py, old| {
            let at = (i64::from(px).wrapping_sub(ox), i64::from(py).wrapping_sub(oy));
            match marks {
                Marks::Solid(set) => Ok(if set.contains(&at) { raw } else { old }),
                Marks::Blended(map) => map.get(&at).map_or(Ok(old), |levels| blended(api, pixels, color, old, *levels)),
            }
        })?;
    }
    Ok(())
}

/// テキスト描画の本体: TextOut と ExtTextOut の共通。
///
/// # 契約
/// - 拒む: 画素を読み書きできない、色が表せない、拡大のある装置、[`laid`]・[`blended`] の拒むものなら `End`
/// - 後: 渡した矩形があれば背景の色で塗り、不透明なら文字の範囲も切る矩形の中で塗り、文字の画素を文字の色で書くか混ぜる。TA_UPDATECP なら [`advance`] で位置を移す。既定の 1x1 のビットマップなら [`unseen::pass`] @test(sake::guests textoutw::the_default_host_matches_windows) @test(sake::guests textpace::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 塗った後で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, (i64, i64), &Text, &Opts) -> Result<(), End>)]
fn draw_text(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc_handle: u32, at: (i64, i64), text: &Text, opts: &Opts) -> Result<(), End> {
    let (attributes, position, dx0, dy0, dx1, dy1) = {
        let state = dc_ref_of(ctx.dll(), api, dc_handle)?;
        let [(dx0, dy0), (dx1, dy1)] = state.shift(api)?.points([(0, 0), (1, 1)]);
        (state.attributes, state.place.logical(), dx0, dy0, dx1, dy1)
    };
    if dc_ref_of(ctx.dll(), api, dc_handle)?.path.records() {
        return Err(unsupported(api, Gdi32Case::TextInPath));
    }
    let mut target = draw_target(ctx, api, dc_handle)?;
    if matches!(target.pixels, Pixels::Nowhere { .. }) {
        return unseen::pass(ctx, api, dc_handle, text, &opts.pace);
    }
    let depth = target.pixels.layout().depth();
    let window = match target.pixels {
        Pixels::Window { pane: Pane::Client(hwnd), .. } => Some(hwnd),
        Pixels::Window { pane: Pane::Whole(_), .. } | Pixels::Guest(_) | Pixels::Device { .. } | Pixels::Nowhere { .. } => None,
    };
    let Laid { end, height, ascent, back, marks } = laid(ctx.dll(), api, dc_handle, text, (attributes.extra, &opts.pace), depth, Smoothing::Font)?;
    if !text.is_empty() {
        ctx.dll_mut().text_used(dc_handle, text.trace());
    }
    let align = attributes.align;

    // TA_UPDATECP: 現在の位置から描いて進める (guest/textsys.golden)。
    let (x, y) = if align & 1 != 0 {
        (i64::from(position[0]), i64::from(position[1]))
    } else {
        at
    };
    let line = y;
    let (x, y) = aligned(align, x, y, end.0, height, ascent);
    // 装置の座標に (原点のずれだけ。拡大は測っていない)。
    if dx1.wrapping_sub(dx0) != 1 || dy1.wrapping_sub(dy0) != 1 {
        return Err(unsupported(api, Gdi32Case::TextToScaledDevice));
    }
    let moved = |area: Area, right: i64, down: i64| Area {
        left: area.left.wrapping_add(right),
        top: area.top.wrapping_add(down),
        right: area.right.wrapping_add(right),
        bottom: area.bottom.wrapping_add(down),
    };
    let (ox, oy) = (x.wrapping_add(dx0), y.wrapping_add(dy0));

    let clip = match opts.clip {
        Some(area) => target.clip.intersect_region(&Region::rect(moved(area, dx0, dy0))),
        None => target.clip.clone(),
    };
    let color = target.color(ctx.dll(), api, attributes.text)?;
    let ground = Brush::Solid(attributes.background);

    if let Some(area) = opts.opaque {
        fill(ctx, api, &target, moved(area, dx0, dy0), ground, crate::draw::PATCOPY)?;
    }
    target.clip = clip;
    let cell = moved(back, ox, oy);
    let back = match opts.behind {
        Behind::Own => Some(back),
        Behind::Row(width) => Some(marks.row(i64::from(width), height)),
        Behind::Nothing => None,
    };
    if let Some(back) = back.filter(|_| attributes.mode == 2) {
        fill(ctx, api, &target, moved(back, ox, oy), ground, crate::draw::PATCOPY)?;
    }

    ink(ctx, api, &target.pixels, &target.clip, &marks, (ox, oy), color)?;

    if let Some(hwnd) = window.filter(|_| !text.is_empty()) {
        remember(ctx, api, dc_handle, hwnd, text, target.clip.intersect(cell).areas())?;
    }

    if align & 1 != 0 {
        advance(ctx.dll_mut(), api, dc_handle, (x, line), end)?;
    }
    Ok(())
}

/// ウィンドウ `hwnd` に描いた文字 `text` を、文字の範囲のうち描けた所 `drawn` を囲む長方形で覚える。
///
/// # 契約
/// - 拒む: DC が無いか、長方形が 32 ビットに収まらなければ `End`
/// - 後: 描けた所があれば [`crate::windowed::WindowSurfaces::wrote`] @test(sake-cli::cli the_agent_reads_the_screen_and_presses_buttons)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (覚えるだけ)
fn remember(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, hwnd: Hwnd, text: &Text, drawn: &[Area]) -> Result<(), End> {
    let Some(around) = drawn.iter().copied().reduce(|one, other| Area { left: one.left.min(other.left), top: one.top.min(other.top), right: one.right.max(other.right), bottom: one.bottom.max(other.bottom) }) else {
        return Ok(());
    };
    let long = |place: i64| i32::try_from(place).map_err(|_| unsupported(api, Gdi32Case::PositionOutOfRange));
    let area = Rect { left: long(around.left)?, top: long(around.top)?, right: long(around.right)?, bottom: long(around.bottom)? };
    let units = match text {
        Text::Wide(units) => Some(units.clone()),
        Text::Glyphs(_) => None,
        Text::Ansi(bytes) => {
            let state = dc_ref_of(ctx.dll(), api, dc)?;
            let charset = if let Some(Object::Font(font, _)) = ctx.dll().get(state.font.handle()) { Some(font.charset()) } else { None };
            let page = if charset == Some(system::SHIFTJIS_CHARSET) { CodePage::Japanese } else { ctx.core().code_page };
            // 変換できないバイトの列は、グリフの番号と同じく読めない文字にする。
            wide(bytes, page)
        }
    };
    ctx.dll_mut().windows.wrote(hwnd, area, units);
    Ok(())
}

/// TA_UPDATECP の DC の現在の位置を、描いた文字列の後へ移す (論理の座標)。
///
/// # 契約
/// - 拒む: 移した位置が 32 ビットに収まらなければ `PositionOutOfRange`
/// - 前: `(x, line)` は揃えた後の文字列の左端と、揃える前の縦の位置
/// - 後: 左揃えは終わりのペンへ、右揃えは始まりのペンへ移し、中央は動かさない @test(sake::guests textoutw::the_default_host_matches_windows) @test(sake::guests defdraw::the_default_host_matches_windows)
/// - 変える: gdi
/// - 失敗: 何も変えない
fn advance(gdi: &mut Gdi, api: &'static str, dc: u32, (x, line): (i64, i64), end: (i64, i64)) -> Result<(), End> {
    let long = |place: i64| i32::try_from(place).map_err(|_| unsupported(api, Gdi32Case::PositionOutOfRange));
    if let Some(state) = gdi.dc_state_mut(Hgdi(dc)) {
        let nx = match state.attributes.align & 6 {
            0 => x.wrapping_add(end.0),
            2 => x,
            _ => i64::from(state.place.logical()[0]),
        };
        state.place.reach([long(nx)?, long(line.wrapping_add(end.1))?]);
    }
    Ok(())
}

/// 選んだフォントで並べた文字列の、幅・行の高さ・行の上の高さ (user32 のコントロールの文字の置き方)。
///
/// # 契約
/// - 拒む: [`laid`] の拒むものなら `End`
/// - 後: 文字の進みの和と、行の高さと上の高さ @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
pub(crate) fn label_size(gdi: &Gdi, api: &'static str, dc: u32, text: &[u8]) -> Result<(i64, i64, i64), End> {
    let line = laid(gdi, api, dc, &Text::Ansi(text.to_vec()), (0, &Pace::Natural), Depth::Rgb32, Smoothing::Font)?;
    Ok((line.end.0, line.height, line.ascent))
}

/// DC `dc` の書体の文字列を、面 `target` の左上 `at` に、背景を塗らずに色 `color` で描く (user32 のコントロールの文字)。
///
/// # 契約
/// - 拒む: [`laid`]・[`ink`] の拒むものなら `End`
/// - 後: 文字の画素だけを書く @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
///
/// 篩型で絞らない: 座標はどの値でも (clip で切る)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, &Target, (i64, i64), &[u8], (Rgb, Smoothing)) -> Result<(), End>)]
pub(crate) fn label(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, target: &Target, at: (i64, i64), text: &[u8], (color, smoothing): (Rgb, Smoothing)) -> Result<(), End> {
    let line = laid(ctx.dll(), api, dc, &Text::Ansi(text.to_vec()), (0, &Pace::Natural), target.pixels.layout().depth(), smoothing)?;
    ink(ctx, api, &target.pixels, &target.clip, &line.marks, at, color)
}

/// 描く文字列のバイト。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32, u32) -> Result<Vec<u8>, End>)]
fn drawn_bytes(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, text: u32, len: u32) -> Result<Vec<u8>, End> {
    if memfont_of(ctx.dll(), TextDc::new(ctx.dll(), api, dc)?).is_none() && sysfont_of(ctx.dll(), TextDc::new(ctx.dll(), api, dc)?).is_none() && raster_of(ctx.dll(), TextDc::new(ctx.dll(), api, dc)?).is_none() && !selects_default_bitmap(ctx.dll(), dc) {
        return Err(unsupported(api, Gdi32Case::DrawNonMemoryFont));
    }
    super::read_text(ctx, api, text, len)
}

/// TextOutA が長さで決める道。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TextLength {
    /// 上位のビットが立った長さ (負の長さ)。
    Negative,
    /// 長さ 0 で、ビットマップを選んだメモリ DC が SYSTEM_FONT か DEFAULT_GUI_FONT を選んでいる: 何も読まず TRUE。
    Skip,
    /// 文字列を読んで描く (長さ 0 でも、他のフォントはメモリのフォントかを確かめる)。
    Draw,
}

/// TextOutA の長さの道を決める。`stock_memory_dc` はビットマップを選んだメモリ DC が SYSTEM_FONT か
/// DEFAULT_GUI_FONT を選んでいるか。
///
/// 篩型で絞らない: 長さはゲストが渡す 32 ビットの全ての値をとる
///
/// # 契約
/// - 後: 上位のビットが立てば Negative、長さ 0 で `stock_memory_dc` なら Skip、他は Draw @test(sake::guests gditextzero::the_default_host_matches_windows)
pub(crate) const fn text_length(len: u32, stock_memory_dc: bool) -> TextLength {
    if len & 0x8000_0000 != 0 {
        TextLength::Negative
    } else if len == 0 && stock_memory_dc {
        TextLength::Skip
    } else {
        TextLength::Draw
    }
}

/// GDI の TextOutA: 文字列を描く。
///
/// 実機で測った規則 (guest/gdidraw.golden): NULL の DC は ERROR_INVALID_HANDLE で FALSE。
/// メモリ DC の SYSTEM_FONT と DEFAULT_GUI_FONT は長さ 0 なら、描かず、位置・フォント・最後のエラーを変えずに TRUE
/// (guest/gditextzero.golden)。文字列が NULL でもよい。既存のメモリフォントでの描画とは分ける。
///
/// # 契約
/// - 前: 長さが正なら `text` に長さの分だけゲストのメモリがある
/// - 拒む: 埋め込みビットマップの大きさの機械のフォントは [`super::strike_draw::text_out`] の拒むもの。他は上記の長さ 0 のほかは、メモリのフォントでも機械のフォントでもないフォント、[`laid`] の拒む文字と形、負の長さ、読めない文字列、拡大のある装置、走査変換できないグリフなら `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で FALSE。上記の長さ 0 は何も変えず TRUE。それ以外の対応範囲は文字列を描いて TRUE (埋め込みビットマップの大きさの機械のフォントは像の点を置く)。成功で最後のエラーは、空でない文字列なら 0、他は変えない @test(sake::guests gdidraw::the_default_host_matches_windows) @test(sake::guests gditextzero::the_default_host_matches_windows) @test(sake::guests strikes::the_default_host_matches_windows) @test(sake::guests textsys::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。描きかけで止まることがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Va, DataLength)) -> Result<Reply, End>)]
fn text_out_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, text, len): (Hdc, Coord, Coord, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "TextOutA";
    if dc.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    const DEFAULT_GUI_FONT: u32 = 17;
    let gdi = ctx.dll();
    let stock_memory_dc = gdi.dc_ref(Hgdi(dc.0)).is_some_and(|state| {
        state.bitmap().is_some() && (gdi.stock(SYSTEM_FONT) == Some(state.font.handle()) || gdi.stock(DEFAULT_GUI_FONT) == Some(state.font.handle()))
    });
    match text_length(len.0, stock_memory_dc) {
        TextLength::Negative => return Err(unsupported(API, Gdi32Case::NegativeLength)),
        // 文字列も画素も読まず、最後のエラーや DC の状態に触れない。
        TextLength::Skip => return Ok(Reply::Return(1)),
        TextLength::Draw => {}
    }
    let bytes = drawn_bytes(ctx, API, dc.0, text.get(), len.0)?;
    let empty = bytes.is_empty();
    draw_text(ctx, API, dc.0, (i64::from(x.0), i64::from(y.0)), &Text::Ansi(bytes), &Opts::PLAIN)?;
    // 文字を描くと最後のエラーが 0 になる (guest/textsys.golden・guest/textpace.golden。空の文字列では変わらない)。
    if !empty {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(1))
}

/// GDI の TextOutW: UTF-16 の文字列を描く。
///
/// # 契約
/// - 拒む: 負の長さ、読めない文字列、[`draw_text`] の拒むものなら `End`
/// - 後: 長さ 0 は DC を見ずに TRUE で、最後のエラーは変えない。DC でないハンドルは ERROR_INVALID_HANDLE で FALSE。他は文字列を描いて TRUE で、最後のエラーは 0 @test(sake::guests textoutw::the_default_host_matches_windows) @test(sake::guests textoutg::the_default_host_matches_windows) @test(sake::guests widefont_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。描きかけで止まることがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Va, DataLength)) -> Result<Reply, End>)]
fn text_out_w(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, text, len): (Hdc, Coord, Coord, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "TextOutW";
    if len.0 == 0 {
        return Ok(Reply::Return(1));
    }
    if is_no_dc(ctx.dll(), dc.0) {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    let units = read_units(ctx, API, text.get(), len.0)?;
    draw_text(ctx, API, dc.0, (i64::from(x.0), i64::from(y.0)), &Text::Wide(units), &Opts::PLAIN)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(1))
}

#[cfg(kani)]
mod proofs;
