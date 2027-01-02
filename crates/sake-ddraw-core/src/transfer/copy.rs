//! 面の間の写しと塗り。

use sake_num::{Absent, OrAbsent as _};
use sake_raster::geom::{Point, Size};
use sake_raster::surface::blit::{self, Means, Mirror, Transfer, Within};
use sake_raster::surface::plane::Rect;
use sake_raster::surface::tint::Key;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::band::{self, Band, pixels_of, read_origin};
use super::clip::Clip;
use super::window::{Drawing, Job, Seen, shown};
use super::{BlitAsk, Outcome};
use crate::between::{self, Fold, Refusal, Shape, Side, Way};
use crate::blt::Paint;
use crate::borrow::Surfaces;
use crate::codes::{DD_OK, E_FAIL};
use crate::creation::DDSCAPS_VIDEOMEMORY;
use crate::device7::broken;
use crate::surface::Surface;

/// 確かめた矩形と効果の転送。
#[derive(Clone, Copy)]
pub(super) struct Sent {
    pub(super) from: Rect,
    pub(super) to: Rect,
    pub(super) mirror: Mirror,
    pub(super) key: Option<u32>,
}

/// 写さない理由を答えにする。
///
/// # 契約
/// - 拒む: 実機の答えを測れない使い方は扱わない使い方
/// - 後: 実機の返すエラー @test(sake::guests ddblocks::the_default_host_matches_windows)
fn refused(refusal: Refusal) -> Result<Outcome, Halt> {
    match refusal {
        Refusal::Answer(error) => Ok(Outcome::of(error)),
        Refusal::Unmeasured(case) => Err(Halt::Refused(case.into())),
    }
}

/// 矩形の四隅が、どれも 4×4 画素のまとまりの角か。
///
/// # 契約
/// - 後: 四辺が全て 4 の倍数なら真 @test(sake::guests ddblocks::the_default_host_matches_windows)
const fn cornered(rect: Rect) -> bool {
    (rect.left | rect.top | rect.right | rect.bottom).trailing_zeros() >= 2
}

/// ビデオメモリの、画素を他の面に借りる写し (DuplicateSurface) か (実機: 転送のどちら側でも E_FAIL)。
///
/// # 契約
/// - 後: ビデオメモリの写しなら真 @test(sake::guests ddcopies::the_default_host_matches_windows)
const fn lent(surface: &Surface) -> bool {
    !surface.owns_backing && surface.is(DDSCAPS_VIDEOMEMORY)
}

/// 面 `this` の矩形 `to` を塗る。
///
/// # 契約
/// - 拒む: ビデオメモリの写しの面 (DuplicateSurface) は E_FAIL、[`between::painted`] の拒む形式のエラー
/// - 後: 塗って DD_OK @test(sake::guests ddpaint::the_default_host_matches_windows) @test(sake::guests ddmix::the_default_host_matches_windows)
pub(super) fn fill(state: &mut Surfaces<'_>, this: u32, to: Rect, value: Paint, clip: (&Clip, Option<Seen>)) -> Result<Outcome, Halt> {
    let target = state.table.surface(this)?;
    if lent(target) {
        return Ok(Outcome::of(E_FAIL));
    }
    let value = match between::painted(&Side::of(target), value.0) {
        Ok(value) => value,
        Err(refusal) => return refused(refusal),
    };
    paint(state, this, to, value, clip)
}

/// 転送先の矩形 `to` を `value` の画素に収まるビットで塗る。
///
/// # 契約
/// - 拒む: 主面で [`shown`] の拒むクリッパか、読み書きできない画素は扱わない使い方
/// - 後: 矩形のうち面とクリッパの矩形に入る画素を塗った。主面ならクリッパのウィンドウの見えるクライアントを塗った @test(sake::guests ddpaint::the_default_host_matches_windows)
/// - 順序: 帯を読んでから塗り、書き戻す
fn paint(state: &mut Surfaces<'_>, this: u32, to: Rect, value: u32, (clip, seen): (&Clip, Option<Seen>)) -> Result<Outcome, Halt> {
    if matches!(clip, Clip::Window) {
        let Some(shown) = shown(state.table, this, to, seen)? else { return Ok(Outcome::of(DD_OK)) };
        let drawing = Drawing { hwnd: shown.hwnd, face: shown.face, corner: shown.corner, part: shown.part, job: Job::Fill(value) };
        return Ok(Outcome { value: DD_OK, ask: Some(BlitAsk::Draw(Box::new(drawing))) });
    }
    let plane = state.table.surface(this)?.plane;
    let Some(area) = to.overlap(plane.bounds()) else { return Ok(Outcome::of(DD_OK)) };
    let whole = [area];
    for rect in clip.rects().absent(Absent::Unset, &whole) {
        let Some(part) = area.overlap(*rect) else { continue };
        spread(state, this, part, value)?;
    }
    Ok(Outcome { value: DD_OK, ask: Some(BlitAsk::Present(this)) })
}

