//! ToolbarWindow32 と CreateToolbarEx の頼みの運び方。手続きの扱いは [`sake_comctl32_core::toolbar::calls`] が持つ。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, Dll, api};
use sake::win::ctx::Ctx;
use sake::win::kernel32::codepage;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_comctl32_core::outside::Library;
use sake_comctl32_core::toolbar::calls::{Bars, CreateToolbarEx, Request, Seen, Told};
use sake_comctl32_core::toolbar::{Label, Styles, added};
use sake_gdi32::Hgdi;
use sake_save::Save;
use sake_user32::User;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::Guest;

use crate::{Comctl32, needs};

mod draw;

const API: &str = "ToolbarProc";

/// comctl32 の帯の関数。
pub(crate) static APIS: [Api; 1] = [api!(Comctl32, "CreateToolbarEx", narrow step(bars) CreateToolbarEx)];

/// 手続きの借りるもの。
pub(crate) fn bars<'a>(ctx: &'a mut Ctx<'_, '_, Comctl32>) -> Bars<'a> {
    let process = ctx.process();
    let (own, _, _, env) = ctx.layers();
    Bars { guest: Guest::new(env, process), bars: &mut own.toolbars }
}

/// ウィンドウ `hwnd` の様子。
fn seen(ctx: &Ctx<'_, '_, Comctl32>, hwnd: Hwnd) -> Option<Seen> {
    let window = ctx.under().user.window(hwnd.0)?;
    let parent = match window.family {
        sake_user32::Family::Child { parent, .. } => Some(Hwnd(parent.0)),
        sake_user32::Family::Top | sake_user32::Family::Owned { .. } => None,
    };
    Some(Seen { style: window.style, window: window.window, parent })
}

/// 子のウィンドウの様式に帯の様式を足して、親と足す前の様式を返す。
fn restyle(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: Hwnd, own: u32, created: u32) -> Option<(Hwnd, u32)> {
    let window = ctx.under_mut().user.windows.get_mut(sake::win::args::Hwnd(hwnd.0))?;
    let before = window.style;
    window.style = added(Styles { window: before, own, created });
    match window.family {
        sake_user32::Family::Child { parent, .. } => Some((Hwnd(parent.0), before)),
        sake_user32::Family::Top | sake_user32::Family::Owned { .. } => None,
    }
}

/// UTF-16 の文字を ANSI にして `font` で測る。ANSI にできない文字は `None`。
fn measure(ctx: &mut Ctx<'_, '_, Comctl32>, font: u32, units: &[u16]) -> Result<Option<Label>, End> {
    let Some(text) = codepage::ansi(units, ctx.core().code_page) else {
        return Ok(None);
    };
    let (width, height) = sake_user32::controls::size(&mut ctx.on::<User>(), API, Hgdi(font), &text)?;
    Ok(Some(Label { text, size: sake_geom::Size { width, height } }))
}

impl Carry<Comctl32> for Request {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Comctl32>, keep: Keep<N>) -> Result<Carried<Told, N>, End> {
        let reply = match self {
            Self::Seen(hwnd) => Told::Seen(seen(ctx, hwnd)),
            Self::Client(hwnd) => Told::Client(sake_user32::screen::client_size(&ctx.under().user, sake::win::args::Hwnd(hwnd.0))),
            Self::Version6 => Told::Version6(needs::is_version6(ctx)?),
            Self::Restyle { hwnd, own, created } => Told::Restyled(restyle(ctx, hwnd, own, created)),
            Self::CreateFont => Told::Value(sake_user32::controls::create(&mut ctx.on::<User>())?.0),
            Self::DeleteFont(font) => {
                sake_user32::controls::delete(&mut ctx.on::<User>(), Hgdi(font));
                Told::Done
            }
            Self::Measure { font, units } => Told::Label(measure(ctx, font, &units)?),
            Self::ImageSize(list) => Told::ImageSize(crate::imagelist::image_size(ctx.dll(), list)),
            Self::Atom => Told::Value(u32::from(sake_user32::controls::toolbar_atom(&mut ctx.on::<User>())?)),
            Self::Call(function, args) => {
                let dll = match function.library() {
                    Library::User32 => Dll::User32,
                    Library::Gdi32 => Dll::Gdi32,
                    Library::Uxtheme => Dll::Uxtheme,
                    Library::Sakeuser32 => Dll::Sakeuser32,
                            Library::Comctl32 => Dll::Comctl32,
                };
                return needs::call(ctx, (dll, function.name()), args, keep);
            }
            Self::Divider(hwnd, lines) => {
                draw::divider(ctx, hwnd, lines)?;
                Told::Done
            }
            Self::Face { dc, rect } => {
                draw::face(ctx, dc, rect)?;
                Told::Done
            }
            Self::Paint { dc, font, images, draws, texts } => {
                draw::painted(ctx, (dc, font, images), draws, &texts)?;
                Told::Done
            }
            Self::Allocate(bytes) => Told::Block(ctx.heap_alloc(bytes)?),
            Self::Release(block) => Told::Freed(ctx.heap_free(block)),
        };
        Ok(Carried::Now(reply, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Told, End> {
        needs::returned(arrived).map(Told::Value)
    }
}
