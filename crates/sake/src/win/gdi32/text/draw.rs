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
use crate::win::gdi32::draw::{fill, paint, draw_target, Pixels};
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

/// 文字列のバイトを符号位置に (cp932。正しくない単位は U+30FB — 実機の cp932 変換に同じ)。
///
/// # 契約
/// - 後: 符号位置の列
/// - 変える: なし
/// - 失敗: 何も変えない
fn cps_of(bytes: &[u8]) -> Vec<u32> {
    use crate::win::kernel32::codepage::cp932::{self, Invalid};
    use crate::win::gdi32::text::encoding;
    let mut out = Vec::new();
    for unit in encoding::units(bytes) {
        let raw: Vec<u8> = match unit.trail() {
            Some(trail) => vec![unit.first(), trail],
            None => vec![unit.first()],
        };
        let cp = match cp932::decode(&raw, Invalid::Fail) {
            Ok(decoded) => u32::from(decoded.first().copied().unwrap_or(0)),
            Err(_) => 0x30FB,
        };
        out.push(cp);
    }
    out
}

/// 文字ごとのペンの進み: dx の列があればその値、無ければ幅に文字の間隔を足したもの。
///
/// # 契約
/// - 前: `cps` は符号位置の列
/// - 拒む: 大きさが決まらなければ `None`
/// - 後: 文字ごとの進みの列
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

/// テキスト描画の字の出どころ: メモリのフォント (TrueType) か既定の System (ラスタ)。
/// 参照を持たない札だけ — 使うたびに借用し直して、画素を書く変化と重ねない。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Backend {
    /// メモリのフォント — 大きさは論理フォントの指定に従う。
    Mem,
    /// 既定の System フォント — jvgasys.fon の打ち込み (高さ 18・ascent 16)。
    Raster,
}

/// 既定の System フォントをまだ読んでいなければホストから読んで覚える。
///
/// 篩型で絞らない: 読み込みの結果はホスト次第
///
/// # 契約
/// - 後: gdi.system_raster が読み込みの結果 (成否のどちらでも) に決まる
/// - 変える: ctx
/// - 失敗: 何も変えない
#[flux_rs::sig(fn(&mut Ctx<Gdi>))]
fn load_system_raster(ctx: &mut Ctx<'_, '_, Gdi>) {
    if ctx.dll().system_raster.is_none() {
        let bytes = {
            let (_, _, env) = ctx.parts();
            env.host.system_font_file("jvgasys.fon")
        };
        let parsed = bytes.and_then(|bytes| crate::win::gdi32::fon::parse(&bytes));
        ctx.dll_mut().system_raster = Some(parsed);
    }
}

/// 既定の System フォントのラスタの面 (読み込み済みのときだけ)。
///
/// 篩型で絞らない: 面は任意の読み込みの結果
///
/// # 契約
/// - 拒む: なし
/// - 後: ホストに jvgasys.fon があれば読んだ面。無ければ `None`
/// - 変える: なし
/// - 失敗: 何も変えない
#[flux_rs::sig(fn(&Gdi) -> Option<&crate::win::gdi32::fon::RasterFont>)]
fn system_raster(gdi: &Gdi) -> Option<&crate::win::gdi32::fon::RasterFont> {
    gdi.system_raster.as_ref()?.as_ref()
}

/// System の全角のリンク先 (MS Gothic) をまだ読んでいなければホストから読んで覚える。
///
/// 篩型で絞らない: 読み込みの結果はホスト次第
///
/// # 契約
/// - 後: gdi.system_dbcs が読み込みの結果 (成否のどちらでも) に決まる
/// - 変える: ctx
/// - 失敗: 何も変えない
#[flux_rs::sig(fn(&mut Ctx<Gdi>))]
fn load_system_dbcs(ctx: &mut Ctx<'_, '_, Gdi>) {
    if ctx.dll().system_dbcs.is_none() {
        let bytes = {
            let (_, _, env) = ctx.parts();
            env.host.system_font_file("msgothic.ttc")
        };
        let parsed = bytes.and_then(|bytes| crate::win::gdi32::text::ttf::parse(&bytes));
        ctx.dll_mut().system_dbcs = Some(parsed);
    }
}

