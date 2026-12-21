//! 転送: PatBlt・BitBlt・MaskBlt・PlgBlt・GradientFill・StretchBlt・StretchDIBits・SetDIBitsToDevice。
use crate::win::division::floor_div;

use crate::win::cases::Gdi32Case;
use super::*;
use crate::win::gdi32::api::{BI_RGB, header_word};
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

/// # 契約
/// - 拒む: 転送元を使う ROP、DC でない、負の大きさ、`fill` の拒むものは `End`
/// - 後: 論理の矩形を選んだブラシと ROP で塗って TRUE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `fill` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn pat_blt(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, width, height, rop): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "PatBlt";
    let code = rop_code(rop);
    if uses_source(code) {
        return Err(unsupported(API, Gdi32Case::RopWithSource));
    }
    let target = draw_target(ctx, API, dc)?;
    let area = area(API, &target.dc, x, y, width, height)?;
    fill(ctx, API, &target, area, selected_brush(ctx, &target.dc)?, code)?;
    Ok(Reply::Return(TRUE))
}

/// 転送元の画素を、転送先の形式の生の値にする。同じ形式 (8 ビットは同じ色表) なら生の値の
/// まま、違えば色を通して変える (8 ビットの転送先は最も近い色の番号)。
///
/// # 契約
/// - 拒む: 色表の外の番号の画素か、色表が空の転送先なら `End`
/// - 後: 同じ形式 (8 ビットは同じ色表) なら生の値のまま、違えば色を通して転送先の形式の値 (8 ビットは最も近い色の番号)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&str, u32, &Pixels, &Pixels) -> Result<u32, End>)]
pub(super) fn convert(api: &'static str, raw: u32, from: &Pixels, to: &Pixels) -> Result<u32, End> {
    let (source, dest) = (from.layout().depth(), to.layout().depth());
    let same_table = source != Depth::Indexed8 || from.palette() == to.palette();
    if source == dest && same_table {
        return Ok(raw);
    }
    let color = from_raw(raw, source, from.palette()).ok_or(unsupported(api, Gdi32Case::PixelOutsideColorTable))?;
    to_raw(color, dest, to.palette()).ok_or(unsupported(api, Gdi32Case::DibEmptyColorTable))
}

/// ブリット系の転送の入り口で作るもの: 転送先と転送元の面、矩形、ずらし、パターン。
pub(super) struct BlitInput {
    pub(super) target: Target,
    pub(super) area: Area,
    pub(super) source: Target,
    pub(super) shift: (i64, i64),
    pub(super) pat: Pattern,
}

/// ブリット系の転送の入り口の処理: 面と矩形とパターンを作り、白黒と色の混ざりを拒む。
///
/// # 契約
/// - 前: `args` は [転送先の DC, x, y, 幅, 高さ, 転送元の DC, 転送元の x, 転送元の y]
/// - 拒む: DC でない、負の大きさ、DC でない転送元、白黒と色の混ざった転送、`pattern` の拒むものなら `End`
/// - 後: 転送先と転送元の面と、矩形と、転送元の位置のずらしと、パターン
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<Gdi>, &str, [u32; 8], bool) -> Result<BlitInput, End>)]
pub(super) fn blit_input(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, args: [u32; 8], use_pattern: bool) -> Result<BlitInput, End> {
    let [dc, x, y, width, height, source_dc, source_x, source_y] = args;
    let target = draw_target(ctx, api, dc)?;
    let area = area(api, &target.dc, x, y, width, height)?;
    let brush = selected_brush(ctx, &target.dc)?;
    let source = target_of_source(ctx, api, source_dc)?;
    let mono = |pixels: &Pixels| matches!(pixels, Pixels::Device { format: Format::Mono, .. });
    if mono(&source.pixels) != mono(&target.pixels) {
        return Err(unsupported(api, Gdi32Case::MonoColorBlt));
    }
    let (sx, sy) = source.dc.device(source_x.cast_signed(), source_y.cast_signed());
    let shift = (sx.saturating_sub(area.left), sy.saturating_sub(area.top));
    let pat = if use_pattern { pattern(api, brush, &target.pixels, &target.dc.attributes)? } else { Pattern::Solid(0) };
    Ok(BlitInput { target, area, source, shift, pat })
}

/// # 契約
/// - 拒む: DC でない、負の大きさ、転送元を使う ROP で NULL か DC でない転送元、転送元のビットマップの外を含む転送、`convert`・`pattern` の拒むもの、帯を読み書きできなければ `End`
/// - 後: 転送元を使わない ROP なら `fill` と同じ。使うなら、clip と重なる矩形ごとに転送元の画素を転送先の形式にして全て読み、ROP (パターン、転送元、転送先) の値で書いて TRUE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 転送元を読むために借りるか、前の矩形を書いた後で止まる
/// - 順序: 転送元の全ての部分を読んでから、転送先の各部分を書く (同じ面で重なっても読んだ値を使う)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn bit_blt(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, width, height, source_dc, source_x, source_y, rop): (u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "BitBlt";
    let Some((code, input)) = blit_entry(ctx, API, rop, [dc, x, y, width, height, source_dc, source_x, source_y])? else {
        return Ok(Reply::Return(TRUE));
    };
    blit(ctx, API, &input.target, input.area, (&input.source.pixels, input.shift), (code, &input.pat))?;
    Ok(Reply::Return(TRUE))
}

/// BitBlt 系の入り口: ROP の番号を読み、入力を用意し、転送元を使わない番号なら塗りつぶす。
///
/// # 契約
/// - 拒む: `blit_input`・`fill` の拒むもの
/// - 後: 転送元を使う番号なら番号と入力。使わない番号なら塗りつぶして `None` (呼び出し側は TRUE で返る)
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, [u32; 8]) -> Result<Option<(u8, BlitInput)>, End>)]
pub(super) fn blit_entry(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, rop: u32, args: [u32; 8]) -> Result<Option<(u8, BlitInput)>, End> {
    let code = rop_code(rop);
    let input = blit_input(ctx, api, args, uses_pattern(code))?;
    if !uses_source(code) {
        let brush = selected_brush(ctx, &input.target.dc)?;
        fill(ctx, api, &input.target, input.area, brush, code)?;
        return Ok(None);
    }
    Ok(Some((code, input)))
}

