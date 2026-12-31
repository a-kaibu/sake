//! 転送: Blt・BltFast と塗りつぶし、主面への転送。旗と DDBLTFX から仕事を決める [`plan`] は `blt` に、写し方の規則は `between` にある。

pub mod band;
mod clip;
mod copy;
pub mod texture;
pub mod window;
#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};
use sake_raster::surface::blit::Mirror;
use sake_raster::surface::plane::Rect;
use sake_raster::geom::{Point, Size};
use sake_save::Save;
use sake_winapi::args::{ComObject, Flags, Pixel};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::blt::{Asked, DDBLTFAST_DESTCOLORKEY, DDBLTFAST_SRCCOLORKEY, Onto, SourceKey, Work, fast_key, plan};
use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{DDERR_BLTFASTCANTCLIP, DDERR_EXCEPTION, DDERR_INVALIDPARAMS, DDERR_INVALIDRECT, DDERR_NOCLIPLIST, DDERR_SURFACEBUSY};
use crate::creation::{DDSCAPS_PRIMARYSURFACE, DDSCAPS_ZBUFFER};
use crate::device7::broken;
use crate::objects::{Kind, Table};
use crate::surface::Surface;
use clip::{Clip, clip_of, read_fx};
use copy::{Sent, fill, hand_over};
use window::{Drawing, Seen};

/// DDBLTFAST_WAIT。
pub const DDBLTFAST_WAIT: u32 = 0x10;
/// DDBLTFAST_DONOTWAIT。
pub const DDBLTFAST_DONOTWAIT: u32 = 0x20;

/// 転送の頼み。
#[derive(Debug)]
pub enum BlitAsk {
    /// ウィンドウのクライアントの画面の矩形と、見えるか。
    Look(u32),
    /// ウィンドウの面を描き換えて見せる。
    Draw(Box<Drawing>),
    /// 面が排他の協調レベルの主面なら、画素を画面へ見せる。
    Present(u32),
}

/// 頼みの答え。
#[derive(Clone, Copy, Debug)]
pub enum BlitTold {
    /// ウィンドウ。壊れていれば無い。
    Window(Option<Seen>),
    /// 描いたか、見せた。
    Done,
}

impl Ask for BlitAsk {
    type Reply = BlitTold;
}

/// 転送の戻り値と、後に頼むもの。
struct Outcome {
    value: u32,
    ask: Option<BlitAsk>,
}

impl Outcome {
    const fn of(value: u32) -> Self {
        Outcome { value, ask: None }
    }

    /// 後に頼むものがあれば頼み、無ければ答える。
    fn step<N>(self, next: impl FnOnce(u32) -> N) -> Step<BlitAsk, N> {
        match self.ask {
            Some(ask) => Step::Ask(ask, next(self.value)),
            None => Step::Done(Answer::new(self.value)),
        }
    }
}

/// 転送に使えない面か: Lock しているか、DC を開いている (実機: 転送元でも転送先でも DDERR_SURFACEBUSY — dddc.golden の dc-blt、kikizake ddlock の lockedblt)。
///
/// # 契約
/// - 後: Lock か DC が残っていれば真 @test(sake::guests dddc::the_default_host_matches_windows)
const fn busy(surface: &Surface) -> bool {
    !surface.locks.is_empty() || surface.dc.is_some()
}

/// 転送先 `this` と転送元 `source` (NULL なら無し) の面。
///
/// # 契約
/// - 拒む: NULL でない番地が面でなければ扱わない使い方
/// - 後: 二つの面 @test(sake::guests ddunique::the_default_host_matches_windows)
fn ends(table: &Table, this: u32, source: u32) -> Result<(&Surface, Option<&Surface>), Halt> {
    let target = table.surface(this)?;
    Ok((target, if source == 0 { None } else { Some(table.surface(source)?) }))
}

/// Blt の引数。
#[derive(Clone, Copy, Debug, Save)]
pub struct BltArgs {
    this: u32,
    dest: Va,
    source: u32,
    from: Va,
    flags: u32,
    fx: Va,
}

/// Blt の待つ間に持つもの。
#[derive(Clone, Copy, Debug, Save)]
pub enum Blitting {
    /// ウィンドウを調べている。
    Looking(BltArgs),
    /// 答える前に描いている。
    Drawing(u32),
}

/// 主面に付けたクリッパのウィンドウ (主面への転送がウィンドウを調べるもの)。
fn window_of(table: &Table, this: u32) -> Option<u32> {
    let surface = table.surface(this).ok()?;
    if !surface.is(DDSCAPS_PRIMARYSURFACE) || surface.backing.is_some() {
        return None;
    }
    let Kind::Clipper(clipper) = table.kind(surface.clipper?).ok()? else { return None };
    clipper.hwnd.map(|hwnd| hwnd.0)
}

