//! ツールチップの手続き (sakecomctl32 の ToolTipProc) の頼みの運び方。メッセージの扱いは
//! [`sake_comctl32_core::tooltip::calls`] が持つ。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_comctl32_core::tooltip::calls::{Message, Request, Tips, Told};
use sake_comctl32_core::tooltip::{self, Styles};
use sake_save::Save;
use sake_user32::{Family, User};

use crate::{Comctl32, needs};

/// 手続きの借りるもの。
pub(crate) fn tips<'a>(ctx: &'a mut Ctx<'_, '_, Comctl32>) -> Tips<'a> {
    Tips { tips: &mut ctx.dll_mut().tooltips }
}

/// メッセージの引数の語。
fn words(message: Message) -> Vec<u32> {
    vec![message.hwnd.0, message.message, message.wparam, message.lparam]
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
            Self::Default(message) => return needs::call_user32(ctx, "DefWindowProcW", words(message), keep),
            Self::Send(message) => return needs::call_user32(ctx, "SendMessageW", words(message), keep),
            Self::LastError(error) => {
                ctx.set_last_error(error)?;
                Told::Value(0)
            }
        };
        Ok(Carried::Now(reply, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Told, End> {
        needs::returned(arrived).map(Told::Value)
    }
}
