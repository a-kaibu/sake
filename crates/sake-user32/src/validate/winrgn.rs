//! SetWindowRgn と GetWindowRgn。決めるのは [`sake_user32_core::windowrgn`]。ここは領域のオブジェクトを読み書きし、画面へ伝えて
//! メッセージの列を送る。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, TRUE};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_gdi32::Hgdi;
use sake_gdi32::surface::Area;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_user32_core::windowrgn::{GetWindowRgn, Kinds, RegionAsk, Reshape, SetWindowRgn, View};

use crate::child::{erase, frame_step};
use crate::input::WM_WINDOWPOSCHANGED;
use crate::place::{WM_NCCALCSIZE, positioning, sending};
use crate::seq::{self, Check, Done, Effect, Param, Step, WindowPos};
use sake_user32_core::stray::Strays;
use crate::{Hwnd, Role, User, needs};

/// 関数の表。
pub static APIS: [Api; 2] = [row!(User32, "GetWindowRgn", step(view) GetWindowRgn), row!(User32, "SetWindowRgn", step(view) SetWindowRgn)];

impl Kinds for crate::roles::Roles {
    fn plain(&self, hwnd: Hwnd) -> bool {
        *self.of(hwnd) == Role::Guest
    }
}

/// 領域の関数の借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let thread = ctx.thread();
    let User { windows, paints, roles, inherited, ime_windows, .. } = ctx.dll_mut();
    View { windows, paints, strays: Strays { combo: inherited, ime: ime_windows }, kinds: roles, thread }
}

impl Carry<User> for RegionAsk {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<Option<Vec<Area>>, N>, End> {
        match self {
            Self::Areas(handle) => Ok(Carried::Now(needs::region_areas(ctx, handle), keep)),
            Self::Copy { to, region } => {
                let copied = needs::is_region(ctx, to).then(Vec::new);
                if copied.is_some() {
                    needs::set_region(ctx, Hgdi(to), region);
                }
                Ok(Carried::Now(copied, keep))
            }
            Self::Apply(reshape) => apply(ctx, *reshape).map(Carried::Later),
        }
    }

    fn received(_: Arrived<'_>) -> Result<Option<Vec<Area>>, End> {
        Err(state("領域の尋ねの答えを手続きから受けた"))
    }
}

/// 領域を替えたことを画面へ伝え、引き取った領域を消して、メッセージの列を始める。
fn apply(ctx: &mut Ctx<'_, '_, User>, reshape: Reshape) -> Result<sake::win::Reply, End> {
    let Reshape { hwnd, parent, asked, placed, erase_parent, frame, taken, leaves_error } = reshape;
    let top = parent.absent(Absent::Omitted, hwnd);
    {
        let (user, surfaces, _) = needs::surfaces(ctx);
        if parent.is_none() {
            surfaces.shape(hwnd, user.windows.shape(hwnd).cloned());
        }
        user.windows.see_family(surfaces, top);
    }
    if taken != 0 {
        needs::discard_region(ctx, Hgdi(taken));
    }
    let window = ctx.dll().window(hwnd.0).ok_or(state("領域を置くウィンドウが無い"))?;
    let (rect, client, family) = (window.window, window.client(), window.family);
    let told = seq::position(crate::moving::told(ctx.dll(), family, rect)?);
    ctx.dll_mut().placing.insert(hwnd, rect);
    let mut steps = vec![
        positioning(hwnd, 0, [0; 4], asked),
        sending(hwnd, WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd, after: 0, flags: placed }, Check::CalcSize(hwnd)),
        Step::SameClient { hwnd, client },
    ];
    if let Some(parent) = parent.filter(|_| erase_parent) {
        steps.push(erase(parent));
    }
    if !frame.is_empty() {
        ctx.dll_mut().exposed.insert(hwnd, frame);
        steps.extend([frame_step(hwnd, Param::Exposed(hwnd)), Step::Effect(Effect::Framed(hwnd)), erase(hwnd)]);
    }
    let pos = WindowPos { hwnd, after: 0, rect: told, flags: placed };
    steps.extend([sending(hwnd, WM_WINDOWPOSCHANGED, Param::Value(0), Param::Pos(pos), Check::Nothing), Step::Effect(Effect::Present(top))]);
    if leaves_error {
        steps.push(Step::Error(WinError::INVALID_HANDLE));
    }
    seq::run(ctx, ctx.thread(), steps, Done::Value(TRUE))
}