/// Blt の手順。`seen` は主面のクリッパのウィンドウ。
fn blit(state: &mut Surfaces<'_>, args: BltArgs, seen: Option<Seen>) -> Result<Outcome, Halt> {
    let BltArgs { this, dest, source, from, flags, fx } = args;
    state.table.surface(this)?;
    let fx = match read_fx(state, flags, fx)? {
        Ok(fx) => fx,
        Err(error) => return Ok(Outcome::of(error)),
    };
    let (to, from) = (state.rect(dest)?, state.rect(from)?);
    let (target, origin) = ends(state.table, this, source)?;
    if busy(target) || origin.is_some_and(busy) {
        return Ok(Outcome::of(DDERR_SURFACEBUSY));
    }
    // 実機: 断る転送でも、使える面なら中身の変わった印が残る (guest/ddunique.golden の blt none・blt empty)。
    state.table.surface_mut(this)?.rewritten();
    let (target, origin) = ends(state.table, this, source)?;
    let onto = Onto { depth: target.is(DDSCAPS_ZBUFFER), format: target.format() };
    let asked = Asked { flags, effects: fx.effects, operation: fx.rop(), fill: fx.fill_color, source_key: fx.src_key.low };
    let work = match plan(&asked, onto, origin.map(|origin| SourceKey(origin.key))) {
        Ok(work) => work,
        Err(refusal) => return Ok(Outcome::of(refusal.code())),
    };
    let target_plane = target.plane;
    let source_plane = origin.map(|origin| origin.plane);
    let clip = clip_of(state.table, this)?;
    if matches!(clip, Clip::Unlisted) {
        return Ok(Outcome::of(DDERR_NOCLIPLIST));
    }
    let Some(to) = clip.target(target_plane, to) else { return Ok(Outcome::of(DDERR_INVALIDRECT)) };
    let Some(source_plane) = source_plane else {
        let value = match work {
            Work::Paint(value) => value,
            Work::MirrorOfNothing => return Ok(Outcome::of(DDERR_EXCEPTION)),
            Work::Copy { .. } => return Err(broken("転送元の無い写し")),
        };
        return fill(state, this, to, value, (&clip, seen));
    };
    let from = from.absent(Absent::Omitted, source_plane.bounds());
    if !source_plane.contains(from) {
        return Ok(Outcome::of(DDERR_INVALIDRECT));
    }
    match work {
        Work::Copy { mirror, key } => hand_over(state, (this, source), Sent { from, to, mirror, key }, (&clip, seen)),
        // 転送元を見ないラスター演算。転送元の矩形は確かめる。
        Work::Paint(value) => fill(state, this, to, value, (&clip, seen)),
        Work::MirrorOfNothing => Err(broken("転送元のある、転送元の無い鏡映")),
    }
}

/// IDirectDrawSurface::Blt。
///
/// # 契約
/// - 拒む: 面でないハンドル、読めない引数、主面への転送でクリッパかそのウィンドウの無いものは扱わない使い方。
///   ほかは次の順に最初に当たるエラー: DDBLTFX の誤り、Lock か DC の残る面は DDERR_SURFACEBUSY、[`plan`] の誤り、リストの無いクリッパは DDERR_NOCLIPLIST、
///   転送先の空か面の外の矩形は DDERR_INVALIDRECT、転送元の無い鏡映は DDERR_EXCEPTION、転送元の空か面の外の矩形は DDERR_INVALIDRECT
/// - 後: Lock も DC も残らない面なら、断るときも転送先の一意さの数を一つ増やす @test(sake::guests ddunique::the_default_host_matches_windows)。主面ならクリッパのウィンドウへ、オフスクリーンなら面へ、転送元の矩形を写すか、値で塗って DD_OK @test(sake::guests ddmix::the_default_host_matches_windows)
pub struct Blt;

impl Operation for Blt {
    type Args = (ComObject, Va, ComObject, Va, Flags, Va);
    type State<'a> = Surfaces<'a>;
    type Ask = BlitAsk;
    type Next = Blitting;

    fn start(mut state: Surfaces<'_>, (this, dest, source, from, flags, fx): Self::Args) -> Result<Step<BlitAsk, Blitting>, Halt> {
        let args = BltArgs { this: this.0, dest, source: source.0, from, flags: flags.0, fx };
        // 主面への転送はウィンドウを先に調べる (調べるだけでは何も変わらない)。
        if let Some(hwnd) = window_of(state.table, this.0) {
            return Ok(Step::Ask(BlitAsk::Look(hwnd), Blitting::Looking(args)));
        }
        Ok(blit(&mut state, args, None)?.step(Blitting::Drawing))
    }

    fn resume(mut state: Surfaces<'_>, next: Blitting, told: BlitTold) -> Result<Step<BlitAsk, Blitting>, Halt> {
        match (next, told) {
            (Blitting::Looking(args), BlitTold::Window(seen)) => Ok(blit(&mut state, args, seen)?.step(Blitting::Drawing)),
            (Blitting::Drawing(value), BlitTold::Done) => Ok(Step::Done(Answer::new(value))),
            (Blitting::Looking(_), BlitTold::Done) | (Blitting::Drawing(_), BlitTold::Window(_)) => Err(broken("転送の続きに別の答えが届いた")),
        }
    }
}