/// System の全角のリンク先 (MS Gothic) の面 (読み込み済みのときだけ)。
///
/// 篩型で絞らない: 面は任意の読み込みの結果
///
/// # 契約
/// - 拒む: なし
/// - 後: ホストに msgothic.ttc があれば読んだ面。無ければ `None`
/// - 変える: なし
/// - 失敗: 何も変えない
#[flux_rs::sig(fn(&Gdi) -> Option<&crate::win::gdi32::text::ttf::Ttf>)]
fn system_dbcs(gdi: &Gdi) -> Option<&crate::win::gdi32::text::ttf::Ttf> {
    gdi.system_dbcs.as_ref()?.as_ref()
}

/// System の全角の打ち込み: 実機は MS Gothic の ppem16 の打ち込みをそのまま置く
/// (fwprobe プローブで画素単位の一致を測定 — 前進幅はストライクの advance)。
///
/// 篩型で絞らない: 符号位置は任意の値
///
/// # 契約
/// - 拒む: なし
/// - 後: 符号位置のグリフが ppem16 の打ち込みにあれば (画素の列, 進み)。無ければ `None`
/// - 変える: なし
/// - 失敗: 何も変えない
#[flux_rs::sig(fn(&crate::win::gdi32::text::ttf::Ttf, u32) -> Option<(Vec<(i64, i64)>, i64)>)]
fn dbcs_strike_pixels(ttf: &crate::win::gdi32::text::ttf::Ttf, cp: u32) -> Option<(Vec<(i64, i64)>, i64)> {
    let bitmaps = ttf.bitmaps.as_ref()?;
    let glyph = bitmaps.glyph(16, crate::win::gdi32::text::ttf::glyph_of(ttf, cp))?;
    Some((glyph.pixel_coords()?, i64::from(glyph.advance)))
}

/// ラスタフォントの字の番号への写像: ASCII はそのまま、半角カナは unicode (0xff61-0xff9f)
/// から cp932 のバイト (0xa1-0xdf) へ戻す。
///
/// 篩型で絞らない: 符号位置は任意の値
///
/// # 契約
/// - 拒む: なし
/// - 後: 写せればフォントの字の番号。写せなければ `None`
/// - 変える: なし
/// - 失敗: 何も変えない
#[flux_rs::sig(fn(u32) -> Option<u32>)]
fn raster_cp(cp: u32) -> Option<u32> {
    if cp < 0x80 {
        Some(cp)
    } else if (0xff61..=0xff9f).contains(&cp) {
        Some(cp.wrapping_sub(0xff61).wrapping_add(0xa1))
    } else {
        None
    }
}