/// 転送の矩形の並びごとに、転送元の画素を全て読んだ並び (書くのは呼び出し側)。
///
/// # 契約
/// - 拒む: 転送元のビットマップの外を含む転送、`source_pixels` の拒むものなら `End`
/// - 後: clip と重なる矩形ごとに、その矩形と、`shift` だけずらした転送元の画素を転送先の形式にして全て読んだ並び
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Target, Area, (&Pixels, (i64, i64))) -> Result<Vec<(Area, Vec<u32>)>, End>)]
pub(super) fn read_blit_parts(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, area: Area, (source, (dx, dy)): (&Pixels, (i64, i64))) -> Result<Vec<(Area, Vec<u32>)>, End> {
    let mut parts = Vec::new();
    for part in target.clip.intersect(area).areas() {
        let from = part.shift(dx, dy);
        if from.intersect(source.layout().bounds()) != from {
            return Err(unsupported(api, Gdi32Case::BltOutsideSourceBitmap));
        }
        parts.push((*part, source_pixels(ctx, api, source, from, &target.pixels)?));
    }
    Ok(parts)
}

/// 転送元の画素を ROP で転送先の clip と重なる矩形へ写す。
///
/// # 契約
/// - 拒む: 転送元のビットマップの外を含む転送、`source_pixels` の拒むもの、帯を読み書きできなければ `End`
/// - 後: clip と重なる矩形ごとに、`shift` だけずらした転送元の画素を転送先の形式にして全て読み、ROP (パターン、転送元、転送先) の値で書く
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 転送元を読むために借りるか、前の矩形を書いた後で止まる
/// - 順序: 転送元の全ての部分を読んでから、転送先の各部分を書く (同じ面で重なっても読んだ値を使う)
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Target, Area, (&Pixels, (i64, i64)), (u8, &Pattern)) -> Result<(), End>)]
pub(super) fn blit(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, area: Area, (source, (dx, dy)): (&Pixels, (i64, i64)), (code, pat): (u8, &Pattern)) -> Result<(), End> {
    let parts = read_blit_parts(ctx, api, target, area, (source, (dx, dy)))?;
    for (part, pixels) in parts {
        let mut next = pixels.into_iter();
        paint(ctx, &target.pixels, part, |x, y, old| Ok(rop3(code, pat.at(x, y), next.next().ok_or(state("転送元の画素の数"))?, old)))?;
    }
    Ok(())
}

/// GDI の MaskBlt: マスクの画素ごとに 2 つの ROP のどちらかで写す。
///
/// 実機で測った規則 (guest/gdimask.golden):
/// - ROP4 の並び: 第 2 バイト (16–23 ビット) が前景、第 3 バイト (24–31 ビット) が背景の ROP3 の番号。
/// - マスクの白 (ビット 1) の画素は前景、他は背景の ROP で写す。位置は (mx+x, my+y) にずらす。
/// - 幅か高さが 0 か負でも TRUE、DC が NULL なら FALSE、色のマスクなら FALSE。マスクが NULL でも TRUE。
///
/// # 契約
/// - 拒む: DC でない、転送元を使う ROP で DC でない転送元、白黒でないマスクの DIB、転送元のビットマップの外を含む転送、`convert`・`pattern` の拒むもの、帯を読み書きできなければ `End`
/// - 後: 測った規則で写して TRUE。幅か高さが 0 か負なら何もせず TRUE。DC が NULL、色のマスクなら FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 転送元を読むために借りるか、前の矩形を書いた後で止まる
/// - 順序: 転送元の全ての部分を読んでから、転送先の各部分を書く (同じ面で重なっても読んだ値を使う)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn mask_blt(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, width, height, source_dc, source_x, source_y, mask, mx, my, rop): (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "MaskBlt";
    if width.cast_signed() <= 0 || height.cast_signed() <= 0 {
        return Ok(Reply::Return(TRUE));
    }
    if dc == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let [_, _, fore, back] = rop.to_le_bytes();
    let input = blit_input(ctx, API, [dc, x, y, width, height, source_dc, source_x, source_y], uses_pattern(fore) || uses_pattern(back))?;
    let target = input.target;
    let area = input.area;
    let source = input.source;
    let pat = input.pat;
    let shift = input.shift;
    // マスク: NULL なら全部背景。白黒の装置のビットマップならその画素、他は FALSE (実機と同じ)。
    let mask_pixels = if mask == 0 {
        None
    } else {
        match ctx.dll().bitmap(Hgdi(mask)) {
            Some(Bitmap::Device(device)) if matches!(device.format, Format::Mono) => Some(device.clone()),
            Some(_) => return Ok(Reply::Return(FALSE)),
            None => return Err(unsupported(API, Gdi32Case::MaskNotBitmap)),
        }
    };
    // 転送の矩形の並びごとに、転送元を全部読んでから書く。マスクの位置は転送先の矩形の原点からのずれ。
    let parts = read_blit_parts(ctx, API, &target, area, (&source.pixels, shift))?;
    let (origin_x, origin_y) = (area.left, area.top);
    let (mx, my) = (i64::from(mx.cast_signed()), i64::from(my.cast_signed()));
    for (part, pixels) in parts {
        let mut next = pixels.into_iter();
        paint(ctx, &target.pixels, part, |x, y, old| {
            let s = next.next().ok_or(state("転送元の画素の数"))?;
            // マスクの画素: 白なら前景、他は背景。面の外は背景とみなす。
            let foreground = mask_pixels.as_ref().is_some_and(|mask| {
                let bit_x = i64::from(x).saturating_sub(origin_x).saturating_add(mx);
                let bit_y = i64::from(y).saturating_sub(origin_y).saturating_add(my);
                if bit_x < 0 || bit_x >= i64::from(mask.width.cast_signed()) || bit_y < 0 || bit_y >= i64::from(mask.height.cast_signed()) {
                    return false;
                }
                let index = usize::try_from(bit_y).ok().and_then(|row| row.checked_mul(usize::try_from(mask.width).ok()?)).and_then(|base| base.checked_add(usize::try_from(bit_x).ok()?));
                index.is_some_and(|index| mask.pixels.get(index) == Some(&device::WHITE))
            });
            let code = if foreground { fore } else { back };
            Ok(rop3(code, pat.at(x, y), s, old))
        })?;
    }
    Ok(Reply::Return(TRUE))
}