/// IDirectDrawSurface::BltFast。
///
/// # 契約
/// - 拒む: 主面、読めない引数は扱わない使い方。ほかは次の順に最初に当たるエラー: WAIT・DONOTWAIT・SRCCOLORKEY・DESTCOLORKEY のほかの旗は DDERR_INVALIDPARAMS、
///   矩形が空か面の外なら DDERR_INVALIDRECT、`fast_key` のエラー、宛先にクリッパがあれば DDERR_BLTFASTCANTCLIP、Lock か DC の残る面は DDERR_SURFACEBUSY
/// - 後: Lock も DC も残らない面なら、旗のほかで断るときも転送先の一意さの数を一つ増やす @test(sake::guests ddunique::the_default_host_matches_windows)。転送元の矩形を (x, y) へ等倍で、キーを指せば色のキーを除いて写し、DD_OK
pub struct BltFast;

impl Operation for BltFast {
    type Args = (ComObject, Pixel, Pixel, ComObject, Va, Flags);
    type State<'a> = Surfaces<'a>;
    type Ask = BlitAsk;
    type Next = u32;

    fn start(mut state: Surfaces<'_>, (this, x, y, source, from, flags): Self::Args) -> Result<Step<BlitAsk, u32>, Halt> {
        Ok(blit_fast(&mut state, (this.0, source.0), Point { x: x.0, y: y.0 }, from, flags.0)?.step(|value| value))
    }

    fn resume(_: Surfaces<'_>, value: u32, _: BlitTold) -> Result<Step<BlitAsk, u32>, Halt> {
        Ok(Step::Done(Answer::new(value)))
    }
}

/// BltFast の手順。
fn blit_fast(state: &mut Surfaces<'_>, (this, source): (u32, u32), at: Point<u32>, from: Va, flags: u32) -> Result<Outcome, Halt> {
    if flags & !(DDBLTFAST_WAIT | DDBLTFAST_DONOTWAIT | DDBLTFAST_SRCCOLORKEY | DDBLTFAST_DESTCOLORKEY) != 0 {
        return Ok(Outcome::of(DDERR_INVALIDPARAMS));
    }
    let from = state.rect(from)?;
    let (target, origin) = (state.table.surface(this)?, state.table.surface(source)?);
    if target.backing.is_none() {
        return Err(Halt::Refused(DdrawCase::PrimaryDirectAccess.into()));
    }
    let held = busy(target) || busy(origin);
    if !held {
        // 実機: 断る転送でも、使える面なら中身の変わった印が残る (guest/ddunique.golden の fast past)。
        state.table.surface_mut(this)?.rewritten();
    }
    let (target, origin) = (state.table.surface(this)?, state.table.surface(source)?);
    // 矩形 → 色のキー → クリッパ の順 (kikizake #669 の Windows 実測)。面の外へ出る位置は切り詰めない。
    let from = from.absent(Absent::Omitted, origin.plane.bounds());
    if !origin.plane.contains(from) {
        return Ok(Outcome::of(DDERR_INVALIDRECT));
    }
    let (width, height) = from.size();
    let Some(to) = Rect::at(at, Size { width, height }).filter(|to| target.plane.contains(*to)) else { return Ok(Outcome::of(DDERR_INVALIDRECT)) };
    let Some(key) = fast_key(flags, origin.key) else { return Ok(Outcome::of(DDERR_INVALIDPARAMS)) };
    if target.clipper.is_some() {
        return Ok(Outcome::of(DDERR_BLTFASTCANTCLIP));
    }
    if held {
        return Ok(Outcome::of(DDERR_SURFACEBUSY));
    }
    hand_over(state, (this, source), Sent { from, to, mirror: Mirror::default(), key }, (&Clip::Free, None))
}

/// 同じ大きさの面の間の写し。
#[derive(Clone, Copy, Debug)]
pub struct Loading {
    /// 転送先の面。
    pub target: u32,
    /// 転送元の面。
    pub source: u32,
    /// 転送元の矩形。
    pub from: Rect,
    /// 転送先の矩形。
    pub to: Rect,
}

/// 同じ大きさの面の間の、クリップも拡大も無い転送 (IDirect3DDevice7::Load)。画面へ見せるのは呼び手。
///
/// # 契約
/// - 拒む: 面でない、主面、読み書きできない画素は扱わない使い方
/// - 後: 矩形を写した @test(sake::guests ddcopies::the_default_host_matches_windows)
pub fn load(mut state: Surfaces<'_>, Loading { target, source, from, to }: Loading) -> Result<(), Halt> {
    copy::load(&mut state, (target, source), (from, to))
}