/// 文字の画素の並びを集める: ペンは文字ごとの進みで進め、灯す画素を装置の座標で返す。
///
/// 篩型で絞らない: 座標と進みは任意の値
///
/// # 契約
/// - 前: `backend` の札と DC のフォントは揃っている。`positions` は文字ごとのペンの横位置
/// - 拒む: 大きさが決まらない、走査変換できないグリフ、System の字の無い文字なら `End`
/// - 後: 灯す画素の集まり ((x, y) は oy の行を上端とする装置の座標)
/// - 変える: なし
/// - 失敗: 何も変えない
#[flux_rs::sig(fn(&Gdi, &str, Backend, u32, &[u32], &[i64], i64, i64) -> Result<std::collections::BTreeSet<(i64, i64)>, End>)]
fn collect_pixels(gdi: &Gdi, api: &'static str, backend: Backend, dc_handle: u32, cps: &[u32], positions: &[i64], oy: i64, ascent: i64) -> Result<std::collections::BTreeSet<(i64, i64)>, End> {
    let mut set = std::collections::BTreeSet::new();
    if cps.is_empty() {
        return Ok(set);
    }
    match backend {
        Backend::Mem => {
            let (ttf, logical) = memfont_of(gdi, dc_handle).ok_or(crate::win::state("フォントの札が揃わない"))?;
            let z = crate::win::gdi32::text::truetype::sized(ttf, logical).ok_or(unsupported(api, Gdi32Case::FontSizeUndetermined))?;
            let (lo, hi) = crate::win::gdi32::text::truetype::clip_rows(&z);
            for (at, &c) in cps.iter().enumerate() {
                let pen = positions.get(at).copied().unwrap_or(0);
                let px = crate::win::gdi32::text::truetype::bitmap_pixels(ttf, logical, &z, c).or_else(|| crate::win::gdi32::text::truetype::glyph_pixels(ttf, logical, &z, c)).ok_or(unsupported(api, Gdi32Case::GlyphNotScanConvertible))?;
                for (i, j) in px {
                    if (lo..hi).contains(&j) {
                        set.insert((pen.wrapping_add(i), oy.wrapping_add(ascent).wrapping_sub(j).wrapping_sub(1)));
                    }
                }
            }
        }
        Backend::Raster => {
            let raster = system_raster(gdi).ok_or(crate::win::state("ラスタフォントの札が揃わない"))?;
            // 実機の System は打ち込みのまま 1 対 1 で置く — 上下の切り詰めは無い。
            for (at, &c) in cps.iter().enumerate() {
                let pen = positions.get(at).copied().unwrap_or(0);
                // 全角は MS Gothic の ppem16 の打ち込み (実機で画素単位の一致を測定)。
                let px = match raster_cp(c).and_then(|cp| raster.pixels(cp)) {
                    Some(px) => px,
                    None => system_dbcs(gdi).and_then(|ttf| dbcs_strike_pixels(ttf, c)).map(|(px, _)| px).ok_or(unsupported(api, Gdi32Case::GlyphNotInSystemFont))?,
                };
                for (i, j) in px {
                    set.insert((pen.wrapping_add(i), oy.wrapping_add(ascent).wrapping_sub(j).wrapping_sub(1)));
                }
            }
        }
    }
    Ok(set)
}

/// 字の出どころを決める: メモリのフォントがあればそれ。無ければ既定の System のラスタ
/// (選ばれているのが標準の SYSTEM_FONT のときだけ — 他の書体は測っていない)。
///
/// 篩型で絞らない: DC の番号はゲストが渡す 32 ビットの全ての値をとる
///
/// # 契約
/// - 拒む: DC が無い、標準の SYSTEM_FONT 以外の書体、ラスタフォントが読めなければ `End`
/// - 後: 出どころ。ラスタなら `system_raster` のキャッシュは入っている
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
#[flux_rs::sig(fn(&mut Ctx<Gdi>, &str, u32) -> Result<Backend, End>)]
fn backend_of(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc_handle: u32) -> Result<Backend, End> {
    if memfont_of(ctx.dll(), dc_handle).is_some() {
        return Ok(Backend::Mem);
    }
    let state = dc_ref_of(ctx.dll(), api, dc_handle)?;
    let stock = ctx.dll().stock(SYSTEM_FONT).ok_or(crate::win::state("標準の SYSTEM_FONT"))?;
    if state.font != stock {
        return Err(unsupported(api, Gdi32Case::DrawNonMemoryFont));
    }
    load_system_raster(ctx);
    load_system_dbcs(ctx);
    if system_raster(ctx.dll()).is_none() {
        return Err(unsupported(api, Gdi32Case::NoSystemRasterFont));
    }
    Ok(Backend::Raster)
}

