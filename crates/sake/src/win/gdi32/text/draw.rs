//! GDI のテキスト描画: TextOutA と ExtTextOutA。選んだフォントがメモリのフォント
//! (AddFontMemResourceEx) のときの画素の規則は Windows 実機 (guest/gdidraw.golden) で測った:
//!
//! - 画素はグリフのアウトラインの走査変換 (textfont.rs)。文字の色で、クリップと面の範囲で切る。
//! - 揃え: TA_RIGHT なら x から幅を引き、TA_CENTER なら半分 (切り捨て) を引く。TA_BOTTOM なら
//!   y から高さを、TA_BASELINE なら上がりを引く。
//! - 不透明 (OPAQUE) なら文字の範囲 (x, y, 幅, 高さ) を先に背景の色で塗る。
//! - ExtTextOutA の ETO_OPAQUE は渡した矩形を背景で塗り (角はどちらの順でも)、ETO_CLIPPED は
//!   文字を矩形で切る。dx の列は文字ごとのペンの進みを取り替える。

use crate::win::cases::Gdi32Case;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::gdi32::api::dc_ref_of;
use crate::win::gdi32::draw::{fill, paint, draw_target};
use crate::win::gdi32::surface::{Area, Region, Rgb};
use crate::win::gdi32::text::{memfont_extra, memfont_of};
use crate::win::gdi32::{Brush, Hgdi, SYSTEM_FONT};
use crate::end::End;
use crate::win::api::{Api, api, unsupported};
use crate::win::{Reply, WinError};
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

/// GDI のテキスト描画の API。
pub static APIS: [Api; 2] = [
    api!(Gdi32, "TextOutA", text_out_a),
    api!(Gdi32, "ExtTextOutA", ext_text_out_a),
];

/// 文字列のバイトを符号位置に (測ったのは ASCII)。
///
/// # 契約
/// - 拒む: ASCII (0x20 から 0x7E) でないバイトがあれば `None`
/// - 後: 符号位置の列
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8]) -> Option<Vec<u32>>)]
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

/// 文字ごとのペンの進み: dx の列があればその値、無ければ幅に文字の間隔を足したもの。
///
/// # 契約
/// - 前: `cps` は符号位置の列
/// - 拒む: 大きさが決まらなければ `None`
/// - 後: 文字ごとの進みの列
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&crate::win::gdi32::text::ttf::Ttf, &crate::win::gdi32::text::font::Font, &[u32], i64, Option<&[i32]>) -> Option<Vec<i64>>)]
fn advances(font: &crate::win::gdi32::text::ttf::Ttf, logical: &crate::win::gdi32::text::font::Font, cps: &[u32], extra: i64, dx: Option<&[i32]>) -> Option<Vec<i64>> {
    let mut out = Vec::new();
    for (at, &c) in cps.iter().enumerate() {
        if let Some(dx) = dx {
            out.push(i64::from(dx.get(at).copied().unwrap_or(0)));
        } else {
            let w = crate::win::gdi32::text::truetype::width(font, logical, c)?;
            out.push(memfont_extra(w, extra));
        }
    }
    Some(out)
}

/// 揃えを適用した描画の起点: (左上天揃えの x, y)。
///
/// # 契約
/// - 後: 起点
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32, i64, i64, i64, i64, i64) -> (i64, i64))]
const fn aligned(align: u32, x: i64, y: i64, width: i64, height: i64, ascent: i64) -> (i64, i64) {
    // TA_LEFT 0・TA_RIGHT 2・TA_CENTER 6、TA_TOP 0・TA_BOTTOM 8・TA_BASELINE 24。
    let x = match align & 6 {
        2 => x.wrapping_sub(width),
        6 => x.wrapping_sub(width.wrapping_div(2)),
        _ => x,
    };
    let y = match align & 0x18 {
        0x08 => y.wrapping_sub(height),
        0x18 => y.wrapping_sub(ascent),
        _ => y,
    };
    (x, y)
}

/// テキスト描画の選択肢 (ExtTextOutA の拡張分)。
struct Opts {
    /// 背景で塗る矩形 (ETO_OPAQUE)。
    opaque: Option<Area>,
    /// 文字を切る矩形 (ETO_CLIPPED)。
    clip: Option<Area>,
    /// 文字ごとのペンの進み (dx の列)。
    dx: Option<Vec<i32>>,
}

