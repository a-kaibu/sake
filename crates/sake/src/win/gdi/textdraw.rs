//! GDI のテキスト描画: TextOutA と ExtTextOutA。選んだフォントがメモリのフォント
//! (AddFontMemResourceEx) のときの画素の規則は Windows 実機 (guest/gdidraw.golden) で測った:
//!
//! - 画素はグリフのアウトラインの走査変換 (textfont.rs)。文字の色で、クリップと面の範囲で切る。
//! - 揃え: TA_RIGHT なら x から幅を引き、TA_CENTER なら半分 (切り捨て) を引く。TA_BOTTOM なら
//!   y から高さを、TA_BASELINE なら上がりを引く。
//! - 不透明 (OPAQUE) なら文字の範囲 (x, y, 幅, 高さ) を先に背景の色で塗る。
//! - ExtTextOutA の ETO_OPAQUE は渡した矩形を背景で塗り (角はどちらの順でも)、ETO_CLIPPED は
//!   文字を矩形で切る。dx の列は文字ごとのペンの進みを取り替える。

use sake_cpu::integer::low_i32;

use super::api::{dc_ref_of, read_guest};
use super::draw::{fill, paint, target};
use super::surface::{Area, Region, Rgb};
use super::text::{memfont_extra, memfont_of};
use super::{Brush, Hgdi};
use crate::end::End;
use crate::win::api::{Api, At, api, read_vec, unsupported};
use crate::win::{Env, Reply, Windows, WinError, state};

/// GDI のテキスト描画の API。
pub static APIS: [Api; 2] = [
    api!("gdi32", "TextOutA", text_out_a, 5),
    api!("gdi32", "ExtTextOutA", ext_text_out_a, 8),
];

