//! 転送: Blt・BltFast と塗りつぶし、主面への転送。旗と DDBLTFX から仕事を決める [`plan`] は純粋で、面とメモリは [`blt`] が扱う。

use kome::ProcessId;

use super::api::*;
use super::between::{self, Fold, Refusal, Shape, Side, Way};
use super::blit::{self, Means, Mirror, Source, Transfer, Within};
use super::plane::{Format, Plane, Rect};
use super::desc::{BltFx, Layout};
use super::tint::Key;
use super::surface::{DDERR_INVALIDOBJECT, E_FAIL, pixels_of};
use super::{Clipper, DDSCAPS_PRIMARYSURFACE, DDSCAPS_VIDEOMEMORY, DDSCAPS_ZBUFFER, Kind, Surface};
use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::DdrawCase;
use crate::win::ctx::Ctx;
use crate::win::ddraw::Ddraw;
use crate::win::geom::Point;
use crate::win::user32::Hwnd;
use crate::win::{Env, Reply, state};

/// 実機がどの組でも DDERR_INVALIDPARAMS で断る旗 (ddflags.golden)。
const REFUSED: u32 = 0x2000_0000;
const DDBLT_DDROPS: u32 = 0x1000;
const DDBLT_ROP: u32 = 0x2_0000;
const DDBLT_ROTATIONANGLE: u32 = 0x4_0000;
const DDBLT_DEPTHFILL: u32 = 0x200_0000;
const DDBLTFX_ARITHSTRETCHY: u32 = 0x1;
const DDBLTFX_ROTATE180: u32 = 0x10;
const DDBLTFX_ROTATE270: u32 = 0x20;
const DDBLTFX_ROTATE90: u32 = 0x40;
const DDBLTFAST_DONOTWAIT: u32 = 0x20;
const DDERR_NODDROPSHW: u32 = 0x8876_0240;
const DDERR_EXCEPTION: u32 = 0x8876_0037;
const DDERR_NOROTATIONHW: u32 = 0x8876_0122;
const DDERR_NOSTRETCHHW: u32 = 0x8876_0136;
const DDERR_NORASTEROPHW: u32 = 0x8876_0118;

/// 面の矩形の行の帯をゲストのメモリから読む: 帯の先頭の番地、帯の並び、帯の中の矩形、内容。
pub(super) struct Band {
    addr: u32,
    pub(super) plane: Plane,
    pub(super) rect: Rect,
    pub(super) bytes: Vec<u8>,
}

/// # 契約
/// - 拒む: 主面、面の外の行、読めない画素なら `End`
/// - 後: 矩形の行の帯の番地・並び・帯の中へ動かした矩形と、その画素のバイト列
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
pub(super) fn read_band(process: ProcessId, env: &mut Env<'_>, api: &'static str, surface: &Surface, rect: Rect) -> Result<Band, End> {
    let pixels = pixels_of(surface, api)?;
    let top = u32::try_from(rect.top).map_err(|_| state("帯の上"))?;
    let bottom = u32::try_from(rect.bottom).map_err(|_| state("帯の下"))?;
    let (offset, plane) = surface.plane.band(top, bottom).ok_or(state("面の外の帯"))?;
    let addr = pixels.checked_add(offset).ok_or(state("帯の番地"))?;
    let mut bytes = vec![0u8; host_len(plane.bytes())];
    if abi::read_into(process, env, Va::new(addr), &mut bytes).or_fault()?.is_err() {
        return Err(state("面の画素を読めない"));
    }
    let shift = rect.top.checked_neg().ok_or(state("帯の上"))?;
    Ok(Band { addr, plane, rect: rect.moved(0, shift).ok_or(state("帯の中の矩形"))?, bytes })
}

/// 面 `id` の矩形の行の帯を読む ([`read_band`] を自分の状態とゲストのメモリを同時に借りて呼ぶ)。
///
/// # 契約
/// - 拒む: 面でない、主面、面の外の行、読めない画素なら `End`
/// - 後: [`read_band`] と同じ帯
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, Rect) -> Result<Band, End>)]
pub(super) fn read_surface_band(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, id: u32, rect: Rect) -> Result<Band, End> {
    let (ddraw, core, env) = ctx.parts();
    read_band(core.process, env, api, surface(ddraw, api, id)?, rect)
}

/// # 契約
/// - 拒む: 書けない画素なら `End`
/// - 後: 帯のバイト列をその番地へ書いた
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
pub(super) fn write_band(ctx: &mut Ctx<'_, '_, Ddraw>, band: &Band) -> Result<(), End> {
    if abi::write_bytes(ctx.core().process, ctx.env(), Va::new(band.addr), &band.bytes).or_fault()?.is_err() {
        return Err(state("面の画素へ書けない"));
    }
    Ok(())
}

/// 転送元の矩形の帯と、そのすぐ前の 3 バイト。
struct Origin {
    band: Band,
    lead: [u8; 3],
}

impl Origin {
    /// 転送に渡す形。
    ///
    /// # 契約
    /// - 後: 帯のバイト列と並びと、その前の 3 バイト
    fn source(&self) -> Source<'_> {
        Source { bytes: &self.band.bytes, plane: self.band.plane, lead: self.lead }
    }
}

