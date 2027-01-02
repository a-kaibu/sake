//! ComboBoxEx32 の頼みの運び方。手続きの扱いは [`sake_comctl32_core::comboex::calls`] が持つ。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_comctl32_core::comboex::calls::{Combos, Family, Request, Told};
use sake_comctl32_core::comboex::unframed;
use sake_save::Save;
use sake_user32::User;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::Guest;

use crate::cases::Comctl32Case;
use crate::{Comctl32, needs};

const API: &str = "ComboExProc";

/// 手続きの借りるもの。
pub(crate) fn combos<'a>(ctx: &'a mut Ctx<'_, '_, Comctl32>) -> Combos<'a> {
    let process = ctx.process();
    let (own, _, _, env) = ctx.layers();
    Combos { guest: Guest::new(env, process), combos: &mut own.comboexes }
}

/// 子のウィンドウ `hwnd` の親と番号。
fn family(ctx: &Ctx<'_, '_, Comctl32>, hwnd: Hwnd) -> Option<Family> {
    match ctx.under().user.window(hwnd.0).map(|window| window.family) {
        Some(sake_user32::Family::Child { parent, id }) => Some(Family { parent, id }),
        Some(sake_user32::Family::Top | sake_user32::Family::Owned { .. }) | None => None,
    }
}

impl Carry<Comctl32> for Request {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Comctl32>, keep: Keep<N>) -> Result<Carried<Told, N>, End> {
        let reply = match self {
            Self::Family(hwnd) => Told::Family(family(ctx, hwnd)),
            Self::Version6 => Told::Yes(needs::is_version6(ctx)?),
            Self::Unframe(hwnd) => Told::Yes(sake_user32::controls::restyle(&mut ctx.on::<User>(), hwnd.0, |window, ex_style| (unframed(window), ex_style))),
            Self::Inner(hwnd) => {
                let inner = sake_user32::controls::inner_combo(&mut ctx.on::<User>(), sake::win::args::Hwnd(hwnd.0))?;
                Told::Inner { combo: inner.combo.0, edit: inner.edit.0 }
            }
            Self::Font => Told::Value(sake_user32::controls::create(&mut ctx.on::<User>())?.0),
            Self::DeleteFont(font) => {
                sake_user32::controls::delete(&mut ctx.on::<User>(), sake_gdi32::Hgdi(font));
                Told::Done
            }
            Self::Width(hwnd) => Told::Width(sake_user32::screen::client_size(&ctx.under().user, sake::win::args::Hwnd(hwnd.0)).map(|size| size.width)),
            Self::Seat { combo, edit } => {
                let user = &mut ctx.on::<User>();
                sake_user32::controls::seat(user, sake::win::args::Hwnd(combo.0), combo.1)?;
                sake_user32::controls::seat(user, sake::win::args::Hwnd(edit.0), edit.1)?;
                Told::Done
            }
            Self::Window(hwnd) => Told::Window(ctx.under().user.window(hwnd.0).map(|window| window.window)),
            Self::ImageSize(list) => Told::ImageSize(crate::imagelist::image_size(ctx.dll(), list).map(|size| (size.width, size.height))),
            Self::Call(function, args) => return needs::call_user32(ctx, function.name(), args, keep),
            Self::Block(bytes) => Told::Value(crate::sheet::block_of(ctx, API, &bytes)?),
            Self::Return(block) => {
                if !ctx.heap_free(block) {
                    return Err(unsupported(API, Comctl32Case::OutOfHeap));
                }
                Told::Done
            }
        };
        Ok(Carried::Now(reply, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Told, End> {
        arrived.result().map(Told::Value)
    }
}