/// GDI の PlgBlt: 転送元の矩形を平行四辺形に写す。
///
/// 実機で測った規則 (guest/gdiplg.golden):
/// - 3 つの点は上左・上右・下左で、転送元の (0,0) が上左・(幅,0) 方向が上右・(0,高さ) 方向が下左へ写る。
/// - 転送先の画素ごとに逆のアフィン写像で転送元の位置を求め、切り捨てた画素を写す。
///   逆の位置が転送元の矩形の内側の画素だけが写る。
/// - DC が NULL なら FALSE。幅か高さが 0 か負でも TRUE。
///
/// 伸縮する転送 (StretchBlt・PlgBlt) が何もしないで返す答え。DC が NULL なら FALSE、幅か高さが 0 か負なら
/// 何もせず TRUE (実機で測った — guest/gdistr.golden の zero.width・neg.width)。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 何もしないならその答え、転送するなら `None`
/// - 変える: なし
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (確かめるだけ)
#[flux_rs::spec(fn(u32, u32, u32) -> Option<Reply>)]
fn nothing_to_stretch(dc: u32, width: u32, height: u32) -> Option<Reply> {
    if dc == 0 {
        return Some(Reply::Return(FALSE));
    }
    (width.cast_signed() <= 0 || height.cast_signed() <= 0).then_some(Reply::Return(TRUE))
}

/// # 契約
/// - 前: `points` に POINT の 3 つの並びがゲストのメモリにある
/// - 拒む: DC でないハンドル、読めない points、マスクを使う転送、32 ビットでない面なら `End`
/// - 後: 測った規則で写して TRUE。幅か高さが 0 か負なら何もせず TRUE。DC が NULL なら FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn plg_blt(ctx: &mut Ctx<'_, '_, Gdi>, (dc, points, source_dc, sx, sy, swidth, sheight, mask, _mx, _my): (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "PlgBlt";
    if let Some(reply) = nothing_to_stretch(dc, swidth, sheight) {
        return Ok(reply);
    }
    if mask != 0 {
        return Err(unsupported(API, Gdi32Case::MaskBlt));
    }
    // 3 つの点を読む: 上左・上右・下左。
    let target = draw_target(ctx, API, dc)?;
    let pts = read_points(ctx, API, &target, points, 3)?;
    let [(x0, y0), (x1, y1), (x2, y2)] = match pts.as_slice() {
        [a, b, c] => [*a, *b, *c],
        _ => return Err(state("点の並び")),
    };
    let source = target_of_source(ctx, API, source_dc)?;
    if !matches!(source.pixels.layout().depth(), Depth::Rgb32) || !matches!(target.pixels.layout().depth(), Depth::Rgb32) {
        return Err(unsupported(API, Gdi32Case::SurfaceNot32));
    }
    // 転送元の矩形全体を読む。
    let sw = i64::from(swidth.cast_signed());
    let sh = i64::from(sheight.cast_signed());
    let source_area = Area { left: i64::from(sx.cast_signed()), top: i64::from(sy.cast_signed()), right: i64::from(sx.cast_signed()).checked_add(sw).ok_or(state("転送元の矩形"))?, bottom: i64::from(sy.cast_signed()).checked_add(sh).ok_or(state("転送元の矩形"))? };
    if source_area.intersect(source.pixels.layout().bounds()) != source_area {
        return Err(unsupported(API, Gdi32Case::BltOutsideSourceBitmap));
    }
    let pixels = source_pixels(ctx, API, &source.pixels, source_area, &target.pixels)?;
    // 逆のアフィン写像を整数の有理数演算で: dst = p0 + (u/sw)(p1-p0) + (v/sh)(p2-p0) を
    // u,v について解くと u = sw·sh·(dx·D - B·dy)/det (切り捨ては床)。実機で測った規則と一致する
    // (guest/gdiplg.golden の shear: ちょうど半分の位置は下へ切り捨て)。
    let a = x1.checked_sub(x0).and_then(|d| d.checked_mul(sh)).ok_or(state("写像の係数"))?;
    let b = x2.checked_sub(x0).and_then(|d| d.checked_mul(sw)).ok_or(state("写像の係数"))?;
    let c = y1.checked_sub(y0).and_then(|d| d.checked_mul(sh)).ok_or(state("写像の係数"))?;
    let d = y2.checked_sub(y0).and_then(|d| d.checked_mul(sw)).ok_or(state("写像の係数"))?;
    let det = a.checked_mul(d).and_then(|ad| b.checked_mul(c).and_then(|bc| ad.checked_sub(bc))).ok_or(state("写像の係数"))?;
    if det == 0 {
        return Ok(Reply::Return(TRUE));
    }
    let scale = sw.checked_mul(sh).ok_or(state("写像の係数"))?;
    // 4 つの角を囲む矩形を走査する。
    let x3 = x1.checked_sub(x0).and_then(|d| x2.checked_add(d)).ok_or(state("角の位置"))?;
    let y3 = y1.checked_sub(y0).and_then(|d| y2.checked_add(d)).ok_or(state("角の位置"))?;
    let left = x0.min(x1).min(x2).min(x3);
    let right = x0.max(x1).max(x2).max(x3);
    let top = y0.min(y1).min(y2).min(y3);
    let bottom = y0.max(y1).max(y2).max(y3);
    let bounds = Area { left, top, right: right.checked_add(1).ok_or(state("走査の矩形"))?, bottom: bottom.checked_add(1).ok_or(state("走査の矩形"))? };
    for part in target.clip.intersect(bounds).areas() {
        let part = *part;
        paint(ctx, &target.pixels, part, |x, y, old| {
            let dx = i64::from(x).checked_sub(x0).ok_or(state("画素の位置"))?;
            let dy = i64::from(y).checked_sub(y0).ok_or(state("画素の位置"))?;
            let unum = dx.checked_mul(d).and_then(|xd| b.checked_mul(dy).and_then(|bd| xd.checked_sub(bd))).and_then(|v| v.checked_mul(scale)).ok_or(state("写像の分子"))?;
            let vnum = a.checked_mul(dy).and_then(|ad| dx.checked_mul(c).and_then(|xc| ad.checked_sub(xc))).and_then(|v| v.checked_mul(scale)).ok_or(state("写像の分子"))?;
            let su = floor_div(unum, det);
            let sv = floor_div(vnum, det);
            if su < 0 || su >= sw || sv < 0 || sv >= sh {
                return Ok(old);
            }
            let index = usize::try_from(sv).ok().and_then(|row| row.checked_mul(usize::try_from(sw).ok()?)).and_then(|base| base.checked_add(usize::try_from(su).ok()?));
            let pixel = index.and_then(|index| pixels.get(index).copied()).unwrap_or(old);
            Ok(pixel)
        })?;
    }
    Ok(Reply::Return(TRUE))
}