/// 転送元の面 `id` の、転送の読む画素を読む。
///
/// # 契約
/// - 拒む: 面でない、主面、面の外の行、読めない画素なら `End`
/// - 後: 転送元の矩形の行の帯。転送先の左に余分に書く転送で前に行があれば、その終わりの 3 バイトも読み、無ければ 0
///   (実機: 面の前のバイトは実行ごとに違う — kikizake dd8 の overlap8front)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, Transfer) -> Result<Origin, End>)]
fn read_origin(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, id: u32, transfer: Transfer) -> Result<Origin, End> {
    let band = read_surface_band(ctx, api, id, transfer.from)?;
    let mut lead = [0u8; 3];
    if transfer.within.extra > 0 && transfer.from.top > 0 {
        let at = band.addr.checked_sub(3).ok_or(state("帯の前の番地"))?;
        lead.copy_from_slice(&read_in(ctx, api, at, 3)?);
    }
    Ok(Origin { band, lead })
}

/// 転送に使えない面か: Lock しているか、DC を開いている (実機: 転送元でも転送先でも DDERR_SURFACEBUSY — dddc.golden の dc-blt、kikizake ddlock の lockedblt)。
///
/// # 契約
/// - 後: Lock か DC が残っていれば真 @test(sake::guests dddc::the_default_host_matches_windows)
///
/// 篩型で絞らない: 状態を見るだけ
#[flux_rs::spec(fn(&Surface) -> bool)]
const fn busy(surface: &Surface) -> bool {
    !surface.locks.is_empty() || surface.dc.is_some()
}

/// 転送先に付けたクリッパの矩形。
enum Clip {
    /// クリッパが無い。
    Free,
    /// 主面。クリッパのウィンドウで切るので、画面の外へ出る矩形も受ける (guest/ddclipfree.golden の beyond・outside)。
    Window,
    /// リストを決めていないクリッパ。
    Unlisted,
    /// リストの矩形。
    Listed(Vec<Rect>),
}

impl Clip {
    /// 転送先の矩形の指定 `wanted` (無ければ `bounds` の全体)。
    ///
    /// # 契約
    /// - 拒む: 空の矩形か、主面でもリストのある面でもないのに面の外へ出る矩形なら `None`
    /// - 後: 転送先の矩形。リストがあるか主面なら面の外へ出てもよい (実機: kikizake ddclip の outside)
    fn target(&self, plane: Plane, wanted: Option<Rect>) -> Option<Rect> {
        let to = wanted.unwrap_or(plane.bounds());
        let fits = match self {
            Clip::Listed(_) | Clip::Window => !to.is_empty(),
            Clip::Free | Clip::Unlisted => plane.contains(to),
        };
        fits.then_some(to)
    }

    /// 写してよい矩形の列。
    ///
    /// # 契約
    /// - 拒む: リストが無ければ `None` (面の全体に写してよい)
    /// - 後: リストの矩形
    ///
    /// 篩型で絞らない: 矩形はどの値でも (借りて返すだけ)
    #[flux_rs::spec(fn(&Self) -> Option<&[Rect]>)]
    fn rects(&self) -> Option<&[Rect]> {
        match self {
            Clip::Free | Clip::Window | Clip::Unlisted => None,
            Clip::Listed(rects) => Some(rects),
        }
    }
}

/// 面 `this` に付けたクリッパの矩形。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 主面なら [`Clip::Window`]、ほかはクリッパの有無と決めたリスト
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ddraw, &str, u32) -> Result<Clip, End>)]
fn clip_of(ddraw: &Ddraw, api: &'static str, this: u32) -> Result<Clip, End> {
    let surface = surface(ddraw, api, this)?;
    if surface.is(DDSCAPS_PRIMARYSURFACE) && surface.backing.is_none() {
        return Ok(Clip::Window);
    }
    let Some(clipper) = surface.clipper else { return Ok(Clip::Free) };
    let Kind::Clipper(Clipper { hwnd: _, owner: _, list }) = kind(ddraw, api, clipper)? else { return Err(state("面のクリッパが無い")) };
    Ok(list.as_ref().map_or(Clip::Unlisted, |list| Clip::Listed(list.rects.clone())))
}

/// 何かを塗る転送の塗る値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Paint(pub(super) u32);

/// Blt の旗と DDBLTFX の求める仕事。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Work {
    /// 転送元を写す。
    Copy {
        /// 鏡映。
        mirror: Mirror,
        /// 透かす転送元の色 (渡されたままの値)。
        key: Option<u32>,
    },
    /// 転送先を一つの値で塗る。
    Paint(Paint),
    /// 転送元の無い鏡映。転送先の矩形を確かめた後で DDERR_EXCEPTION になる。
    MirrorOfNothing,
}

/// 転送元の面のうち、[`plan`] の見るところ: SetColorKey で決めたキー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct From(pub(super) Option<u32>);

/// 転送先の面のうち、[`plan`] の見るところ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Onto {
    /// 深度の面か。
    pub(super) depth: bool,
    /// 画素の形式。
    pub(super) format: Format,
}