/// 一度に書く塗りのバイト数 (どの画素の大きさでも割り切れる)。
const STRIP: usize = 240;

/// 面 `this` の矩形 `part` の画素を `value` にする。帯を読まず、塗りの並びを行ごとに書くので確保しない。
fn spread(state: &mut Surfaces<'_>, this: u32, part: Rect, value: u32) -> Result<(), Halt> {
    let band = Band::locate((this, state.table.surface(this)?), part)?;
    let pixel = usize::try_from(band.plane.format().bytes()).map_err(|_| broken("画素の大きさ"))?;
    let word = value.to_le_bytes();
    let texel = word.get(..pixel).ok_or(broken("画素の大きさ"))?;
    let mut strip = [0; STRIP];
    strip.chunks_exact_mut(pixel).for_each(|cell| cell.copy_from_slice(texel));
    let rows = blit::rows_of(band.plane, band.rect).ok_or(broken("確かめた塗りつぶしができない"))?;
    for y in rows.ys.clone() {
        let at = rows.start(y).and_then(|at| u32::try_from(at).ok());
        let mut from = at.and_then(|at| band.addr.checked_add(at)).ok_or(broken("帯の中の行"))?;
        let mut left = rows.length;
        while left > 0 {
            let piece = strip.get(..left.min(STRIP)).ok_or(broken("塗りの並び"))?;
            state.guest.write(Va::new(from), piece).map_err(|_| broken("面の画素へ書けない"))?;
            from = from.wrapping_add(u32::try_from(piece.len()).map_err(|_| broken("塗りの並び"))?);
            left = left.saturating_sub(piece.len());
        }
    }
    Ok(())
}

/// 画素のまとまりのバイトを、矩形 `from` から同じ大きさの矩形 `to` へ写す。
///
/// # 契約
/// - 前: 二つの面の形式は同じ。二つの矩形はまとまりの角にあり、それぞれの面の中にある
/// - 拒む: 面でない、主面、読み書きできない画素は扱わない使い方
/// - 後: まとまりのバイトを写した @test(sake::guests ddblocks::the_default_host_matches_windows)
fn units(state: &mut Surfaces<'_>, (this, source): (u32, u32), from: Rect, to: Rect) -> Result<(), Halt> {
    let origin = band::read(state, source, from)?;
    let mut target = band::read(state, this, to)?;
    blit::copy_units(&mut target.bytes, target.plane, target.rect, &origin.bytes, origin.plane, origin.rect).ok_or(broken("確かめた転送ができない"))?;
    band::write(state, &target)
}

/// オフスクリーン面からオフスクリーン面への転送。
fn copy(state: &mut Surfaces<'_>, (this, source): (u32, u32), transfer: Transfer, clip: &Clip) -> Result<(), Halt> {
    let target = state.table.surface(this)?;
    let plane = target.plane;
    let shared = pixels_of(target)? == pixels_of(state.table.surface(source)?)?;
    let within = if shared && transfer.means == Means::Processor {
        blit::within(plane.format(), transfer.from, transfer.to, transfer.key.is_none() && transfer.mirror == Mirror::default())
    } else {
        Within::default()
    };
    let transfer = Transfer { within, ..transfer };
    let Some(rows) = transfer.to.overlap(plane.bounds()) else { return Ok(()) };
    let origin = read_origin(state, source, transfer)?;
    let mut target = band::read(state, this, rows)?;
    let moved = Transfer { from: origin.band.rect, ..transfer };
    blit::stretch(&mut target.bytes, target.plane, Point { x: 0, y: rows.top }, origin.source(), moved, clip.rects()).ok_or(broken("確かめた転送ができない"))?;
    band::write(state, &target)
}