/// GDI の GradientFill (msimg32 のものが呼ぶ gdi32 のもの): 矩形のグラデーション。
///
/// 実機で測った規則 (guest/gdigrad.golden):
/// - 矩形は頂点の番号の組で、頂点の座標が矩形を決める。縦 (RECT_V) なら色は y だけで変わる。
/// - 16 ビットの道は切り捨てで補間し (c0 + (c1-c0)×位置÷幅の床)、8 ビットはその上位のバイト。
/// - 矩形は左上を含み右下を含まない。DC が NULL・番号が範囲の外・要素が NULL なら FALSE。
///
/// # 契約
/// - 前: `vertices` に TRIVERTEX の並び、`elements` に GRADIENT_RECT の並びがゲストのメモリにある
/// - 拒む: DC でないハンドル、読めない頂点か要素、三角形の要素、32 ビットでない面なら `End`
/// - 後: 測った規則で塗って TRUE。DC が NULL・番号が範囲の外・要素か頂点が NULL なら FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn gradient_fill(ctx: &mut Ctx<'_, '_, Gdi>, (dc, vertices, nvertices, elements, nelements, mode): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GdiGradientFill";
    if dc == 0 || vertices == 0 || elements == 0 {
        return Ok(Reply::Return(FALSE));
    }
    if mode > 1 {
        return Err(unsupported(API, Gdi32Case::TriangleMesh));
    }
    // 頂点を全部読む: 1 つは 16 バイト (x, y, 赤・緑・青・アルファの 16 ビット)。
    let count = usize::try_from(nvertices).map_err(|_| state("頂点の数"))?;
    let mut verts = Vec::new();
    for i in 0..count {
        let addr = vertices.checked_add(u32::try_from(i).ok().and_then(|i| i.checked_mul(16)).ok_or(state("頂点の場所"))?).ok_or(state("頂点の場所"))?;
        let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(addr), 16).or_unsupported(API, Gdi32Case::UnreadableVertex)?;
        let word = |at: usize| -> Result<u32, End> {
            let pair: [u8; 2] = bytes.get(at..at.checked_add(2).ok_or(state("頂点の並び"))?).and_then(|b| b.try_into().ok()).ok_or(state("頂点の並び"))?;
            Ok(u32::from(u16::from_le_bytes(pair)))
        };
        let dword = |at: usize| -> Result<i64, End> {
            let quad: [u8; 4] = bytes.get(at..at.checked_add(4).ok_or(state("頂点の並び"))?).and_then(|b| b.try_into().ok()).ok_or(state("頂点の並び"))?;
            Ok(i64::from(i32::from_le_bytes(quad)))
        };
        verts.push((dword(0)?, dword(4)?, word(8)?, word(10)?, word(12)?, word(14)?));
    }
    let target = draw_target(ctx, API, dc)?;
    if !matches!(target.pixels.layout().depth(), Depth::Rgb32) {
        return Err(unsupported(API, Gdi32Case::SurfaceNot32));
    }
    // 矩形の要素ごとに塗る。
    for i in 0..nelements {
        let addr = elements.checked_add(i.checked_mul(8).ok_or(state("要素の場所"))?).ok_or(state("要素の場所"))?;
        let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(addr), 8).or_unsupported(API, Gdi32Case::UnreadableElement)?;
        let pair: [u8; 4] = bytes.get(0..4).and_then(|b| b.try_into().ok()).ok_or(state("要素の並び"))?;
        let upper = u32::from_le_bytes(pair);
        let pair: [u8; 4] = bytes.get(4..8).and_then(|b| b.try_into().ok()).ok_or(state("要素の並び"))?;
        let lower = u32::from_le_bytes(pair);
        // 実機の検査は番号が頂点の数を「超える」ときだけ拒む (ちょうどの数は通る — gdigrad.golden の one.vertex)。
        if upper > nvertices || lower > nvertices {
            return Ok(Reply::Return(FALSE));
        }
        let last = count.saturating_sub(1);
        let vertex = |index: u32| -> (i64, i64, u32, u32, u32, u32) {
            usize::try_from(index).ok().map(|i| i.min(last)).and_then(|i| verts.get(i).copied()).unwrap_or_default()
        };
        let (ux, uy, ur, ug, ub, ua) = vertex(upper);
        let (lx, ly, lr, lg, lb, la) = vertex(lower);
        let (left, right) = (ux.min(lx), ux.max(lx));
        let (top, bottom) = (uy.min(ly), uy.max(ly));
        if left == right || top == bottom {
            continue;
        }
        // 右下を含まない矩形で塗る。横なら x・縦なら y で補間する。
        let width = right.checked_sub(left).ok_or(state("矩形の幅"))?;
        let height = bottom.checked_sub(top).ok_or(state("矩形の高さ"))?;
        let area = Area { left, top, right, bottom };
        // 頂点の色は矩形の端ごとに対応する: 上左の頂点が小さい方の端とは限らない。
        for part in target.clip.intersect(area).areas() {
            let part = *part;
            paint(ctx, &target.pixels, part, |x, y, _old| {
                // 位置の比: 横なら x、縦なら y。頂点のどちらが始まりかで向きを決める。
                let (pos, span, invert) = if mode == 0 {
                    let pos = i64::from(x).checked_sub(left).ok_or(state("位置"))?;
                    (pos, width, ux > lx)
                } else {
                    let pos = i64::from(y).checked_sub(top).ok_or(state("位置"))?;
                    (pos, height, uy > ly)
                };
                let channel = |c0: u32, c1: u32| -> Result<u32, End> {
                    let (c0, c1) = if invert { (c1, c0) } else { (c0, c1) };
                    let diff = i64::from(c1).checked_sub(i64::from(c0)).ok_or(state("道の差"))?;
                    let step = diff.checked_mul(pos).ok_or(state("道の積"))?;
                    let value = i64::from(c0).checked_add(floor_div(step, span)).ok_or(state("道の値"))?;
                    Ok(u32::try_from(value.clamp(0, 0xFFFF).cast_unsigned()).unwrap_or(0) >> 8 & 0xFF)
                };
                let r = channel(ur, lr)?;
                let g = channel(ug, lg)?;
                let b = channel(ub, lb)?;
                let a = channel(ua, la)?;
                Ok(r << 16 | g << 8 | b | a << 24)
            })?;
        }
    }
    Ok(Reply::Return(TRUE))
}