/// ラスタの経路の文字ごとの進み: 1 バイトは jvgasys の幅、全角は MS Gothic の打ち込みの advance。
/// `dx` の指定があればそれが優先される。
///
/// 篩型で絞らない: 符号位置は任意の値の列
///
/// # 契約
/// - 前: `cps` は符号位置の列。`dbcs` は読み込み済みのリンク先 (無ければ `None`)
/// - 拒む: System の字の無い文字なら `End`
/// - 後: 文字ごとの進みの列 (`cps` と同じ数)
/// - 変える: なし
/// - 失敗: 何も変えない
#[flux_rs::sig(fn(&str, &crate::win::gdi32::fon::RasterFont, Option<&crate::win::gdi32::text::ttf::Ttf>, &[u32], i64, Option<&[i32]>) -> Result<Vec<i64>, End>)]
fn raster_advances(api: &'static str, raster: &crate::win::gdi32::fon::RasterFont, dbcs: Option<&crate::win::gdi32::text::ttf::Ttf>, cps: &[u32], extra: i64, dx: Option<&[i32]>) -> Result<Vec<i64>, End> {
    let mut adv = Vec::new();
    for (at, &cp) in cps.iter().enumerate() {
        if let Some(dx) = dx {
            adv.push(i64::from(dx.get(at).copied().unwrap_or(0)));
        } else {
            let w = match raster_cp(cp).map(|c| raster.width(c)) {
                Some(w) if w != 0 => Some(w),
                _ => dbcs.and_then(|ttf| dbcs_strike_pixels(ttf, cp)).map(|(_, a)| a),
            };
            adv.push(w.ok_or(unsupported(api, Gdi32Case::GlyphNotInSystemFont))?.wrapping_add(extra));
        }
    }
    Ok(adv)
}

