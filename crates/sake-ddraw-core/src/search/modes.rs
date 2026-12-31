//! IDirectDraw の EnumDisplayModes の列挙。記述の形は呼んだ版で決まる ([`DescForm`])。
//!
//! Windows 実機 (808 の guest/ddstack.c、2026-12-22) の ddraw は、モードを読む大きな構造をスタックで消してから呼び返すので、入口の下の 0x30 から
//! 0xD4 に 0 が残る。体験版 4025 の呼び返しは、そこに置いた DEVMODEA の dmSize を書かずに ChangeDisplaySettingsA へ渡す。

use sake_save::Save;
use sake_winapi::args::{ComObject, Flags, Param};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{DD_OK, E_INVALIDARG};
use crate::cover::calls::handlers::MODES;
use crate::creation::SIZED;
use crate::directdraw::mode::{Shown, mode_desc};
use crate::faces::{DescForm, DrawVersion};
use crate::listing::{self, Nth};
use crate::wire::DESC_LEN;

/// 参照機のどのモードも持つリフレッシュレート (ddrate.golden の旗 1 の並び)。
const RATES: [u32; 3] = [60, 100, 75];

/// 呼び返し一回: スタックを `frame` だけ深くし、入口の下を消してから、記述と値を渡す。
#[derive(Debug, PartialEq, Eq)]
pub struct ModeCall {
    /// 呼び返し。
    pub target: u32,
    /// 深くする量 ([`DescForm::frame`])。
    pub frame: u32,
    /// 消す範囲の遠い端と近い端 (入口からの深さ)。
    pub cleared: (u32, u32),
    /// 記述。
    pub desc: Vec<u8>,
    /// 呼び返しに渡す値。
    pub context: u32,
}

impl Ask for ModeCall {
    type Reply = ();
}

/// 列挙がリフレッシュレートをどう渡すか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Refresh {
    /// モードを一度ずつ渡し、レートの欄は 0。
    Unasked,
    /// モードとレートの組を全て渡す (DDEDM_REFRESHRATES)。
    Each,
}

impl Refresh {
    /// 列挙の旗の意味。DDEDM_STANDARDVGAMODES (2) は参照機の答えを変えない (ddrate.golden の旗 2 と 3)。
    pub(super) const fn of_flags(flags: u32) -> Option<Self> {
        match flags {
            0 | 2 => Some(Self::Unasked),
            1 | 3 => Some(Self::Each),
            _ => None,
        }
    }

    /// 一つのモードに渡すレートの並び。
    const fn rates(self) -> &'static [u32] {
        match self {
            Self::Unasked => &[0],
            Self::Each => &RATES,
        }
    }
}

/// `next` 番目に渡すモードの幅・高さ・深さとレート。モードの順に、モードごとにレートの並びの順。
fn mode_at(next: usize, refresh: Refresh) -> Option<((u32, u32, u32), u32)> {
    let rates = refresh.rates();
    let at = listing::paired(Nth { next, each: rates.len() })?;
    Some((*MODES.get(at.outer)?, *rates.get(at.inner)?))
}

/// 番号 `from` から先で、幅と高さが絞り込みに合う (絞り込まなければ何でも) 最初の [`mode_at`] の番号と中身。
pub(super) fn next_mode(refresh: Refresh, size: Option<(u32, u32)>, from: usize) -> Option<(usize, ((u32, u32, u32), u32))> {
    let mut at = from;
    loop {
        let found @ ((width, height, _), _) = mode_at(at, refresh)?;
        if size.is_none_or(|size| size == (width, height)) {
            return Some((at, found));
        }
        at = at.checked_add(1)?;
    }
}

/// モードの列挙の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Modes {
    target: u32,
    context: u32,
    refresh: Refresh,
    size: Option<(u32, u32)>,
    form: DescForm,
    from: usize,
}

impl Modes {
    /// 次のモードで呼び返しを呼ぶ。残りが無ければ DD_OK。
    fn advance(mut self) -> Result<Step<ModeCall, Self>, Halt> {
        let Some((at, (mode, rate))) = next_mode(self.refresh, self.size, self.from) else { return Ok(Step::Done(Answer::new(DD_OK))) };
        // 記述は GetDisplayMode と同じ配置 (ddcaps.golden で測定)。レートがあれば旗は同じまま欄だけが入る。
        let desc = mode_desc(Shown { mode, rate }, self.form)?;
        self.from = at.wrapping_add(1);
        let call = ModeCall { target: self.target, frame: self.form.frame(), cleared: (0xD4, 0x2C), desc, context: self.context };
        Ok(Step::Ask(call, self))
    }
}

/// 絞り込みの記述 `desc` (0 なら無し) の幅と高さ。旗が 0 なら旗の無い幅と高さの欄は見ずに絞り込まない。DDSURFACEDESC2 でない大きさの欄なら `Err`。
fn filter(state: &mut Surfaces<'_>, desc: Va) -> Result<Result<Option<(u32, u32)>, u32>, Halt> {
    if desc.get() == 0 {
        return Ok(Ok(None));
    }
    if state.words::<1>(desc)? != [DESC_LEN] {
        return Ok(Err(E_INVALIDARG));
    }
    let [_, flags, height, width] = state.words::<4>(desc)?;
    match flags {
        0 => Ok(Ok(None)),
        SIZED => Ok(Ok(Some((width, height)))),
        _ => Err(Halt::Refused(DdrawCase::EnumFlagsOrFilter.into())),
    }
}

/// EnumDisplayModes。
///
/// 実機どおり参照機のモード (記述が幅と高さで絞り込めば合うものだけ) を小さい順に全部、版の形の記述で呼び返す。旗 1 ならモードごとに
/// リフレッシュレートの順。呼び返しが NULL か記述の大きさが DDSURFACEDESC2 でなければ E_INVALIDARG。実機は呼び返しが 0 を返しても止めない (ddenum.golden の edm-stop-n)。
pub struct EnumModes;

impl Operation for EnumModes {
    type Args = (ComObject, Flags, Va, Param, Va);
    type State<'a> = Surfaces<'a>;
    type Ask = ModeCall;
    type Next = Modes;

    fn start(mut state: Surfaces<'_>, (this, flags, desc, context, target): Self::Args) -> Result<Step<ModeCall, Modes>, Halt> {
        let version = state.table.draw_version(this.0)?;
        if target.get() == 0 {
            return Ok(Step::Done(Answer::new(E_INVALIDARG)));
        }
        let unmeasured = || Halt::Refused(DdrawCase::EnumFlagsOrFilter.into());
        let refresh = Refresh::of_flags(flags.0).ok_or_else(unmeasured)?;
        if desc.get() != 0 && (flags.0 != 0 || version != DrawVersion::Seventh) {
            return Err(unmeasured());
        }
        match filter(&mut state, desc)? {
            Ok(size) => Modes { target: target.get(), context: context.0, refresh, size, form: version.surface().form(), from: 0 }.advance(),
            Err(value) => Ok(Step::Done(Answer::new(value))),
        }
    }

    fn resume(_: Surfaces<'_>, modes: Modes, (): ()) -> Result<Step<ModeCall, Modes>, Halt> {
        modes.advance()
    }
}