/// DDBLTFX を要る旗か。
///
/// # 契約
/// - 後: DDBLT_KEYSRC・DDBLT_KEYDEST・DDBLT_WAIT と、意味の無い旗のほかがあれば真 @test(sake::guests ddmix::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
#[flux_rs::spec(fn(u32) -> bool)]
pub(super) const fn needs_fx(flags: u32) -> bool {
    flags & (DDBLT_COLORFILL | DDBLT_DDFX | DDBLT_DDROPS | DDBLT_KEYDESTOVERRIDE | DDBLT_KEYSRCOVERRIDE | DDBLT_ROP | DDBLT_ROTATIONANGLE | DDBLT_DEPTHFILL) != 0
}

/// Blt の旗と DDBLTFX と、転送先と転送元 (あれば) から、する仕事を決める。
///
/// 誤りの順は Windows 実機のもの (guest/ddmix.golden・guest/ddflags.golden)。
///
/// # 契約
/// - 前: `fx` は [`needs_fx`] の旗があれば渡された DDBLTFX
/// - 拒む: 上から順に: 宛先のキーの差し替えは DDERR_NOCOLORKEYHW。DDBLT_KEYSRC は、転送元が無ければ DDERR_INVALIDOBJECT、キーが無いか、キーの差し替えと一緒なら DDERR_INVALIDPARAMS。
///   DDBLT_KEYDEST は DDERR_INVALIDPARAMS。塗り・DDFX・DDROPS・角度・ROP の二つ以上の組は、塗りが無ければ DDERR_INVALIDPARAMS。
///   転送元のある塗りと、面の種類に合わない塗りは DDERR_INVALIDPARAMS。扱わない効果 (Y の伸縮の算法・回転・DDROPS・ROP) はそれぞれの「装置に無い」誤り。
///   転送元も塗る値も無ければ DDERR_INVALIDPARAMS
/// - 後: 写しか、塗る値か、転送元の無い鏡映 @kani(ddraw_blt_plan) @test(sake::guests ddmix::the_default_host_matches_windows) @test(sake::guests ddflags::the_default_host_matches_windows) @test(sake::guests ddpaint::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗と語はどの値でも (ビットを見るだけ)
#[flux_rs::spec(fn(u32, &BltFx, Onto, Option<From>) -> Result<Work, u32>)]
pub(super) fn plan(flags: u32, fx: &BltFx, onto: Onto, from: Option<From>) -> Result<Work, u32> {
    if flags & DDBLT_KEYDESTOVERRIDE != 0 {
        return Err(DDERR_NOCOLORKEYHW);
    }
    let kept = match (flags & DDBLT_KEYSRC != 0, from) {
        (true, None) => return Err(DDERR_INVALIDOBJECT),
        // 実機: キーの差し替えと一緒なら、決めたキーがあっても断る。
        (true, Some(_)) if flags & DDBLT_KEYSRCOVERRIDE != 0 => return Err(DDERR_INVALIDPARAMS),
        (true, Some(from)) => Some(from.0.ok_or(DDERR_INVALIDPARAMS)?),
        (false, _) => None,
    };
    if flags & DDBLT_KEYDEST != 0 {
        return Err(DDERR_INVALIDPARAMS);
    }
    let fills = flags & (DDBLT_COLORFILL | DDBLT_DEPTHFILL);
    let shapes = flags & (DDBLT_DDFX | DDBLT_DDROPS | DDBLT_ROTATIONANGLE);
    if flags & DDBLT_ROP != 0 && fills | shapes != 0 {
        return Err(DDERR_INVALIDPARAMS);
    }
    if fills != 0 {
        let wanted = if onto.depth { fills == DDBLT_DEPTHFILL } else { fills & DDBLT_COLORFILL != 0 };
        return if wanted && from.is_none() { Ok(Work::Paint(Paint(fx.fill_color))) } else { Err(DDERR_INVALIDPARAMS) };
    }
    if shapes.count_ones() > 1 {
        return Err(DDERR_INVALIDPARAMS);
    }
    let mirror = match shapes {
        DDBLT_DDROPS => return Err(DDERR_NODDROPSHW),
        DDBLT_ROTATIONANGLE => return Err(DDERR_NOROTATIONHW),
        DDBLT_DDFX => mirrored(fx.effects)?,
        _ => Mirror::default(),
    };
    if flags & DDBLT_ROP != 0
        && let Some(paint) = raster_operation(fx.rop(), onto.format)?
    {
        return Ok(Work::Paint(paint));
    }
    if from.is_none() {
        return if mirror == Mirror::default() { Err(DDERR_INVALIDPARAMS) } else { Ok(Work::MirrorOfNothing) };
    }
    let key = if flags & DDBLT_KEYSRCOVERRIDE != 0 { Some(fx.src_key.low) } else { kept };
    Ok(Work::Copy { mirror, key })
}

/// DDBLTFX の効果の旗 `effects` の鏡映。
///
/// # 契約
/// - 拒む: DDBLTFX_ARITHSTRETCHY は DDERR_NOSTRETCHHW、次に直角の回転は DDERR_NOROTATIONHW
/// - 後: 左右と上下の鏡映。ほかの旗は見ない @kani(ddraw_blt_plan) @test(sake::guests ddflags::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
#[flux_rs::spec(fn(u32) -> Result<Mirror, u32>)]
const fn mirrored(effects: u32) -> Result<Mirror, u32> {
    if effects & DDBLTFX_ARITHSTRETCHY != 0 {
        return Err(DDERR_NOSTRETCHHW);
    }
    if effects & (DDBLTFX_ROTATE180 | DDBLTFX_ROTATE270 | DDBLTFX_ROTATE90) != 0 {
        return Err(DDERR_NOROTATIONHW);
    }
    Ok(Mirror { across: effects & DDBLTFX_MIRRORLEFTRIGHT != 0, down: effects & DDBLTFX_MIRRORUPDOWN != 0 })
}