/// テキスト描画の本体: TextOutA と ExtTextOutA の共通。
///
/// # 契約
/// - 前: `cps` は符号位置の列。`opts.dx` は文字の数の列か `None`
/// - 拒む: 画素を読み書きできない、色が表せない、走査変換できないグリフなら `End`
/// - 後: 不透明なら矩形 (ExtTextOutA なら渡した矩形、TextOutA なら文字の範囲) を背景で塗り、文字の画素を文字の色で書く。TA_UPDATECP ならペンの位置を進める
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 塗った後で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, (i64, i64), &[u32], Opts) -> Result<(), End>)]
fn draw_text(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc_handle: u32, at: (i64, i64), cps: &[u32], opts: Opts) -> Result<(), End> {
    let (x, y) = at;
    let Opts { opaque: opaque_rect, clip: clip_rect, dx } = opts;
    let (ttf, logical) = memfont_of(ctx.dll(), dc_handle).ok_or(unsupported(api, Gdi32Case::DrawNonMemoryFont))?;
    let (attributes, dx0, dy0, dx1, dy1) = {
        let state = dc_ref_of(ctx.dll(), api, dc_handle)?;
        let (dx0, dy0) = state.device(0, 0);
        let (dx1, dy1) = state.device(1, 1);
        (state.attributes, dx0, dy0, dx1, dy1)
    };
    let extra = i64::from(attributes.extra);
    let adv = advances(ttf, logical, cps, extra, dx.as_deref()).ok_or(unsupported(api, Gdi32Case::FontSizeUndetermined))?;
    let width = adv.iter().try_fold(0i64, |a, &b| a.checked_add(b)).ok_or(unsupported(api, Gdi32Case::TooWide))?;
    let m = crate::win::gdi32::text::truetype::metrics(ttf, logical).ok_or(unsupported(api, Gdi32Case::FontSizeUndetermined))?;
    let height = m.first().copied().unwrap_or(0);
    let ascent = m.get(1).copied().unwrap_or(0);
    let align = attributes.align;

    // TA_UPDATECP: 現在の位置から描いて進める (測っていないので替えない振る舞いだけ)。
    let (x, y) = if align & 1 != 0 {
        (i64::from(attributes.position[0]), i64::from(attributes.position[1]))
    } else {
        (x, y)
    };
    let (x, y) = aligned(align, x, y, width, height, ascent);
    // 装置の座標に (原点のずれだけ。拡大は測っていない)。
    if dx1.wrapping_sub(dx0) != 1 || dy1.wrapping_sub(dy0) != 1 {
        return Err(unsupported(api, Gdi32Case::TextToScaledDevice));
    }
    let (ox, oy) = (x.wrapping_add(dx0), y.wrapping_add(dy0));

    let target = draw_target(ctx, api, dc_handle)?;
    let mut clip = target.clip.clone();
    if let Some(area) = clip_rect {
        let (l, t) = (area.left.wrapping_add(dx0), area.top.wrapping_add(dy0));
        let (r, b) = (area.right.wrapping_add(dx0), area.bottom.wrapping_add(dy0));
        clip = clip.intersect_region(&Region::rect(Area { left: l, top: t, right: r, bottom: b }));
    }

    // 不透明: 背景の色で塗る。ExtTextOutA なら渡した矩形、TextOutA なら文字の範囲。
    let fill_area = match opaque_rect {
        Some(area) => Some(area),
        None if attributes.mode == 2 => Some(Area { left: x, top: y, right: x.wrapping_add(width), bottom: y.wrapping_add(height) }),
        None => None,
    };
    if let Some(area) = fill_area {
        let back = Rgb::from_colorref(attributes.background).ok_or(unsupported(api, Gdi32Case::PaletteBackgroundColor))?;
        let (l, t) = (area.left.wrapping_add(dx0), area.top.wrapping_add(dy0));
        let (r, b) = (area.right.wrapping_add(dx0), area.bottom.wrapping_add(dy0));
        fill(ctx, api, &target, Area { left: l, top: t, right: r, bottom: b }, Brush::Solid(back), crate::win::gdi32::draw::PATCOPY)?;
    }

    // 文字の画素: ペンは文字ごとの進みで進む。
    let color = Rgb::from_colorref(attributes.text).ok_or(unsupported(api, Gdi32Case::PaletteTextColor))?;
    let raw = crate::win::gdi32::surface::to_raw(color, target.pixels.layout().depth(), target.pixels.palette()).ok_or(unsupported(api, Gdi32Case::DibEmptyColorTable))?;
    let mut set = std::collections::BTreeSet::new();
    if !cps.is_empty() {
        let (ttf, logical) = memfont_of(ctx.dll(), dc_handle).ok_or(unsupported(api, Gdi32Case::DrawNonMemoryFont))?;
        let z = crate::win::gdi32::text::truetype::sized(ttf, logical).ok_or(unsupported(api, Gdi32Case::FontSizeUndetermined))?;
        let (lo, hi) = crate::win::gdi32::text::truetype::clip_rows(&z);
        let mut pen = ox;
        for (at, &c) in cps.iter().enumerate() {
            let px = crate::win::gdi32::text::truetype::glyph_pixels(ttf, logical, &z, c).ok_or(unsupported(api, Gdi32Case::GlyphNotScanConvertible))?;
            for (i, j) in px {
                if (lo..hi).contains(&j) {
                    set.insert((pen.wrapping_add(i), oy.wrapping_add(ascent).wrapping_sub(j).wrapping_sub(1)));
                }
            }
            pen = pen.wrapping_add(adv.get(at).copied().unwrap_or(0));
        }
    }

    // クリップの矩形ごとに、灯す画素だけ書く。
    for part in clip.areas() {
        let bounds = *part;
        if set.iter().any(|&(px, py)| px >= bounds.left && px < bounds.right && py >= bounds.top && py < bounds.bottom) {
            paint(ctx, &target.pixels, bounds, |px, py, old| {
                let (px, py) = (i64::from(px), i64::from(py));
                if set.contains(&(px, py)) {
                    Ok(raw)
                } else {
                    Ok(old)
                }
            })?;
        }
    }

    // TA_UPDATECP なら位置を進める (論理の座標)。
    if align & 1 != 0 {
        let nx = x.wrapping_add(width);
        if let Some(state) = ctx.dll_mut().dc_state_mut(Hgdi(dc_handle)) {
            state.attributes.position = [i32::try_from(nx).unwrap_or(0), i32::try_from(y).unwrap_or(0)];
        }
    }
    Ok(())
}