/// テキスト描画の本体: TextOutA と ExtTextOutA の共通。
///
/// # 契約
/// - 前: `cps` は符号位置の列。`opts.dx` は文字の数の列か `None`
/// - 拒む: 画素を読み書きできない、色が表せない、走査変換できないグリフなら `End`
/// - 後: 不透明なら矩形 (ExtTextOutA なら渡した矩形、TextOutA なら文字の範囲) を背景で塗り、文字の画素を文字の色で書く。TA_UPDATECP ならペンの位置を進める
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 塗った後で止まる
fn draw_text(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc_handle: u32, at: (i64, i64), cps: &[u32], opts: Opts) -> Result<(), End> {
    let (x, y) = at;
    let Opts { opaque: opaque_rect, clip: clip_rect, dx } = opts;
    let backend = backend_of(ctx, api, dc_handle)?;
    let (attributes, dx0, dy0, dx1, dy1) = {
        let state = dc_ref_of(ctx.dll(), api, dc_handle)?;
        let (dx0, dy0) = state.device(0, 0);
        let (dx1, dy1) = state.device(1, 1);
        (state.attributes, dx0, dy0, dx1, dy1)
    };
    let extra = i64::from(attributes.extra);
    // 進み・高さ・ベースラインは出どころごとに。ラスタは固定の大きさ (打ち込みのまま)。
    let (adv, height, ascent) = match backend {
        Backend::Mem => {
            let (ttf, logical) = memfont_of(ctx.dll(), dc_handle).ok_or(crate::win::state("フォントの札が揃わない"))?;
            let adv = advances(ttf, logical, cps, extra, dx.as_deref()).ok_or(unsupported(api, Gdi32Case::FontSizeUndetermined))?;
            let m = crate::win::gdi32::text::truetype::metrics(ttf, logical).ok_or(unsupported(api, Gdi32Case::FontSizeUndetermined))?;
            (adv, m.first().copied().unwrap_or(0), m.get(1).copied().unwrap_or(0))
        }
        Backend::Raster => {
            let raster = system_raster(ctx.dll()).ok_or(crate::win::state("ラスタフォントの札が揃わない"))?;
            let adv = raster_advances(api, raster, system_dbcs(ctx.dll()), cps, extra, dx.as_deref())?;
            (adv, raster.height, raster.ascent)
        }
    };
    let width = adv.iter().try_fold(0i64, |a, &b| a.checked_add(b)).ok_or(unsupported(api, Gdi32Case::TooWide))?;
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
    // 白黒のビットマップへはペンの丸めと同じ規則で白か黒に寄せてから置く (membad プローブの pal 系列)。
    let color = Rgb::from_colorref(attributes.text).ok_or(unsupported(api, Gdi32Case::PaletteTextColor))?;
    let raw = if let Pixels::Device { format, .. } = &target.pixels {
        let color = crate::win::gdi32::device::rounded(api, *format, attributes.text)?;
        crate::win::gdi32::surface::to_raw(color, crate::win::gdi32::surface::Depth::Rgb32, &[]).ok_or(crate::win::state("32 ビットの色"))?
    } else {
        crate::win::gdi32::surface::to_raw(color, target.pixels.layout().depth(), target.pixels.palette()).ok_or(unsupported(api, Gdi32Case::DibEmptyColorTable))?
    };
    // ペンの横位置は出どころに依らないので先に畳む (入れ子の走査の中で進めない)。
    let mut positions = Vec::with_capacity(cps.len());
    let mut pen = ox;
    for (at, _) in cps.iter().enumerate() {
        positions.push(pen);
        pen = pen.wrapping_add(adv.get(at).copied().unwrap_or(0));
    }
    let set = collect_pixels(ctx.dll(), api, backend, dc_handle, cps, &positions, oy, ascent)?;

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

/// # 契約
/// - 拒む: 読めない文字列なら End
/// - 後: 描画する文字の番号の列
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
fn drawing_codes(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, text: u32, len: u32) -> Result<Vec<u32>, End> {
    let len = usize::try_from(len).unwrap_or_default();
    let bytes = if len == 0 { Vec::new() } else { abi::read_vec(ctx.core().process, ctx.env(), Va::new(text), len).or_unsupported(api, Gdi32Case::UnreadableString)? };
    Ok(cps_of(&bytes))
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
/// - 拒む: 上記の長さ 0 のほかはメモリのフォントでないフォント (標準の SYSTEM_FONT を除く)、System の字の無い文字、負の長さ、読めない文字列、拡大のある装置、走査変換できないグリフ、System のラスタフォントの無いホストなら `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で FALSE。上記の長さ 0 は何も変えず TRUE。それ以外の対応範囲は文字列を描いて TRUE。描いたとき成功すると最後のエラーを 0 にする @test(sake::guests gdidraw::the_default_host_matches_windows) @test(sake::guests gditextzero::the_default_host_matches_windows) @test(sake::gdisysdraw gdisysdraw::the_gdisysdraw_scenario_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。描きかけで止まることがある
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
    let cps = drawing_codes(ctx, API, text, len)?;
    draw_text(ctx, API, dc, (i64::from(x.cast_signed()), i64::from(y.cast_signed())), &cps, Opts { opaque: None, clip: None, dx: None })?;
    // 実機は描いたとき成功すると最後のエラーを 0 にする (System のラスタでもメモリのフォントでも同じ)。
    ctx.set_last_error(WinError::SUCCESS)?;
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
/// - 拒む: メモリのフォントでないフォント (標準の SYSTEM_FONT を除く)、System の字の無い文字、読めない文字列か矩形か dx、測っていない選択肢、拡大のある装置、走査変換できないグリフ、System のラスタフォントの無いホストなら `End`
/// - 後: 選択肢に従って文字列を描いて TRUE。成功すると最後のエラーを 0 にする @test(sake::guests gdidraw::the_default_host_matches_windows) @test(sake::gdisysdraw gdisysdraw::the_gdisysdraw_scenario_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。描きかけで止まることがある
fn ext_text_out_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, options, rect, text, len, dx): (u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ExtTextOutA";
    if dc == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    if options & !6 != 0 {
        return Err(unsupported(API, Gdi32Case::OtherTextOutOptions));
    }
    let cps = drawing_codes(ctx, API, text, len)?;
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
    // 実機は成功すると最後のエラーを 0 にする (membad プローブの etorect.null/control)。
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(1))
}