/// ラスター演算 `rop` が転送先を塗る値。
///
/// # 契約
/// - 拒む: SRCCOPY・BLACKNESS・WHITENESS と 0 のほかは DDERR_NORASTEROPHW
/// - 後: SRCCOPY は `None` (写し)。BLACKNESS は 0、WHITENESS は色のビットを全て、0 は全てのビットを立てた値 @kani(ddraw_blt_plan) @test(sake::guests ddpaint::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (照らすだけ)
#[flux_rs::spec(fn(u32, Format) -> Result<Option<Paint>, u32>)]
const fn raster_operation(rop: u32, format: Format) -> Result<Option<Paint>, u32> {
    const SRCCOPY: u32 = 0x00CC_0020;
    const BLACKNESS: u32 = 0x0000_0042;
    const WHITENESS: u32 = 0x00FF_0062;
    match rop {
        SRCCOPY => Ok(None),
        BLACKNESS => Ok(Some(Paint(0))),
        // 実機: 32 ビットの形式は、上の 8 ビットにアルファや深度があっても、下の 24 ビットだけを塗る。
        WHITENESS if format.bytes() == 4 => Ok(Some(Paint(0x00FF_FFFF))),
        WHITENESS | 0 => Ok(Some(Paint(u32::MAX))),
        _ => Err(DDERR_NORASTEROPHW),
    }
}

/// Blt の旗を見る前の DDBLTFX の誤りを確かめ、DDBLTFX を読む。
///
/// # 契約
/// - 拒む: 読めない番地なら `End`。[`REFUSED`] の旗、NULL でない違う大きさの DDBLTFX、DDBLTFX の要る旗 ([`needs_fx`]) に NULL は DDERR_INVALIDPARAMS
/// - 後: 番地の DDBLTFX。NULL なら全ての欄が 0 @test(sake::guests ddmix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, u32) -> Result<Result<BltFx, u32>, End>)]
fn read_fx(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, flags: u32, fx: u32) -> Result<Result<BltFx, u32>, End> {
    if flags & REFUSED != 0 {
        return Ok(Err(DDERR_INVALIDPARAMS));
    }
    if fx == 0 {
        return Ok(if needs_fx(flags) { Err(DDERR_INVALIDPARAMS) } else { Ok(BltFx::default()) });
    }
    if read_word(ctx, api, fx)? != FX_LEN {
        return Ok(Err(DDERR_INVALIDPARAMS));
    }
    Ok(Ok(BltFx::read(&read_in(ctx, api, fx, FX_LEN)?)?))
}

/// # 契約
/// - 拒む: 面でないハンドル、読めない引数、`to_primary` の拒む主面への転送なら `End`。
///   ほかは次の順に最初に当たるエラー: `read_fx` の誤り、Lock か DC の残る面は DDERR_SURFACEBUSY、[`plan`] の誤り、リストの無いクリッパは DDERR_NOCLIPLIST、
///   転送先の空か面の外の矩形は DDERR_INVALIDRECT、転送元の無い鏡映は DDERR_EXCEPTION、転送元の空か面の外の矩形は DDERR_INVALIDRECT、
///   ほかは [`hand_over`] の答え
/// - 後: Lock も DC も残らない面なら、断るときも転送先の一意さの数を一つ増やす @test(sake::guests ddunique::the_default_host_matches_windows)。主面ならクリッパのウィンドウへ、オフスクリーンなら面へ、転送元の矩形を [`blit::stretch`] の規則で写すか、値で塗って DD_OK @test(sake::guests ddmix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読むために借りるか、書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn blt(ctx: &mut Ctx<'_, '_, Ddraw>, (this, dest, source, from, flags, fx): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::Blt";
    surface(ctx.dll(), API, this)?;
    let fx = match read_fx(ctx, API, flags, fx)? {
        Ok(fx) => fx,
        Err(error) => return Ok(Reply::Return(error)),
    };
    let (to, from) = (read_rect(ctx, API, dest)?, read_rect(ctx, API, from)?);
    let target = surface(ctx.dll(), API, this)?;
    let origin = if source == 0 { None } else { Some(surface(ctx.dll(), API, source)?) };
    if busy(target) || origin.is_some_and(busy) {
        return Ok(Reply::Return(DDERR_SURFACEBUSY));
    }
    // 実機: 断る転送でも、使える面なら中身の変わった印が残る (guest/ddunique.golden の blt none・blt empty)。
    surface_mut(ctx.dll_mut(), API, this)?.rewritten();
    let target = surface(ctx.dll(), API, this)?;
    let origin = if source == 0 { None } else { Some(surface(ctx.dll(), API, source)?) };
    let onto = Onto { depth: target.is(DDSCAPS_ZBUFFER), format: target.format() };
    let work = match plan(flags, &fx, onto, origin.map(|origin| From(origin.key))) {
        Ok(work) => work,
        Err(error) => return Ok(Reply::Return(error)),
    };
    let clip = clip_of(ctx.dll(), API, this)?;
    if matches!(clip, Clip::Unlisted) {
        return Ok(Reply::Return(DDERR_NOCLIPLIST));
    }
    let Some(to) = clip.target(target.plane, to) else { return Ok(Reply::Return(DDERR_INVALIDRECT)) };
    let Some(origin) = origin else {
        let value = match work {
            Work::Paint(value) => value,
            Work::MirrorOfNothing => return Ok(Reply::Return(DDERR_EXCEPTION)),
            Work::Copy { .. } => return Err(state("転送元の無い写し")),
        };
        return fill(ctx, this, to, value, &clip);
    };
    let from = from.unwrap_or(origin.plane.bounds());
    if !origin.plane.contains(from) {
        return Ok(Reply::Return(DDERR_INVALIDRECT));
    }
    match work {
        Work::Copy { mirror, key } => hand_over(ctx, API, (this, source), Sent { from, to, mirror, key }, &clip),
        // 転送元を見ないラスター演算。転送元の矩形は確かめる。
        Work::Paint(value) => fill(ctx, this, to, value, &clip),
        Work::MirrorOfNothing => Err(state("転送元のある、転送元の無い鏡映")),
    }
}