/// 同じ大きさの面の間の、クリップも拡大も無い転送。画素に番地の無い形式はまとまりのバイトを写し、矩形はまとまりの角に揃える。
pub(super) fn load(state: &mut Surfaces<'_>, ends: (u32, u32), (from, to): (Rect, Rect)) -> Result<(), Halt> {
    if !state.table.surface(ends.0)?.plane.format().is_flat() {
        return units(state, ends, from, to);
    }
    copy(state, ends, Transfer::plain(from, to), &Clip::Free)
}

/// 主面への転送: 転送元の矩形を、付けたクリッパのウィンドウへ写す。
fn to_primary(state: &mut Surfaces<'_>, (this, source): (u32, u32), transfer: Transfer, seen: Option<Seen>) -> Result<Outcome, Halt> {
    let Some(shown) = shown(state.table, this, transfer.to, seen)? else { return Ok(Outcome::of(DD_OK)) };
    let origin = read_origin(state, source, transfer)?;
    let transfer = Transfer { from: origin.band.rect, ..transfer };
    let job = Job::Copy { bytes: origin.band.bytes, plane: origin.band.plane, lead: origin.lead, transfer };
    let drawing = Drawing { hwnd: shown.hwnd, face: shown.face, corner: shown.corner, part: shown.part, job };
    Ok(Outcome { value: DD_OK, ask: Some(BlitAsk::Draw(Box::new(drawing))) })
}

/// 面 `source` から面 `this` へ、[`between::way`] の決めた写し方で写す。
///
/// # 契約
/// - 前: 転送元の矩形は面の中にあり、転送先の矩形は空でない
/// - 拒む: [`between::way`] の拒むエラーと使い方、ビデオメモリの写しの面 (DuplicateSurface) は E_FAIL
/// - 後: 主面ならクリッパのウィンドウへ、ほかなら面へ写して DD_OK @test(sake::guests ddcross::the_default_host_matches_windows) @test(sake::guests ddblocks::the_default_host_matches_windows)
pub(super) fn hand_over(state: &mut Surfaces<'_>, (this, source): (u32, u32), sent: Sent, (clip, seen): (&Clip, Option<Seen>)) -> Result<Outcome, Halt> {
    let Sent { from, to, mirror, key } = sent;
    let (target, origin) = (state.table.surface(this)?, state.table.surface(source)?);
    let (onto, side) = (Side::of(target), Side::of(origin));
    let (Size { width, height }, Size { width: wide, height: high }) = (from.size(), to.size());
    let fold = if this != source || from.overlap(to).is_none() || high <= height {
        Fold::Apart
    } else if height > 1 && (wide == width || (wide > width && width > 1)) {
        Fold::Over
    } else {
        Fold::Other
    };
    let shape = Shape {
        level: from.size() == to.size(),
        whole: from == origin.plane.bounds(),
        aligned: cornered(from) && cornered(to),
        keyed: key.is_some(),
        mirrored: mirror != Mirror::default(),
        fold,
    };
    let window = matches!(clip, Clip::Window);
    let way = match if window { between::window(&side, shape) } else { between::way(&onto, &side, shape) } {
        Ok(way) => way,
        Err(refusal) => return refused(refusal),
    };
    if lent(target) || lent(origin) {
        return Ok(Outcome::of(E_FAIL));
    }
    let plain = Transfer::plain(from, to);
    let transfer = match way {
        Way::Units => {
            units(state, (this, source), from, to)?;
            return Ok(Outcome { value: DD_OK, ask: Some(BlitAsk::Present(this)) });
        }
        Way::Pixels => Transfer { key: key.map(|low| Key::Whole(side.format.keyed(low))), mirror, ..plain },
        Way::Device { means, tint } => {
            let key = match key {
                Some(low) => Some(Key::device(side.format, onto.format, low).ok_or(broken("表示装置の読まない形式のキー"))?),
                None => None,
            };
            Transfer { key, means, tint, ..plain }
        }
        Way::Window { tint, mirrors } => Transfer { mirror: if mirrors { mirror } else { Mirror::default() }, means: Means::Window, tint, ..plain },
        Way::Nothing => return Ok(Outcome::of(DD_OK)),
    };
    if window {
        return to_primary(state, (this, source), transfer, seen);
    }
    copy(state, (this, source), transfer, clip)?;
    Ok(Outcome { value: DD_OK, ask: Some(BlitAsk::Present(this)) })
}
