//! ウィンドウの手続きの重ね掛けの表と、その頼みの運び方 ([`sake_comctl32_core::subclass::calls`])。
//!
//! 32 ビットの手続きへ渡す LPARAM の写しは user32 が作る ([`sake_user32::msg::procedure_words`])。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake::win::Reply;
use sake_comctl32_core::subclass::calls::{DefSubclassProc, RemoveWindowSubclass, Request, Sent, SetWindowSubclass, SubclassProc, Subclasses, Told, get_window_subclass};
use sake_save::Save;
use sake_user32::User;
use sake_user32::msg::{CopiedBack, procedure_words, write_back};
use sake_winapi::guest::Guest;
use sake_winapi::invoke::Returned;

use crate::Comctl32;

/// メッセージを渡す処理の、呼び出しの名前。
const API: &str = "DefSubclassProc";

/// 重ね掛けの関数。
pub static APIS: [Api; 4] = [
    api!(Comctl32, "DefSubclassProc", step(subclasses) DefSubclassProc),
    api!(Comctl32, "GetWindowSubclass", pure(subclasses) get_window_subclass),
    api!(Comctl32, "RemoveWindowSubclass", step(subclasses) RemoveWindowSubclass),
    api!(Comctl32, "SetWindowSubclass", step(subclasses) SetWindowSubclass),
];

/// 重ね掛けしたウィンドウの手続きの入口。
pub static ENTRY: Api = api!(Comctl32, "SubclassProc", step(called) SubclassProc);

/// 重ね掛けの関数の借りるもの。
fn subclasses<'a>(ctx: &'a mut Ctx<'_, '_, Comctl32>) -> Subclasses<'a> {
    let process = ctx.process();
    let (dll, _, env) = ctx.parts();
    Subclasses { guest: Guest::new(env, process), windows: &mut dll.subclassed }
}

/// 重ねた手続きの入口の借りるもの。手続きが呼ばれたことを user32 に伝える。
fn called<'a>(ctx: &'a mut Ctx<'_, '_, Comctl32>) -> Subclasses<'a> {
    super::needs::subclass_called(ctx);
    subclasses(ctx)
}

/// 次の手続きへ渡す引数。渡せなければ関数の答えになる返事。
fn words(ctx: &mut Ctx<'_, '_, Comctl32>, sent: Sent) -> Result<Result<sake_user32::msg::Passing, Reply>, End> {
    procedure_words(&mut ctx.on::<User>(), API, Some(sent.hwnd), sent.number(), sent.wparam(), sent.lparam())
}

impl Carry<Comctl32> for Request {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Comctl32>, keep: Keep<N>) -> Result<Carried<Told, N>, End> {
        Ok(match self {
            Request::Pass(sent) => match words(ctx, sent)? {
                Ok(_) => Carried::Now(Told::Passed, keep),
                Err(reply) => Carried::Later(reply),
            },
            Request::Call { target, sent, link } => match words(ctx, sent)? {
                Ok(passing) => {
                    let (hwnd, number) = (sent.hwnd, sent.number().0);
                    let mut args = sake_user32::theme::widened(number, vec![Arg::Value(hwnd.0), Arg::Value(number), passing.wparam, passing.lparam]);
                    if let Some((id, data)) = link {
                        args.extend([Arg::Exact(id), Arg::Exact(data)]);
                    }
                    Carried::Later(Reply::Call(Callback { target, args, then: keep.then() }))
                }
                Err(reply) => Carried::Later(reply),
            },
            Request::WriteBack { sent, bytes } => {
                let copied = CopiedBack::new(sent.lparam().value, sent.number(), sent.wparam());
                match write_back(&mut ctx.on::<User>(), API, copied, &bytes)? {
                    Ok(()) => Carried::Now(Told::Written, keep),
                    Err(reply) => Carried::Later(reply),
                }
            }
            Request::Own(hwnd) => Carried::Now(Told::Own(super::needs::own_window(ctx, hwnd)), keep),
            Request::Replace(hwnd) => Carried::Now(Told::Old(super::needs::replace_proc(ctx, hwnd, ENTRY.name)?), keep),
            Request::Restore { hwnd, old } => Carried::Now(Told::Restored(super::needs::restore(ctx, hwnd, ENTRY.name, old)?), keep),
        })
    }

    fn received(arrived: Arrived<'_>) -> Result<Told, End> {
        match arrived {
            Arrived::Long(..) => Err(state("x64 の手続きの 32 ビットに収まらない答え")),
            Arrived::Returned(value, blocks) => Ok(Told::Returned(Returned { value, blocks: blocks.to_vec() })),
            Arrived::Woken(_) => Err(state("手続きの戻りを待つ続きに、待ちの解けた知らせが届いた")),
        }
    }
}