/// 面 `this` の矩形 `to` を塗る。
///
/// # 契約
/// - 拒む: ビデオメモリの写しの面 (DuplicateSurface) は E_FAIL、[`between::painted`] の拒む形式のエラー、`paint` の拒むものなら `End`
/// - 後: `paint` で塗って DD_OK @test(sake::guests ddpaint::the_default_host_matches_windows) @test(sake::guests ddmix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `paint` に従う
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, u32, Rect, Paint, &Clip) -> Result<Reply, End>)]
fn fill(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32, to: Rect, value: Paint, clip: &Clip) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::Blt";
    let target = surface(ctx.dll(), API, this)?;
    if lent(target) {
        return Ok(Reply::Return(E_FAIL));
    }
    let value = match between::painted(&Side::of(target), value.0) {
        Ok(value) => Paint(value),
        Err(refusal) => return refused(API, refusal),
    };
    paint(ctx, this, to, value, clip)?;
    Ok(Reply::Return(DD_OK))
}

/// 確かめた矩形と効果の転送。
#[derive(Clone, Copy)]
struct Sent {
    from: Rect,
    to: Rect,
    mirror: Mirror,
    key: Option<u32>,
}

/// 写さない理由を API の答えにする。
///
/// # 契約
/// - 拒む: 実機の答えを測れない使い方は `End`
/// - 後: 実機の返すエラー @test(sake::guests ddblocks::the_default_host_matches_windows)
///
/// 篩型で絞らない: 理由はどれでも (写すだけ)
#[flux_rs::spec(fn(&str, Refusal) -> Result<Reply, End>)]
fn refused(api: &'static str, refusal: Refusal) -> Result<Reply, End> {
    match refusal {
        Refusal::Answer(error) => Ok(Reply::Return(error)),
        Refusal::Unmeasured(case) => Err(unsupported(api, case)),
    }
}

/// 面 `source` から面 `this` へ、[`between::way`] の決めた写し方で写す。
///
/// # 契約
/// - 前: 転送元の矩形は面の中にあり、転送先の矩形は空でない
/// - 拒む: [`between::way`] の拒むエラーと使い方、ビデオメモリの写しの面 (DuplicateSurface) は E_FAIL、`copy` と `to_primary` の拒むものなら `End`
/// - 後: Lock も DC も残らない面なら、断るときも転送先の一意さの数を一つ増やす @test(sake::guests ddunique::the_default_host_matches_windows)。主面ならクリッパのウィンドウへ、ほかなら面へ写して DD_OK @test(sake::guests ddcross::the_default_host_matches_windows) @test(sake::guests ddblocks::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 帯を読むために借りるか、書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, (u32, u32), Sent, &Clip) -> Result<Reply, End>)]
fn hand_over(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, (this, source): (u32, u32), sent: Sent, clip: &Clip) -> Result<Reply, End> {
    let Sent { from, to, mirror, key } = sent;
    let (target, origin) = (surface(ctx.dll(), api, this)?, surface(ctx.dll(), api, source)?);
    let (onto, side) = (Side::of(target), Side::of(origin));
    let ((width, height), (wide, high)) = (from.size(), to.size());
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
        Err(refusal) => return refused(api, refusal),
    };
    if lent(target) || lent(origin) {
        return Ok(Reply::Return(E_FAIL));
    }
    let plain = Transfer::plain(from, to);
    let transfer = match way {
        Way::Units => {
            units(ctx, api, (this, source), from, to)?;
            return Ok(Reply::Return(DD_OK));
        }
        Way::Pixels => Transfer { key: key.map(|low| Key::Whole(side.format.keyed(low))), mirror, ..plain },
        Way::Device { means, tint } => {
            let key = match key {
                Some(low) => Some(Key::device(side.format, onto.format, low).ok_or(state("表示装置の読まない形式のキー"))?),
                None => None,
            };
            Transfer { key, means, tint, ..plain }
        }
        Way::Window { tint, mirrors } => Transfer { mirror: if mirrors { mirror } else { Mirror::default() }, means: Means::Window, tint, ..plain },
        Way::Nothing => return Ok(Reply::Return(DD_OK)),
    };
    if window {
        to_primary(ctx, this, source, transfer)?;
    } else {
        copy(ctx, api, this, source, transfer, clip)?;
    }
    Ok(Reply::Return(DD_OK))
}