/// GDI の StretchBlt: 大きさの違う矩形を伸縮して写す。
///
/// 実機で測った規則 (guest/gdistr.golden):
/// - 拡大は転送先の画素の真ん中にいちばん近い転送元の画素 ((2×先+1)×元÷(2×先の数) の切り捨て — 3→5 は 0,0,1,2,2)。
/// - 縮小はモードで変わる: BLACKONWHITE (作ったとき) は画素の積 (AND)、WHITEONBLACK は和 (OR)、COLORONCOLOR は真ん中にいちばん近い画素を選ぶ。
/// - COLORONCOLOR で一軸だけ 1 画素伸縮するときは末尾の画素を繰り返すか落とす (kikizake scale-x・scale-y)。
/// - DC が NULL なら FALSE。幅か高さが 0 か負でも TRUE。
///
/// # 契約
/// - 拒む: DC でない、転送元を使う ROP で DC でない転送元、転送元のビットマップの外を含む転送、4 より大きい伸縮の形、`convert`・`pattern` の拒むもの、帯を読み書きできなければ `End`
/// - 後: 測った規則で写して TRUE。幅か高さが 0 か負なら何もせず TRUE。DC が NULL なら FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 転送元を読むために借りるか、前の矩形を書いた後で止まる
/// - 順序: 転送元の矩形を全部読んでから転送先を書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn stretch_blt(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, width, height, source_dc, source_x, source_y, swidth, sheight, rop): (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "StretchBlt";
    if let Some(reply) = nothing_to_stretch(dc, width, height) {
        return Ok(reply);
    }
    let Some((code, input)) = blit_entry(ctx, API, rop, [dc, x, y, width, height, source_dc, source_x, source_y])? else {
        return Ok(Reply::Return(TRUE));
    };
    // 転送元の矩形を全部読む。形式の変換は転送先の形式で。
    let mode = input.target.dc.attributes.stretch;
    if mode > 4 {
        return Err(unsupported(API, Gdi32Case::StretchModeAbove4));
    }
    let (sx, sy) = input.source.dc.device(source_x.cast_signed(), source_y.cast_signed());
    let srect = Area { left: sx, top: sy, right: sx.checked_add(i64::from(swidth.cast_signed())).ok_or(state("転送元の矩形"))?, bottom: sy.checked_add(i64::from(sheight.cast_signed())).ok_or(state("転送元の矩形"))? };
    if swidth != 0 && sheight != 0 && width != 0 && height != 0 && srect.intersect(input.source.pixels.layout().bounds()) != srect {
        return Err(unsupported(API, Gdi32Case::BltOutsideSourceBitmap));
    }
    let pixels = if width != 0 && height != 0 && swidth != 0 && sheight != 0 { source_pixels(ctx, API, &input.source.pixels, srect, &input.target.pixels)? } else { Vec::new() };
    // 転送先の画素ごとに転送元を選ぶ。縮む方向ではモードに従って畳む。
    let (sw, sh) = (i64::from(swidth.cast_signed()), i64::from(sheight.cast_signed()));
    let (dw, dh) = (i64::from(width.cast_signed()), i64::from(height.cast_signed()));
    let job = ScaledBlit { target: &input.target, area: input.area, pat: &input.pat, pixels: &pixels, sw, sh, dw, dh, mode, code };
    paint_scaled(ctx, &job)?;
    Ok(Reply::Return(TRUE))
}

/// 32 ビットの DIB のメモリ `bits` の `row` 行目 (`row_bytes` バイト) を読む。
///
/// # 契約
/// - 拒む: 行の場所が 32 ビットを越えれば `State`。読めなければ `api` の扱わない使い方。kome の失敗は `End`
/// - 後: `bits + row * row_bytes` からの `row_bytes` バイト
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32, u32) -> Result<Vec<u8>, End>)]
pub(super) fn dib_row(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, bits: u32, row: u32, row_bytes: u32) -> Result<Vec<u8>, End> {
    let at = row.checked_mul(row_bytes).and_then(|offset| bits.checked_add(offset)).ok_or(state("画素の場所"))?;
    let len = usize::try_from(row_bytes).map_err(|_| state("行の長さ"))?;
    abi::read_vec(ctx.core().process, ctx.env(), Va::new(at), len).or_unsupported(api, Gdi32Case::UnreadablePixels)
}