/// 番地 `text` の、描く `len` バイトの文字列。
///
/// # 契約
/// - 拒む: 読めない文字列か、番地に収まらない長さなら `End`
/// - 後: そのバイト列 (長さ 0 なら番地を読まずに空) @test(sake::guests strikes::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32) -> Result<Vec<u8>, End>)]
pub(super) fn drawn_bytes(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, text: u32, len: u32) -> Result<Vec<u8>, End> {
    let len = usize::try_from(len).map_err(|_| unsupported(api, Gdi32Case::TooWide))?;
    if len == 0 {
        return Ok(Vec::new());
    }
    abi::read_vec(ctx.core().process, ctx.env(), Va::new(text), len).or_unsupported(api, Gdi32Case::UnreadableString)
}

/// # 契約
/// - 拒む: メモリのフォントでないか、読めない文字列か ASCII 外なら End
/// - 後: 描画する文字の番号の列
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32, u32) -> Result<Vec<u32>, End>)]
fn drawing_codes(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, text: u32, len: u32) -> Result<Vec<u32>, End> {
    if memfont_of(ctx.dll(), dc).is_none() {
        return Err(unsupported(api, Gdi32Case::DrawNonMemoryFont));
    }
    let bytes = drawn_bytes(ctx, api, text, len)?;
    cps_of(&bytes).ok_or(unsupported(api, Gdi32Case::NonAsciiChar))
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
#[flux_rs::sig(fn(u32, bool) -> TextLength)]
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
/// - 拒む: 埋め込みビットマップの大きさの機械のフォントは [`super::strike_draw::text_out`] の拒むもの。他は上記の長さ 0 のほかはメモリのフォントでないフォント、ASCII でない文字、負の長さ、読めない文字列、拡大のある装置、走査変換できないグリフなら `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で FALSE。上記の長さ 0 は何も変えず TRUE。それ以外の対応範囲は文字列を描いて TRUE (埋め込みビットマップの大きさの機械のフォントは像の点を置く)。成功では最後のエラーは変えない @test(sake::guests gdidraw::the_default_host_matches_windows) @test(sake::guests strikes::the_default_host_matches_windows) @test(sake::guests gditextzero::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。描きかけで止まることがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn text_out_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, text, len): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "TextOutA";
    if dc == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    const DEFAULT_GUI_FONT: u32 = 17;
    let gdi = ctx.dll();
    let stock_memory_dc = gdi.dc_ref(Hgdi(dc)).is_some_and(|state| {
        state.bitmap().is_some() && (gdi.stock(SYSTEM_FONT) == Some(state.font) || gdi.stock(DEFAULT_GUI_FONT) == Some(state.font))
    });
    match text_length(len, stock_memory_dc) {
        TextLength::Negative => return Err(unsupported(API, Gdi32Case::NegativeLength)),
        // 文字列も画素も読まず、最後のエラーや DC の状態に触れない。
        TextLength::Skip => return Ok(Reply::Return(1)),
        TextLength::Draw => {}
    }
    if super::strike_draw::strike_font(ctx.dll(), dc).is_some() {
        return super::strike_draw::text_out(ctx, API, dc, (x.cast_signed(), y.cast_signed()), (text, len));
    }
    let cps = drawing_codes(ctx, API, dc, text, len)?;
    draw_text(ctx, API, dc, (i64::from(x.cast_signed()), i64::from(y.cast_signed())), &cps, Opts { opaque: None, clip: None, dx: None })?;
    Ok(Reply::Return(1))
}

