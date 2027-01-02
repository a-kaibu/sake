//! 平らなスクロールバーの関数の表と、その頼みの運び方 ([`sake_comctl32_core::flat::calls`])。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_comctl32_core::flat::calls::{
    Delegated, EnableScrollBar, Flats, GetScrollInfo, GetScrollPos, GetScrollProp, GetScrollRange, InitializeFlatSb, Probe, Request, SetScrollInfo, SetScrollPos, SetScrollProp, SetScrollRange,
    ShowScrollBar, Told, UninitializeFlatSb,
};
use sake_comctl32_core::flat::proc::FlatProc;
use sake_save::Save;
use sake_winapi::guest::Guest;
use sake_winapi::invoke::Invoke;

use crate::Comctl32;

/// 平らなスクロールバーの関数。
pub static APIS: [Api; 12] = [
    api!(Comctl32, "FlatSB_EnableScrollBar", step(flats) Delegated<EnableScrollBar>),
    api!(Comctl32, "FlatSB_GetScrollInfo", step(flats) Delegated<GetScrollInfo>),
    api!(Comctl32, "FlatSB_GetScrollProp", step(flats) GetScrollProp),
    api!(Comctl32, "FlatSB_GetScrollRange", step(flats) Delegated<GetScrollRange>),
    api!(Comctl32, "FlatSB_SetScrollPos", step(flats) Delegated<SetScrollPos>),
    api!(Comctl32, "FlatSB_SetScrollRange", step(flats) Delegated<SetScrollRange>),
    api!(Comctl32, "FlatSB_ShowScrollBar", step(flats) Delegated<ShowScrollBar>),
    api!(Comctl32, "FlatSB_GetScrollPos", step(flats) GetScrollPos),
    api!(Comctl32, "FlatSB_SetScrollInfo", step(flats) SetScrollInfo),
    api!(Comctl32, "FlatSB_SetScrollProp", step(flats) SetScrollProp),
    api!(Comctl32, "InitializeFlatSB", step(flats) InitializeFlatSb),
    api!(Comctl32, "UninitializeFlatSB", step(flats) UninitializeFlatSb),
];

/// ウィンドウの手続きに差し替える入口。
pub static ENTRY: Api = api!(Comctl32, "FlatProc", step(called) FlatProc);

/// 平らなスクロールバーの関数の借りるもの。
fn flats<'a>(ctx: &'a mut Ctx<'_, '_, Comctl32>) -> Flats<'a> {
    let process = ctx.process();
    let (dll, _, env) = ctx.parts();
    Flats { guest: Guest::new(env, process), windows: &mut dll.flat }
}

/// 差し替えた手続きの借りるもの。手続きが呼ばれたことを user32 に伝える。
fn called<'a>(ctx: &'a mut Ctx<'_, '_, Comctl32>) -> Flats<'a> {
    super::needs::procedure_called(ctx);
    flats(ctx)
}

impl Carry<Comctl32> for Request {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Comctl32>, keep: Keep<N>) -> Result<Carried<Told, N>, End> {
        Ok(match self {
            Request::Version6 => Carried::Now(Told::Version6(super::needs::is_version6(ctx)?), keep),
            Request::Probe(hwnd) => {
                let probe = match super::needs::style(ctx, hwnd)? {
                    Ok(style) => Probe::Window { style },
                    Err(error) => Probe::Absent(error),
                };
                Carried::Now(Told::Probe(probe), keep)
            }
            Request::Replace(hwnd) => Carried::Now(Told::Old(super::needs::replace_proc(ctx, hwnd, ENTRY.name)?), keep),
            Request::Restore { hwnd, old } => Carried::Now(Told::Restored(super::needs::restore(ctx, hwnd, ENTRY.name, old)?), keep),
            Request::SetScrollInfo(args) => Carried::Later(super::needs::flat::set_scroll_info(ctx, "FlatSB_SetScrollInfo", args)?),
            Request::ScrollPos(args) => Carried::Later(super::needs::flat::scroll_pos(ctx, "FlatSB_GetScrollPos", args)?),
            Request::Scroll(call) => Carried::Later(super::needs::flat::scroll_call(ctx, call)?),
            Request::Call(invoke) => match invoke.carry(ctx, keep)? {
                Carried::Later(reply) => Carried::Later(reply),
                Carried::Now(..) => return Err(state("ゲストの関数を呼ぶ頼みがその場で済んだ")),
            },
        })
    }

    fn received(arrived: Arrived<'_>) -> Result<Told, End> {
        <Invoke as Carry<Comctl32>>::received(arrived).map(Told::Returned)
    }
}