/// gdi32 の StretchDIBits: メモリの DIB を伸縮して DC に写す。写像は StretchBlt と同じ規則
/// (拡大は真ん中・縮小は伸縮のモードで畳む — 実機で測った)。走査線は画像の下から数える。
///
/// # 契約
/// - 拒む: DC でない、BITMAPINFOHEADER 以外の見出し、32 ビットの BI_RGB 以外の形、DIB_PAL_COLORS、読めない画素か見出し、白黒と色の混ざった転送、4 より大きい伸縮の形、`pattern` の拒むものは `End`
/// - 後: 成功なら転送元の画像の高さ (絶対値) を返す。DC が NULL なら 0。幅か高さが 0 か負なら何もせず成功
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素か見出しを読むために借りるか、帯を借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn stretch_di_bits(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, width, height, xs, ys, swidth, sheight, bits, info, usage, rop): (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "StretchDIBits";
    if dc == 0 {
        return Ok(Reply::Return(0));
    }
    let target = draw_target(ctx, API, dc)?;
    if matches!(&target.pixels, Pixels::Device { format: Format::Mono, .. }) {
        return Err(unsupported(API, Gdi32Case::MixedMonoAndColorBlt));
    }
    // 見出しを読む。
    let (src_width, src_height) = read_dib_header(ctx, API, info, usage)?;
    let image_height = src_height.unsigned_abs();
    let success = image_height;
    // 幅か高さが 0 か負なら何もせず成功 (実機で測った — zero.dw・neg.dw)。
    if width.cast_signed() <= 0 || height.cast_signed() <= 0 {
        return Ok(Reply::Return(success));
    }
    let (sw, sh) = (i64::from(swidth.cast_signed()), i64::from(sheight.cast_signed()));
    if sw <= 0 || sh <= 0 {
        return Ok(Reply::Return(success));
    }
    let mode = target.dc.attributes.stretch;
    if mode > 4 {
        return Err(unsupported(API, Gdi32Case::StretchModeAbove4));
    }
    // 転送元の画素を上の行から並べて読む (走査線は画像の下から数える)。
    let mut pixels = Vec::new();
    let row_bytes = src_width.checked_mul(4).ok_or(state("行の長さ"))?;
    let top_down = src_height < 0;
    let mut v: i64 = 0;
    while v < sh {
        // 上から v 番目の行は走査線 ys+sh-1-v。
        let scanline = i64::from(ys.cast_signed()).checked_add(sh.checked_sub(1).and_then(|w| w.checked_sub(v)).ok_or(state("走査線"))?).ok_or(state("走査線"))?;
        // メモリの行: 下向きなら走査線のまま、上向きなら裏返す。
        let memory = if top_down { i64::from(image_height).checked_sub(scanline.checked_add(1).ok_or(state("走査線"))?).ok_or(state("走査線"))? } else { scanline };
        let bytes = dib_row(ctx, API, bits, u32::try_from(memory).map_err(|_| state("画素の場所"))?, row_bytes)?;
        let mut cx: i64 = 0;
        while cx < sw {
            let col = i64::from(xs.cast_signed()).checked_add(cx).ok_or(state("画素の位置"))?;
            let offset = usize::try_from(col).ok().and_then(|c| c.checked_mul(4)).ok_or(state("画素の位置"))?;
            let px: [u8; 4] = bytes.get(offset..offset.saturating_add(4)).and_then(|part| part.try_into().ok()).ok_or(unsupported(API, Gdi32Case::UnreadablePixels))?;
            pixels.push(u32::from_le_bytes(px));
            cx = cx.checked_add(1).ok_or(state("画素の位置"))?;
        }
        v = v.checked_add(1).ok_or(state("走査線"))?;
    }
    // 転送先の矩形とパターン。
    let code = rop_code(rop);
    let (dx, dy) = target.dc.device(x.cast_signed(), y.cast_signed());
    let (dw, dh) = (i64::from(width.cast_signed()), i64::from(height.cast_signed()));
    let area = Area { left: dx, top: dy, right: dx.checked_add(dw).ok_or(state("矩形"))?, bottom: dy.checked_add(dh).ok_or(state("矩形"))? };
    let brush = selected_brush(ctx, &target.dc)?;
    let pat = pattern(API, brush, &target.pixels, &target.dc.attributes)?;
    if !uses_source(code) {
        fill(ctx, API, &target, area, brush, code)?;
        return Ok(Reply::Return(success));
    }
    let job = ScaledBlit { target: &target, area, pat: &pat, pixels: &pixels, sw, sh, dw, dh, mode, code };
    paint_scaled(ctx, &job)?;
    Ok(Reply::Return(success))
}

/// gdi32 の SetDIBitsToDevice: メモリの DIB を伸縮せず DC に写す (実機で測った規則)。
///
/// 走査線は画像の下から数える。写す行走用は [ys, ys+高さ) と [start, start+行数) の両方に入るもので、
/// バッファのメモリの行 j は走査線 start+j を持つ。高さが負 (上の行から) の画像を全部写すなら、行は逆に
/// 並ぶ (guest/dibdevice.golden の rgb24.topdown)。戻り値は
/// min(start+行数, ys+高さ) - start (0 未満なら 0 — 実機で測った)。
///
/// # 契約
/// - 拒む: DC でない、[`read_source`] の拒む見出し、読めない画素、転送元の行の外の画素、高さが負の画像の一部の走査線は `End`
/// - 後: 行走用を転送先の形式にして写し (色表の外の番号の画素は黒)、上の式の数を返す。DC が NULL なら 0 @test(sake::guests gditodev::the_default_host_matches_windows) @test(sake::guests dibdevice::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素か見出しを読むために借りるか、帯を借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn set_di_bits_to_device(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, width, height, xs, ys, start, lines, bits, info, usage): (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "SetDIBitsToDevice";
    if dc == 0 {
        return Ok(Reply::Return(0));
    }
    let target = draw_target(ctx, API, dc)?;
    let source = read_source(ctx, API, info, usage)?;
    // 戻り値: min(start+行数, ys+高さ) - start (0 未満なら 0)。
    let end = start.saturating_add(lines).min(ys.cast_signed().checked_add(height.cast_signed()).and_then(|v| u32::try_from(v).ok()).unwrap_or(0));
    let result = end.saturating_sub(start);
    if width == 0 || height == 0 {
        return Ok(Reply::Return(result));
    }
    // 写す行走用: [max(ys, start), min(ys+高さ, start+行数))。
    let lo = ys.max(start);
    let hi = ys.saturating_add(height).min(end);
    let span = source.layout.span(0, 0, source.layout.width()).ok_or(state("転送元の行"))?;
    let from = source.layout.depth();
    let (to, colors) = (target.pixels.layout().depth(), target.pixels.palette());
    let (dx, dy) = target.dc.device(x.cast_signed(), y.cast_signed());
    let flipped = source.layout.top_down();
    if flipped && (start != 0 || lines != source.layout.height()) {
        return Err(unsupported(API, Gdi32Case::TopDownScanLines));
    }
    let mut scanline = lo;
    while scanline < hi {
        // 走査線 s の行は転送先の上から (ys+高さ-1-s) 番目。
        let from_top = ys.checked_add(height).and_then(|v| v.checked_sub(1)).and_then(|v| v.checked_sub(scanline)).ok_or(state("走査線"))?;
        let row_y = dy.checked_add(i64::from(from_top)).ok_or(state("行の位置"))?;
        // バッファのメモリの行は scanline - start (上の行から並ぶ画像なら終わりから数える)。
        let from_start = scanline.checked_sub(start).ok_or(state("走査線"))?;
        let memory = if flipped { lines.checked_sub(1).and_then(|last| last.checked_sub(from_start)).ok_or(state("走査線"))? } else { from_start };
        let bytes = dib_row(ctx, API, bits, memory, source.layout.stride())?;
        let xoff = i64::from(xs.cast_signed());
        let w = i64::from(width);
        let area = Area { left: dx, top: row_y, right: dx.checked_add(w).ok_or(state("矩形"))?, bottom: row_y.checked_add(1).ok_or(state("矩形"))? };
        for part in target.clip.intersect(area).areas() {
            paint(ctx, &target.pixels, *part, |px, _, _| {
                let col = i64::from(px).checked_sub(dx).and_then(|c| c.checked_add(xoff)).ok_or(state("画素の位置"))?;
                let raw = u32::try_from(col).ok().and_then(|col| span.get(&bytes, col, 0)).ok_or(unsupported(API, Gdi32Case::BltOutsideSourceBitmap))?;
                if from == to && !from.packed() && from != Depth::Indexed8 {
                    return Ok(raw);
                }
                let color = from_raw(raw, from, &source.palette).unwrap_or(BLACK);
                to_raw(color, to, colors).ok_or(unsupported(API, Gdi32Case::DibEmptyColorTable))
            })?;
        }
        scanline = scanline.checked_add(1).ok_or(state("走査線"))?;
    }
    Ok(Reply::Return(result))
}