/// 矩形の四隅が、どれも 4×4 画素のまとまりの角か。
///
/// # 契約
/// - 後: 四辺が全て 4 の倍数なら真 @test(sake::guests ddblocks::the_default_host_matches_windows)
///
/// 篩型で絞らない: 座標はどの値でも (ビットを見るだけ)
#[flux_rs::spec(fn(Rect) -> bool)]
const fn cornered(rect: Rect) -> bool {
    (rect.left | rect.top | rect.right | rect.bottom).trailing_zeros() >= 2
}

/// 画素のまとまりのバイトを、矩形 `from` から同じ大きさの矩形 `to` へ写す。
///
/// # 契約
/// - 前: 二つの面の形式は同じ。二つの矩形はまとまりの角にあり、それぞれの面の中にある
/// - 拒む: 面でない、主面、読み書きできない画素なら `End`
/// - 後: まとまりのバイトを写した @test(sake::guests ddblocks::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 帯を読むために借りるか、書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, (u32, u32), Rect, Rect) -> Result<(), End>)]
fn units(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, (this, source): (u32, u32), from: Rect, to: Rect) -> Result<(), End> {
    let origin = read_surface_band(ctx, api, source, from)?;
    let mut target = read_surface_band(ctx, api, this, to)?;
    blit::copy_units(&mut target.bytes, target.plane, target.rect, &origin.bytes, origin.plane, origin.rect).ok_or(state("確かめた転送ができない"))?;
    write_band(ctx, &target)
}

/// ビデオメモリの、画素を他の面に借りる写し (DuplicateSurface) か (実機: 転送のどちら側でも E_FAIL)。
///
/// # 契約
/// - 後: ビデオメモリの写しなら真 @test(sake::guests ddcopies::the_default_host_matches_windows)
///
/// 篩型で絞らない: 状態を見るだけ
#[flux_rs::spec(fn(&Surface) -> bool)]
const fn lent(surface: &Surface) -> bool {
    !surface.owns_backing && surface.is(DDSCAPS_VIDEOMEMORY)
}

/// オフスクリーン面からオフスクリーン面への転送。
///
/// # 契約
/// - 前: 転送元の矩形は面の中にあり、転送先の矩形は空でない。変換が無ければ、二つの面の一画素のバイト数は同じ
/// - 拒む: 面でない、主面、読み書きできない画素なら `End`
/// - 後: 転送先の帯を読み、転送元の帯を [`blit::stretch`] の規則で写して書き戻した。CPU の、同じ画素のメモリの間なら [`blit::within`] の違いを付ける
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 帯を読むために借りるか、書く途中で止まる
/// - 順序: 両方の帯を読んでから写し、最後に書き戻す
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, u32, Transfer, &Clip) -> Result<(), End>)]
fn copy(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, source: u32, transfer: Transfer, clip: &Clip) -> Result<(), End> {
    let target = surface(ctx.dll(), api, this)?;
    let plane = target.plane;
    let shared = pixels_of(target, api)? == pixels_of(surface(ctx.dll(), api, source)?, api)?;
    let within = if shared && transfer.means == Means::Processor {
        blit::within(plane.format(), transfer.from, transfer.to, transfer.key.is_none() && transfer.mirror == Mirror::default())
    } else {
        Within::default()
    };
    let transfer = Transfer { within, ..transfer };
    let Some(rows) = transfer.to.overlap(plane.bounds()) else { return Ok(()) };
    let origin = read_origin(ctx, api, source, transfer)?;
    let mut target = read_surface_band(ctx, api, this, rows)?;
    let moved = Transfer { from: origin.band.rect, ..transfer };
    blit::stretch(&mut target.bytes, target.plane, Point { x: 0, y: rows.top }, origin.source(), moved, clip.rects()).ok_or(state("確かめた転送ができない"))?;
    write_band(ctx, &target)
}

/// 同じ大きさの面の間の、クリップも拡大も無い転送 (IDirect3DDevice7::Load)。
///
/// # 契約
/// - 前: 二つの矩形は同じ大きさで、それぞれの面の中にある。二つの面の形式は同じ
/// - 拒む: 面でない、主面、読み書きできない画素なら `End`
/// - 後: 矩形の画素を写した。クリッパを見ない
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `copy` に従う
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, u32, Rect, Rect) -> Result<(), End>)]
pub(super) fn load(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, source: u32, from: Rect, to: Rect) -> Result<(), End> {
    copy(ctx, api, this, source, Transfer::plain(from, to), &Clip::Free)
}