/// 文字列のバイトを符号位置に (cp932。正しくない単位は U+30FB — 実機の cp932 変換に同じ)。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 符号位置の列
fn cps_of(bytes: &[u8]) -> Vec<u32> {
    use crate::win::codepage::cp932::{self, Invalid};
    use crate::win::gdi::text::encoding;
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
fn advances(font: &super::ttf::Ttf, logical: &super::font::Font, cps: &[u32], extra: i64, dx: Option<&[i32]>) -> Option<Vec<i64>> {
    let mut out = Vec::new();
    for (at, &c) in cps.iter().enumerate() {
        if let Some(dx) = dx {
            out.push(i64::from(dx.get(at).copied().unwrap_or(0)));
        } else {
            let w = super::textfont::width(font, logical, c)?;
            out.push(memfont_extra(w, extra));
        }
    }
    Some(out)
}

/// 揃えを適用した描画の起点: (左上天揃えの x, y)。
///
/// # 契約
/// - 前: なし
/// - 後: 起点
fn aligned(align: u32, x: i64, y: i64, width: i64, height: i64, ascent: i64) -> (i64, i64) {
    // TA_LEFT 0・TA_RIGHT 2・TA_CENTER 6、TA_TOP 0・TA_BOTTOM 8・TA_BASELINE 24。
    let x = match align & 6 {
        2 => x.wrapping_sub(width),
        6 => x.wrapping_sub(width.wrapping_div(2)),
        _ => x,
    };
    let y = match align & 24 {
        8 => y.wrapping_sub(height),
        24 => y.wrapping_sub(ascent),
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

/// 既定の System フォントのラスタの面を読む (結果は win.gdi.system_raster に覚える)。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: ホストに jvgasys.fon があれば読んだ面。無ければ `None`
/// - 変える: なし
/// - 失敗: 何も変えない
fn system_raster(win: &Windows) -> Option<&super::fon::RasterFont> {
    win.gdi.system_raster.as_ref()?.as_ref()
}

/// 既定の System フォントをまだ読んでいなければホストから読んで覚える。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: win.gdi.system_raster が読み込みの結果 (成否のどちらでも) に決まる
/// - 変える: win.gdi, env.host
/// - 失敗: 何も変えない
fn load_system_raster(win: &mut Windows, env: &mut Env<'_>) {
    if win.gdi.system_raster.is_none() {
        let parsed = env.host.system_font_file("jvgasys.fon").and_then(|bytes| super::fon::parse(&bytes));
        win.gdi.system_raster = Some(parsed);
    }
}

/// System の全角のリンク先 (MS Gothic) の面を読む (結果は win.gdi.system_dbcs に覚える)。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: ホストに msgothic.ttc があれば読んだ面。無ければ `None`
/// - 変える: なし
/// - 失敗: 何も変えない
fn system_dbcs(win: &Windows) -> Option<&super::ttf::Ttf> {
    win.gdi.system_dbcs.as_ref()?.as_ref()
}

/// System の全角のリンク先をまだ読んでいなければホストから読んで覚える。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: win.gdi.system_dbcs が読み込みの結果 (成否のどちらでも) に決まる
/// - 変える: win.gdi, env.host
/// - 失敗: 何も変えない
fn load_system_dbcs(win: &mut Windows, env: &mut Env<'_>) {
    if win.gdi.system_dbcs.is_none() {
        let parsed = env.host.system_font_file("msgothic.ttc").and_then(|bytes| super::ttf::parse(&bytes));
        win.gdi.system_dbcs = Some(parsed);
    }
}

/// System の全角の打ち込み: 実機は MS Gothic の ppem16 の打ち込みをそのまま置く
/// (fwprobe プローブで画素単位の一致を測定 — 前進幅はストライクの advance)。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 符号位置のグリフが ppem16 の打ち込みにあれば (画素の列, 進み)。無ければ `None`
/// - 変える: なし
/// - 失敗: 何も変えない
fn dbcs_strike_pixels(ttf: &super::ttf::Ttf, cp: u32) -> Option<(Vec<(i64, i64)>, i64)> {
    let bitmaps = ttf.bitmaps.as_ref()?;
    let glyph = bitmaps.glyph(16, super::ttf::glyph_of(ttf, cp))?;
    Some((glyph.pixel_coords()?, i64::from(glyph.advance)))
}

/// ラスタフォントの字の番号への写像: ASCII はそのまま、半角カナは unicode (0xff61-0xff9f)
/// から cp932 のバイト (0xa1-0xdf) へ戻す。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 写せればフォントの字の番号。写せなければ `None`
/// - 変える: なし
/// - 失敗: 何も変えない
fn raster_cp(cp: u32) -> Option<u32> {
    if cp < 0x80 {
        Some(cp)
    } else if (0xff61..=0xff9f).contains(&cp) {
        Some(cp.wrapping_sub(0xff61).wrapping_add(0xa1))
    } else {
        None
    }
}

/// 文字の並びの入力量 — 符号位置の列・文字ごとの進み・原点と ascent。
struct PixelInput<'a> {
    cps: &'a [u32],
    adv: &'a [i64],
    ox: i64,
    oy: i64,
    ascent: i64,
}

/// 文字の画素の並びを集める: ペンは文字ごとの進みで進め、灯す画素を装置の座標で返す。
///
/// # 契約
/// - 前: `cps` は符号位置の列。`adv` は文字ごとの進み。`backend` の札と DC のフォントは揃っている
/// - 拒む: 大きさが決まらない、走査変換できないグリフ、System の字の無い文字なら `End`
/// - 後: 灯す画素の集まり ((x, y) は ox,oy を原点とする装置の座標)
/// - 変える: なし
/// - 失敗: 何も変えない
fn collect_pixels(win: &Windows, api: &'static str, backend: Backend, dc_handle: u32, input: PixelInput<'_>) -> Result<std::collections::BTreeSet<(i64, i64)>, End> {
    let mut set = std::collections::BTreeSet::new();
    let PixelInput { cps, adv, ox, oy, ascent } = input;
    if cps.is_empty() {
        return Ok(set);
    }
    let mut pen = ox;
    match backend {
        Backend::Mem => {
            let (ttf, logical) = memfont_of(win, dc_handle).ok_or(crate::win::state("フォントの札が揃わない"))?;
            let z = super::textfont::sized(ttf, logical).ok_or(unsupported(api, "大きさの決まらないフォント"))?;
            let (lo, hi) = super::textfont::clip_rows(&z);
            for (at, &c) in cps.iter().enumerate() {
                let px = super::textfont::bitmap_pixels(ttf, logical, &z, c).or_else(|| super::textfont::glyph_pixels(ttf, logical, &z, c)).ok_or(unsupported(api, "走査変換できないグリフ"))?;
                for (i, j) in px {
                    if (lo..hi).contains(&j) {
                        set.insert((pen.wrapping_add(i), oy.wrapping_add(ascent).wrapping_sub(j).wrapping_sub(1)));
                    }
                }
                pen = pen.wrapping_add(adv.get(at).copied().unwrap_or(0));
            }
        }
        Backend::Raster => {
            let raster = system_raster(win).ok_or(crate::win::state("ラスタフォントの札が揃わない"))?;
            let dbcs = system_dbcs(win);
            // 実機の System は打ち込みのまま 1 対 1 で置く — 上下の切り詰めは無い。
            // 全角は MS Gothic の ppem16 の打ち込み (実機で画素単位の一致を測定)。
            for (at, &c) in cps.iter().enumerate() {
                let px = match raster_cp(c).and_then(|c| raster.pixels(c)) {
                    Some(px) => px,
                    None => dbcs.and_then(|ttf| dbcs_strike_pixels(ttf, c)).map(|(px, _)| px).ok_or(unsupported(api, "System の字の無い文字"))?,
                };
                for (i, j) in px {
                    set.insert((pen.wrapping_add(i), oy.wrapping_add(ascent).wrapping_sub(j).wrapping_sub(1)));
                }
                pen = pen.wrapping_add(adv.get(at).copied().unwrap_or(0));
            }
        }
    }
    Ok(set)
}

/// ラスタの経路の文字ごとの進み: 1 バイトは jvgasys の幅、全角は MS Gothic の打ち込みの advance。
/// `dx` の指定があればそれが優先される。
///
/// # 契約
/// - 前: `cps` は符号位置の列。`dbcs` は読み込み済みのリンク先 (無ければ `None`)
/// - 拒む: System の字の無い文字なら `End`
/// - 後: 文字ごとの進みの列 (`cps` と同じ数)
/// - 変える: なし
/// - 失敗: 何も変えない
fn raster_advances(api: &'static str, raster: &super::fon::RasterFont, dbcs: Option<&super::ttf::Ttf>, cps: &[u32], extra: i64, dx: Option<&[i32]>) -> Result<Vec<i64>, End> {
    let mut adv = Vec::new();
    for (at, &cp) in cps.iter().enumerate() {
        if let Some(dx) = dx {
            adv.push(i64::from(dx.get(at).copied().unwrap_or(0)));
        } else {
            let w = match raster_cp(cp).map(|c| raster.width(c)) {
                Some(w) if w != 0 => Some(w),
                _ => dbcs.and_then(|ttf| dbcs_strike_pixels(ttf, cp)).map(|(_, a)| a),
            };
            adv.push(w.ok_or(unsupported(api, "System の字の無い文字"))?.wrapping_add(extra));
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
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 塗った後で止まる
fn draw_text(win: &mut Windows, env: &mut Env<'_>, api: &'static str, dc_handle: u32, at: (i64, i64), cps: &[u32], opts: Opts) -> Result<(), End> {
    let (x, y) = at;
    let Opts { opaque: opaque_rect, clip: clip_rect, dx } = opts;
    // 字の出どころ: メモリのフォントがあればそれ。無ければ既定の System のラスタ
    // (選ばれているのが標準の SYSTEM_FONT のときだけ — 他の書体は測っていない)。
    let backend = if memfont_of(win, dc_handle).is_some() {
        Backend::Mem
    } else {
        let state = dc_ref_of(win, api, dc_handle)?;
        let stock = win.gdi.stock(super::SYSTEM_FONT).ok_or(crate::win::state("標準の SYSTEM_FONT"))?;
        if state.font != stock {
            return Err(unsupported(api, "メモリのフォントでないフォントの描画"));
        }
        load_system_raster(win, env);
        if system_raster(win).is_none() {
            return Err(unsupported(api, "System のラスタフォントの無いホスト"));
        }
        load_system_dbcs(win, env);
        Backend::Raster
    };
    let (attributes, dx0, dy0, dx1, dy1) = {
        let state = dc_ref_of(win, api, dc_handle)?;
        let (dx0, dy0) = state.device(0, 0);
        let (dx1, dy1) = state.device(1, 1);
        (state.attributes, dx0, dy0, dx1, dy1)
    };
    let extra = i64::from(attributes.extra);
    // 進み・高さ・ベースラインは出どころごとに。ラスタは固定の大きさ (打ち込みのまま)。
    let (adv, height, ascent) = match backend {
        Backend::Mem => {
            let (ttf, logical) = memfont_of(win, dc_handle).ok_or(crate::win::state("フォントの札が揃わない"))?;
            let adv = advances(ttf, logical, cps, extra, dx.as_deref()).ok_or(unsupported(api, "大きさの決まらないフォント"))?;
            let m = super::textfont::metrics(ttf, logical).ok_or(unsupported(api, "大きさの決まらないフォント"))?;
            (adv, m.first().copied().unwrap_or(0), m.get(1).copied().unwrap_or(0))
        }
        Backend::Raster => {
            let raster = system_raster(win).ok_or(crate::win::state("ラスタフォントの札が揃わない"))?;
            let adv = raster_advances(api, raster, system_dbcs(win), cps, extra, dx.as_deref())?;
            (adv, raster.height, raster.ascent)
        }
    };
    let width = adv.iter().try_fold(0i64, |a, &b| a.checked_add(b)).ok_or(unsupported(api, "大きすぎる幅"))?;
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
        return Err(unsupported(api, "拡大のある装置へのテキスト描画"));
    }
    let (ox, oy) = (x.wrapping_add(dx0), y.wrapping_add(dy0));

    let target = target(win, api, dc_handle)?;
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
        let (l, t) = (area.left.wrapping_add(dx0), area.top.wrapping_add(dy0));
        let (r, b) = (area.right.wrapping_add(dx0), area.bottom.wrapping_add(dy0));
        fill(win, env, api, &target, Area { left: l, top: t, right: r, bottom: b }, Brush::Solid(attributes.background), super::draw::PATCOPY)?;
    }

    // 文字の画素: ペンは文字ごとの進みで進む。白黒のビットマップへはペンの丸めと同じ規則で
    // 白か黒に寄せてから置く (明るさの平均が 0x80 以上なら白 — device::rounded)。
    let color = Rgb::resolve_colorref(attributes.text);
    let raw = if let super::draw::Pixels::Device { format, .. } = &target.pixels {
        let color = super::device::rounded(*format, attributes.text);
        super::surface::to_raw(color, super::surface::Depth::Rgb32, &[]).ok_or(state("32 ビットの色"))?
    } else {
        super::surface::to_raw(color, target.pixels.layout().depth(), target.pixels.palette()).ok_or(state("色表が空の DIB"))?
    };
    let set = collect_pixels(win, api, backend, dc_handle, PixelInput { cps, adv: &adv, ox, oy, ascent })?;

    // クリップの矩形ごとに、灯す画素だけ書く。
    for part in clip.areas() {
        let bounds = *part;
        if set.iter().any(|&(px, py)| px >= bounds.left && px < bounds.right && py >= bounds.top && py < bounds.bottom) {
            paint(win, env, &target.pixels, bounds, |px, py, old| {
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
        if let Some(state) = win.gdi.dc_state_mut(Hgdi(dc_handle)) {
            state.attributes.position = [low_i32(nx), low_i32(y)];
        }
    }
    Ok(())
}

/// # 契約
/// - 前: なし
/// - 拒む: メモリのフォントでないか、読めない文字列か ASCII 外なら End
/// - 後: 描画する文字の番号の列
/// - 変える: env
/// - 失敗: 変えうる env — 読むために借りる
fn drawing_codes(win: &Windows, env: &mut Env<'_>, at: At, _api: &'static str, dc: u32, text: u32, len: u32) -> Result<Result<Vec<u32>, Reply>, End> {
    // 実機は DC でないハンドル (ブラシ・領域・ゴミのどれでも) を ERROR_INVALID_HANDLE で FALSE とする (membad プローブの textout.brush_dc/garbage_dc)。
    if win.gdi.dc_ref(Hgdi(dc)).is_none() {
        return Ok(Err(win.fail(env, at.thread, WinError::INVALID_HANDLE, 0)?));
    }
    let len = crate::guest::host_len(len);
    // 実機は NULL の文字列は ERROR_INVALID_PARAMETER で FALSE、他の読めない文字列は違反を起こす (membad プローブの textout.in_null/in_one)。
    if len > 0 && text == 0 {
        return Ok(Err(win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0)?));
    }
    let bytes = if len == 0 {
        Vec::new()
    } else {
        match read_vec(win, env, at, text, len)? {
            Ok(bytes) => bytes,
            Err(reply) => return Ok(Err(reply)),
        }
    };
    // 実機: 入力の検査 (読めない文字列・矩形) はフォントの種類に関わらず先に起こる
    // (membad プローブの etorect.wild/edge — 既定のフォントでも読めない矩形は違反になる)。
    // 描画自体の拒否は draw_text の頭にある。
    Ok(Ok(cps_of(&bytes)))
}

/// GDI の TextOutA: 文字列を描く。
///
/// 実機で測った規則 (guest/gdidraw.golden): NULL の DC は FALSE。長さ 0 は何も描かずに TRUE。
/// 返り値は TRUE (1)。位置は TA_UPDATECP が無ければ進まない。
///
/// # 契約
/// - 前: `text` に長さの分だけゲストのメモリがある
/// - 拒む: メモリのフォントでないフォント、負の長さ、読めない文字列、拡大のある装置、走査変換できないグリフなら `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で FALSE。他は文字列を描いて TRUE。最後のエラーは変えない @test(sake::gdidraw gdidraw::the_gdidraw_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 読むために借りる。描きかけで止まることがある
fn text_out_a(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, x, y, text, len]: [u32; 5]) -> Result<Reply, End> {
    const API: &str = "TextOutA";
    if dc == 0 {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    }
    if len & 0x8000_0000 != 0 {
        return Err(unsupported(API, "負の長さ"));
    }
    let cps = match drawing_codes(win, env, at, API, dc, text, len)? {
        Ok(cps) => cps,
        Err(reply) => return Ok(reply),
    };
    draw_text(win, env, API, dc, (i64::from(x.cast_signed()), i64::from(y.cast_signed())), &cps, Opts { opaque: None, clip: None, dx: None })?;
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
/// - 拒む: メモリのフォントでないフォント、読めない文字列か矩形か dx、測っていない選択肢、拡大のある装置、走査変換できないグリフなら `End`
/// - 後: 選択肢に従って文字列を描いて TRUE。最後のエラーは変えない @test(sake::gdidraw gdidraw::the_gdidraw_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 読むために借りる。描きかけで止まることがある
fn ext_text_out_a(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, x, y, options, rect, text, len, dx]: [u32; 8]) -> Result<Reply, End> {
    const API: &str = "ExtTextOutA";
    if dc == 0 {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    }
    if options & !6 != 0 {
        return Err(unsupported(API, "ETO_OPAQUE・ETO_CLIPPED 以外の選択肢"));
    }
    let cps = match drawing_codes(win, env, at, API, dc, text, len)? {
        Ok(cps) => cps,
        Err(reply) => return Ok(reply),
    };
    // 矩形: 角はどちらの順でも入れ替える (実機で測った)。
    let area = if rect == 0 {
        None
    } else {
        // 実機は読めない矩形を access violation とする (membad プローブの etorect.wild/edge)。
        let bytes = match crate::win::api::read_bytes::<16>(win, env, at, rect)? {
            Ok(bytes) => Vec::from(bytes),
            Err(reply) => return Ok(reply),
        };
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
        let bytes = read_guest(win, env, dx, crate::guest::host_len(len).saturating_mul(4))?.ok_or(unsupported(API, "読めない dx の列"))?;
        Some(bytes.as_chunks::<4>().0.iter().map(|w| i32::from_le_bytes(*w)).collect::<Vec<i32>>())
    };
    draw_text(win, env, API, dc, (i64::from(x.cast_signed()), i64::from(y.cast_signed())), &cps, Opts { opaque, clip: clipped, dx: dxs })?;
    // 実機は成功すると最後のエラーを 0 にする (membad プローブの etorect.null/control)。
    win.set_last_error(env, at.thread, WinError(0))?;
    Ok(Reply::Return(1))
}