/// メモリの DIB (SetDIBitsToDevice の転送元) の並びと色表。
struct SourceDib {
    /// 幅・高さ・形式と行の幅。
    layout: Layout,
    /// 色表 (8 ビット以下の形式だけ)。
    palette: Vec<Quad>,
}

/// SetDIBitsToDevice の転送元の見出しと色表を読む。
///
/// # 契約
/// - 拒む: 読めない、BITMAPINFOHEADER 以外、BI_RGB 以外の圧縮、8・24・32 以外のビット数、DIB_PAL_COLORS、並びを作れない大きさ、ビット数より多い色なら `End`
/// - 後: 転送元の並びと、8 ビットなら biClrUsed (0 なら 256) 個の色表 @test(sake::guests dibdevice::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 見出しを読むために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32) -> Result<SourceDib, End>)]
fn read_source(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, info: u32, usage: u32) -> Result<SourceDib, End> {
    let header = abi::read_vec(ctx.core().process, ctx.env(), Va::new(info), INFO_HEADER).or_unsupported(api, Gdi32Case::UnreadableBitmapInfo)?;
    let [bits_low, bits_high] = [14, 15].map(|at: usize| header.get(at).copied().unwrap_or(0));
    if header_word(&header, 0) != 40 {
        return Err(unsupported(api, Gdi32Case::OtherInfoHeader));
    }
    if header_word(&header, 16) != BI_RGB {
        return Err(unsupported(api, Gdi32Case::OtherCompression));
    }
    if usage != 0 {
        return Err(unsupported(api, Gdi32Case::DibPalColors));
    }
    let depth = match Depth::from_bits(u16::from_le_bytes([bits_low, bits_high])) {
        Some(depth @ (Depth::Indexed8 | Depth::Rgb24 | Depth::Rgb32)) => depth,
        Some(Depth::Indexed1 | Depth::Indexed4 | Depth::Rgb555 | Depth::Rgb565) | None => return Err(unsupported(api, Gdi32Case::OtherBitCount)),
    };
    let layout = Layout::new(header_word(&header, 4).cast_signed(), header_word(&header, 8).cast_signed(), depth).ok_or(unsupported(api, Gdi32Case::DibBadSize))?;
    let palette = if depth == Depth::Indexed8 {
        let count = match header_word(&header, 32) {
            0 => FULL_TABLE,
            used if used <= FULL_TABLE => used,
            _ => return Err(unsupported(api, Gdi32Case::ColorsBeyondBitCount)),
        };
        let table = info.checked_add(40).ok_or(unsupported(api, Gdi32Case::UnreadableBitmapInfo))?;
        let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(table), host_len(count.saturating_mul(4))).or_unsupported(api, Gdi32Case::UnreadableBitmapInfo)?;
        bytes.as_chunks::<4>().0.iter().map(|quad| Quad::from_bytes(*quad)).collect()
    } else {
        Vec::new()
    };
    Ok(SourceDib { layout, palette })
}

/// 色表の外の番号の画素の色 (guest/dibdevice.golden の index8.used10)。
const BLACK: Rgb = Rgb { red: 0, green: 0, blue: 0 };
/// BITMAPINFOHEADER のバイト数。
const INFO_HEADER: usize = 40;
/// 8 ビットの DIB の色表の色の数。
const FULL_TABLE: u32 = 256;

/// DIB の見出しを読んで検査する (32 ビットの BI_RGB の BITMAPINFOHEADER)。
///
/// # 契約
/// - 拒む: 読めない、BITMAPINFOHEADER 以外、32 ビットの BI_RGB 以外、DIB_PAL_COLORS なら `End`
/// - 後: (幅, 高さ) を返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 見出しを読むために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32) -> Result<(u32, i32), End>)]
pub(super) fn read_dib_header(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, info: u32, usage: u32) -> Result<(u32, i32), End> {
    let header = abi::read_vec(ctx.core().process, ctx.env(), Va::new(info), 40).or_unsupported(api, Gdi32Case::UnreadableBitmapInfo)?;
    let word = |at: usize| header.get(at..at.saturating_add(4)).and_then(|part| part.try_into().ok()).map_or(0, u32::from_le_bytes);
    if usize::try_from(word(0)) != Ok(40) {
        return Err(unsupported(api, Gdi32Case::OtherInfoHeader));
    }
    let depth = word(12) >> 16;
    let compression = word(16);
    if depth != 32 || compression != 0 {
        return Err(unsupported(api, Gdi32Case::Other32BitCompression));
    }
    if usage != 0 {
        return Err(unsupported(api, Gdi32Case::DibPalColors));
    }
    Ok((word(4), word(8).cast_signed()))
}