/// 主面への転送: 転送元の矩形を、付けたクリッパのウィンドウへ写す。
///
/// # 契約
/// - 拒む: [`shown`] の拒むクリッパか、読めない転送元なら `End`
/// - 後: ウィンドウの見えるクライアントに重なる部分へ、転送先の大きさに写した。キーの画素は元の色を保つ
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 転送元を読むために借りるか、ウィンドウを書き換えられる形で借りた後で止まる
/// - 順序: 見える部分があるときだけ転送元を読み、それからウィンドウへ書く
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, u32, u32, Transfer) -> Result<(), End>)]
fn to_primary(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32, source: u32, transfer: Transfer) -> Result<(), End> {
    let Some(shown) = shown(ctx, this, transfer.to)? else { return Ok(()) };
    let origin = read_origin(ctx, "IDirectDrawSurface7::Blt", source, transfer)?;
    let moved = Transfer { from: origin.band.rect, ..transfer };
    // 転送先の矩形は画面よりどれだけ大きくてもよいので、クライアントに重なる画素だけを計算する。
    to_window(ctx, shown, |pixels| blit::stretch(pixels, shown.face, shown.corner, origin.source(), moved, None))
}

/// 主面への書き込みが届く、見えているウィンドウの部分。
#[derive(Clone, Copy)]
struct Shown {
    hwnd: Hwnd,
    /// ウィンドウの面の並び (青・緑・赤・0)。
    face: Plane,
    /// クライアントの左上の画面の位置。
    corner: Point<i32>,
    /// 書いてよい矩形。左上はクライアントの左上から数える。
    part: Rect,
}

/// 主面 `this` に付けたクリッパのウィンドウのうち、画面の矩形 `to` に重なる見える部分。
///
/// # 契約
/// - 拒む: クリッパの無い主面、ウィンドウを決めていないか壊したウィンドウのクリッパなら `End`。ウィンドウが見えないか重ならなければ `None`
/// - 後: 重なるクライアントの部分
///
/// 篩型で絞らない: 番地や語はどの値でも (ウィンドウの位置を調べるだけ)
#[flux_rs::spec(fn(&Ctx<Ddraw>, u32, Rect) -> Result<Option<Shown>, End>)]
fn shown(ctx: &Ctx<'_, '_, Ddraw>, this: u32, to: Rect) -> Result<Option<Shown>, End> {
    const API: &str = "IDirectDrawSurface7::Blt";
    let clipper = surface(ctx.dll(), API, this)?.clipper.ok_or(unsupported(API, DdrawCase::PrimaryWithoutClipper))?;
    let Kind::Clipper(Clipper { hwnd, owner: _, list: _ }) = kind(ctx.dll(), API, clipper)? else { return Err(state("主面のクリッパが無い")) };
    let hwnd = hwnd.ok_or(unsupported(API, DdrawCase::ClipperWithoutWindowToPrimary))?;
    let window = super::needs::window_of(ctx, hwnd).ok_or(unsupported(API, DdrawCase::ClipperDestroyedWindowToPrimary))?;
    if !window.visible {
        return Ok(None);
    }
    let client = window.client;
    let layout = window.layout().ok_or(state("ウィンドウの面の大きさ"))?;
    let Some(part) = to.overlap(client) else { return Ok(None) };
    let face = Plane::packed(layout.width(), layout.height(), Format::Rgb32).ok_or(state("ウィンドウの面の大きさ"))?;
    let part = part.moved(client.left.checked_neg().ok_or(state("クライアントの左"))?, client.top.checked_neg().ok_or(state("クライアントの上"))?).ok_or(state("クライアントの中の矩形"))?;
    Ok(Some(Shown { hwnd, face, corner: Point { x: client.left, y: client.top }, part }))
}

/// ウィンドウの部分 `shown` を `write` で書き換え、ホストへ見せる。`write` は、面の画素を受け取る。
///
/// # 契約
/// - 拒む: `write` が `None` なら `End` (内部の不変条件の違反)
/// - 後: クライアントを書き換えて部分の 4 バイト目を 0 にし、描いた印を付けホストへ見せた
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ウィンドウを書き換えられる形で借りた後で止まる
/// - 順序: ウィンドウの面へ書き、描いた印を付けてからホストへ見せる
///
/// 篩型で絞らない: 番地や語はどの値でも (ウィンドウの面を書き換えるだけ)
#[flux_rs::spec(fn<F>(&mut Ctx<Ddraw>, Shown, F) -> Result<(), End>)]
fn to_window<F: FnOnce(&mut [u8]) -> Option<()>>(ctx: &mut Ctx<'_, '_, Ddraw>, shown: Shown, write: F) -> Result<(), End> {
    let Shown { hwnd, face, corner: _, part } = shown;
    super::needs::draw_on_window(ctx, hwnd, |surface| {
        surface.resize(host_len(face.bytes()), 0);
        write(surface).ok_or(state("確かめた転送ができない"))?;
        blit::clear_high_bits(surface, face, part).ok_or(state("ウィンドウの面の画素"))
    })
}

