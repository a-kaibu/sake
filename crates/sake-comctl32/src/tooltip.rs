//! ツールチップの手続き (sakecomctl32 の ToolTipProc) の頼みの運び方。メッセージの扱いは
//! [`sake_comctl32_core::tooltip::calls`] が持つ。

use core::fmt::Debug;

use sake::end::End;
use sake::win::Reply;
use sake::win::api::Dll;
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_comctl32_core::tooltip::calls::{Message, Request, Tips, Told};
use sake_comctl32_core::tooltip::{self, Styles};
use sake_save::Save;
use sake_user32::{Family, User};

use crate::Comctl32;

/// 手続きの借りるもの。
pub(crate) fn tips<'a>(ctx: &'a mut Ctx<'_, '_, Comctl32>) -> Tips<'a> {
    Tips { tips: &mut ctx.dll_mut().tooltips }
}

/// user32 の関数 `name` を `message` の語で呼び、戻ったら `keep`。
fn call<N: Save + Clone + Debug + 'static>(ctx: &mut Ctx<'_, '_, Comctl32>, name: &str, message: Message, keep: Keep<N>) -> Result<Carried<Told, N>, End> {
    let target = ctx.whole().0.api_gate(Dll::User32, name)?;
    let args = [message.hwnd.0, message.message, message.wparam, message.lparam].map(Arg::Value).into();
    Ok(Carried::Later(Reply::Call(Callback { target, args, then: keep.then() })))
}

impl Carry<Comctl32> for Request {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Comctl32>, keep: Keep<N>) -> Result<Carried<Told, N>, End> {
        let reply = match self {
            Self::Owner(hwnd) => Told::Owner(match ctx.under().user.window(hwnd.0).map(|window| window.family) {
                Some(Family::Owned { owner }) => Some(owner),
                Some(Family::Top | Family::Child { .. }) | None => None,
            }),
            Self::Wear(hwnd) => {
                let worn = |style, ex_style| {
                    let worn = tooltip::worn(Styles { style, ex_style });
                    (worn.style, worn.ex_style)
                };
                Told::Worn(sake_user32::controls::restyle(&mut ctx.on::<User>(), hwnd.0, worn))
            }
            Self::Default(message) => return call(ctx, "DefWindowProcW", message, keep),
            Self::Send(message) => return call(ctx, "SendMessageW", message, keep),
            Self::LastError(error) => {
                ctx.set_last_error(error)?;
                Told::Value(0)
            }
        };
        Ok(Carried::Now(reply, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Told, End> {
        match arrived {
            Arrived::Returned(result, _) => Ok(Told::Value(result)),
            Arrived::Woken(_) => Err(state("手続きの戻りを待つ続きに、待ちの解けた知らせが届いた")),
        }
    }
}