/// 伸縮の転送の注文。
pub(super) struct ScaledBlit<'a> {
    /// 転送先。
    pub(super) target: &'a Target,
    /// 転送先の矩形。
    pub(super) area: Area,
    /// パターン。
    pub(super) pat: &'a Pattern,
    /// 転送元の画素 (上の行から、幅 sw)。
    pub(super) pixels: &'a [u32],
    /// 転送元の幅と高さ。
    pub(super) sw: i64,
    /// 転送元の高さ。
    pub(super) sh: i64,
    /// 転送先の幅。
    pub(super) dw: i64,
    /// 転送先の高さ。
    pub(super) dh: i64,
    /// 伸縮のモード。
    pub(super) mode: u32,
    /// ROP の番号。
    pub(super) code: u8,
}

/// 転送先の 1 画素に対応する転送元の区間を、一軸ずつ求める。
///
/// # 契約
/// - 前: 0 ≦ at < dst
/// - 拒む: 写像の計算が溢れれば `End`
/// - 後: BLACKONWHITE・WHITEONBLACK の縮小では畳む区間、他では 1 画素の区間
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i64, i64, i64, u32, bool) -> Result<std::ops::Range<i64>, End>)]
pub(super) fn scaled_span(at: i64, src: i64, dst: i64, mode: u32, other_unscaled: bool) -> Result<std::ops::Range<i64>, End> {
    if matches!(mode, 1 | 2) && src > dst {
        let edge = |i: i64| i.checked_mul(src).and_then(|v| v.checked_div(dst)).ok_or(state("写像"));
        return Ok(edge(at)?..edge(at.checked_add(1).ok_or(state("写像"))?)?);
    }
    let index = match mode {
        // HALFTONE は両端を合わせる。
        4 if dst <= 1 => 0,
        4 => src.checked_sub(1).and_then(|n| at.checked_mul(n)).and_then(|v| v.checked_div(dst.checked_sub(1)?)).ok_or(state("写像"))?,
        // GDI.STRETCH.DDA: 一軸だけ 1 画素伸縮するときは末尾の画素を繰り返すか落とす。
        3 if src > 0 && other_unscaled && src.abs_diff(dst) == 1 => at.min(src.saturating_sub(1)),
        // (2i + 1) × 元 ÷ (2 × 先) で画素の中央を選ぶ。
        _ => at.checked_mul(2).and_then(|v| v.checked_add(1)).and_then(|v| v.checked_mul(src)).and_then(|v| v.checked_div(dst.checked_mul(2)?)).ok_or(state("写像"))?,
    };
    Ok(index..index.checked_add(1).ok_or(state("写像"))?)
}

/// 転送先の一点に対応する色を求める。縮む方向ではモードに従って畳む。
///
/// # 契約
/// - 前: 転送先の矩形内の点、転送元は上の行から幅 sw で並ぶ
/// - 拒む: 座標または添字の計算が溢れたら `End`
/// - 後: BLACKONWHITE は AND、WHITEONBLACK は OR、他は対応する一画素
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&ScaledBlit, u32, u32) -> Result<u32, End>)]
pub(super) fn scaled_pixel(job: &ScaledBlit<'_>, px: u32, py: u32) -> Result<u32, End> {
    let col = i64::from(px).checked_sub(job.area.left).ok_or(state("画素の位置"))?;
    let row = i64::from(py).checked_sub(job.area.top).ok_or(state("画素の位置"))?;
    let columns = scaled_span(col, job.sw, job.dw, job.mode, job.sh == job.dh)?;
    let rows = scaled_span(row, job.sh, job.dh, job.mode, job.sw == job.dw)?;
    let coord = |n: i64| usize::try_from(n).map_err(|_| state("転送元の画素"));
    // 単一点は直接読む。幅や高さが 0 のときも、負の添字は拒み、画素が無ければ黒。
    if job.pixels.is_empty() || (columns.end.abs_diff(columns.start) == 1 && rows.end.abs_diff(rows.start) == 1) {
        let offset = rows.start.checked_mul(job.sw).and_then(|base| base.checked_add(columns.start)).ok_or(state("転送元の画素"))?;
        return Ok(job.pixels.get(coord(offset)?).copied().unwrap_or(0));
    }
    // 行の帯を先に確定し、画素ごとの乗算と添字検査を省く。
    let stride = coord(job.sw)?;
    let top = coord(rows.start)?.checked_mul(stride).ok_or(state("転送元の画素"))?;
    let bottom = coord(rows.end)?.checked_mul(stride).ok_or(state("転送元の画素"))?;
    let band = job.pixels.get(top..bottom).ok_or(state("転送元の画素"))?;
    let left = coord(columns.start)?;
    let right = coord(columns.end)?;
    let mut color = if job.mode == 1 { u32::MAX } else { 0 };
    for line in band.chunks_exact(stride.max(1)) {
        let span = line.get(left..right).ok_or(state("転送元の画素"))?;
        color = if job.mode == 1 {
            span.iter().fold(color, |acc, pixel| acc & pixel)
        } else {
            span.iter().fold(color, |acc, pixel| acc | pixel)
        };
    }
    Ok(color)
}

/// 伸縮の転送の核: 転送先の画素ごとに転送元を選び、ROP を適用する。
/// `pixels` は転送元の矩形を上の行から並べたもの (幅 sw)。
///
/// # 契約
/// - 前: `pixels` は sw × sh の並び、`target` は用意済み
/// - 拒む: 帯を読み書きできなければ `End`
/// - 後: 転送先の矩形を ROP で書く
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 帯を借りる
pub(super) fn paint_scaled(ctx: &mut Ctx<'_, '_, Gdi>, job: &ScaledBlit<'_>) -> Result<(), End> {
    let ScaledBlit { target, area, pat, code, .. } = *job;
    for part in target.clip.intersect(area).areas() {
        let part = *part;
        if scale_copy::copy_window(ctx, job, part) {
            continue;
        }
        paint(ctx, &target.pixels, part, |px, py, old| {
            let src = scaled_pixel(job, px, py)?;
            Ok(rop3(code, pat.at(px, py), src, old))
        })?;
    }

    Ok(())
}