/// 転送先の矩形 `to` を `value` の画素に収まるビットで塗る。
///
/// # 契約
/// - 拒む: 主面で [`shown`] の拒むクリッパか、読み書きできない画素なら `End`
/// - 後: 矩形のうち面とクリッパの矩形に入る画素を塗った。主面ならクリッパのウィンドウの見えるクライアントを塗った @test(sake::guests ddpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 帯を読むために借りるか、書く途中で止まる
/// - 順序: 帯を読んでから塗り、書き戻す
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, u32, Rect, Paint, &Clip) -> Result<(), End>)]
fn paint(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32, to: Rect, value: Paint, clip: &Clip) -> Result<(), End> {
    const API: &str = "IDirectDrawSurface7::Blt";
    if matches!(clip, Clip::Window) {
        let Some(shown) = shown(ctx, this, to)? else { return Ok(()) };
        return to_window(ctx, shown, |pixels| blit::fill(pixels, shown.face, shown.part, value.0));
    }
    let plane = surface(ctx.dll(), API, this)?.plane;
    let Some(area) = to.overlap(plane.bounds()) else { return Ok(()) };
    let mut band = read_surface_band(ctx, API, this, area)?;
    let whole = [area];
    for rect in clip.rects().unwrap_or(&whole) {
        let Some(part) = area.overlap(*rect) else { continue };
        let part = part.moved(0, area.top.checked_neg().ok_or(state("帯の上"))?).ok_or(state("帯の中の矩形"))?;
        blit::fill(&mut band.bytes, band.plane, part, value.0).ok_or(state("確かめた塗りつぶしができない"))?;
    }
    write_band(ctx, &band)
}

/// Windows 実機 (CI 49718657378 の ddkey): 両方の旗が立つと DD_OK で、キーに一致する画素も写す。
/// kikizake の edge-fast-bothkeys はキー 0 と一致する元の画素を含まず、この違いを判別できない。
///
/// # 契約
/// - 前: 対応する旗だけ
/// - 拒む: 転送元だけを指定したがキーが無い、または宛先だけを指定したら DDERR_INVALIDPARAMS
/// - 後: 転送元だけを指定すればそのキー、無指定か両指定なら `None`
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32, Option<u32>) -> Result<Option<u32>, u32>)]
pub(super) fn fast_key(flags: u32, source: Option<u32>) -> Result<Option<u32>, u32> {
    match flags & (DDBLTFAST_SRCCOLORKEY | DDBLTFAST_DESTCOLORKEY) {
        DDBLTFAST_SRCCOLORKEY => source.map(Some).ok_or(DDERR_INVALIDPARAMS),
        DDBLTFAST_DESTCOLORKEY => Err(DDERR_INVALIDPARAMS),
        _ => Ok(None),
    }
}

/// # 契約
/// - 拒む: 主面、読めない引数なら `End`。ほかは次の順に最初に当たるエラー: WAIT・DONOTWAIT・SRCCOLORKEY・DESTCOLORKEY のほかの旗は DDERR_INVALIDPARAMS、
///   矩形が空か面の外なら DDERR_INVALIDRECT、`fast_key` のエラー、宛先にクリッパがあれば DDERR_BLTFASTCANTCLIP、
///   Lock か DC の残る面は DDERR_SURFACEBUSY、ほかは [`hand_over`] の答え
/// - 後: Lock も DC も残らない面なら、旗のほかで断るときも転送先の一意さの数を一つ増やす @test(sake::guests ddunique::the_default_host_matches_windows)。転送元の矩形を (x, y) へ等倍で、キーを指せば色のキーを除いて写し、DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数か帯を読むために借りるか、書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn blt_fast(ctx: &mut Ctx<'_, '_, Ddraw>, (this, x, y, source, from, flags): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::BltFast";
    if flags & !(DDBLTFAST_WAIT | DDBLTFAST_DONOTWAIT | DDBLTFAST_SRCCOLORKEY | DDBLTFAST_DESTCOLORKEY) != 0 {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    }
    let from = read_rect(ctx, API, from)?;
    let (target, origin) = (surface(ctx.dll(), API, this)?, surface(ctx.dll(), API, source)?);
    pixels_of(target, API)?;
    let held = busy(target) || busy(origin);
    if !held {
        // 実機: 断る転送でも、使える面なら中身の変わった印が残る (guest/ddunique.golden の fast past)。
        surface_mut(ctx.dll_mut(), API, this)?.rewritten();
    }
    let (target, origin) = (surface(ctx.dll(), API, this)?, surface(ctx.dll(), API, source)?);
    // 矩形 → 色のキー → クリッパ の順 (kikizake #669 の Windows 実測)。面の外へ出る位置は切り詰めない。
    let from = from.unwrap_or(origin.plane.bounds());
    if !origin.plane.contains(from) {
        return Ok(Reply::Return(DDERR_INVALIDRECT));
    }
    let (width, height) = from.size();
    let Some(to) = Rect::at(x, y, width, height).filter(|to| target.plane.contains(*to)) else { return Ok(Reply::Return(DDERR_INVALIDRECT)) };
    let key = match fast_key(flags, origin.key) {
        Ok(key) => key,
        Err(hr) => return Ok(Reply::Return(hr)),
    };
    if target.clipper.is_some() {
        return Ok(Reply::Return(DDERR_BLTFASTCANTCLIP));
    }
    if held {
        return Ok(Reply::Return(DDERR_SURFACEBUSY));
    }
    hand_over(ctx, API, (this, source), Sent { from, to, mirror: Mirror::default(), key }, &Clip::Free)
}