/// GDI の ExtTextOutA: 選択肢つきで文字列を描く。
///
/// 実機で測った規則 (guest/gdidraw.golden): ETO_OPAQUE (2) は渡した矩形を背景の色で塗り
/// (角はどちらの順でも入れ替えて塗る)、ETO_CLIPPED (4) は文字を矩形で切る。
/// dx の列は文字ごとのペンの進み。
///
/// # 契約
/// - 前: `text` に長さの分だけゲストのメモリがある。`dx` が NULL でなければ文字の数の INT がある
/// - 拒む: メモリのフォントでないフォント、ASCII でない文字、読めない文字列か矩形か dx、測っていない選択肢、拡大のある装置、走査変換できないグリフなら `End`
/// - 後: 選択肢に従って文字列を描いて TRUE。最後のエラーは変えない @test(sake::guests gdidraw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。描きかけで止まることがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn ext_text_out_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, options, rect, text, len, dx): (u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ExtTextOutA";
    if dc == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    if options & !6 != 0 {
        return Err(unsupported(API, Gdi32Case::OtherTextOutOptions));
    }
    let cps = drawing_codes(ctx, API, dc, text, len)?;
    // 矩形: 角はどちらの順でも入れ替える (実機で測った)。
    let area = if rect == 0 {
        None
    } else {
        let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(rect), 16).or_unsupported(API, Gdi32Case::UnreadableRectangle)?;
        let v: Vec<i64> = bytes.as_chunks::<4>().0.iter().map(|w| i64::from(i32::from_le_bytes(*w))).collect();
        let (l, r) = (v.first().copied().unwrap_or(0).min(v.get(2).copied().unwrap_or(0)), v.first().copied().unwrap_or(0).max(v.get(2).copied().unwrap_or(0)));
        let (t, b) = (v.get(1).copied().unwrap_or(0).min(v.get(3).copied().unwrap_or(0)), v.get(1).copied().unwrap_or(0).max(v.get(3).copied().unwrap_or(0)));
        Some(Area { left: l, top: t, right: r, bottom: b })
    };
    let opaque = if options & 2 != 0 { area } else { None };
    let clipped = if options & 4 != 0 { area } else { None };
    // dx の列。
    let dxs = if dx == 0 {
        None
    } else {
        let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(dx), usize::try_from(len).unwrap_or_default().saturating_mul(4)).or_unsupported(API, Gdi32Case::UnreadableDx)?;
        Some(bytes.as_chunks::<4>().0.iter().map(|w| i32::from_le_bytes(*w)).collect::<Vec<i32>>())
    };
    draw_text(ctx, API, dc, (i64::from(x.cast_signed()), i64::from(y.cast_signed())), &cps, Opts { opaque, clip: clipped, dx: dxs })?;
    Ok(Reply::Return(1))
}
