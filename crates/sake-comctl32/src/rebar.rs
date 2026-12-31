//! ReBarWindow32 の頼みの運び方。手続きの扱いは [`sake_comctl32_core::rebar::calls`] が持つ。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_comctl32_core::rebar::calls::{Rebars, Request, Seen, Told};
use sake_comctl32_core::rebar::paint::{Fill, Shade};
use sake_comctl32_core::rebar::{Styles, added};
use sake_gdi32::Gdi;
use sake_gdi32::look::Op;
use sake_gdi32::surface::Rgb;
use sake_save::Save;
use sake_user32::controls::Adoption;
use sake_user32::syscolor::system_color;
use sake_user32::{Family, User};
use sake_winapi::args::Hwnd;
use sake_winapi::guest::Guest;

use crate::cases::Comctl32Case;
use crate::{Comctl32, needs};

const API: &str = "RebarProc";
/// 版 6 の地と線の色。
const PAPER: Rgb = Rgb { red: 0xFF, green: 0xFF, blue: 0xFF };
const FAINT: Rgb = Rgb { red: 0xDC, green: 0xDC, blue: 0xDC };
const DARK: Rgb = Rgb { red: 0xB4, green: 0xB4, blue: 0xB4 };
const LIGHT: Rgb = Rgb { red: 0xF4, green: 0xF7, blue: 0xFC };

/// 手続きの借りるもの。
pub(crate) fn rebars<'a>(ctx: &'a mut Ctx<'_, '_, Comctl32>) -> Rebars<'a> {
    let process = ctx.process();
    let (own, _, _, env) = ctx.layers();
    Rebars { guest: Guest::new(env, process), bars: &mut own.rebars }
}

/// 子のウィンドウ `hwnd` の様子。
fn seen(ctx: &Ctx<'_, '_, Comctl32>, hwnd: Hwnd) -> Option<Seen> {
    let window = ctx.under().user.window(hwnd.0)?;
    let Family::Child { parent, id } = window.family else {
        return None;
    };
    Some(Seen { style: window.style, window: window.window, parent, id })
}

/// 色の番号の色。
fn color(shade: Shade) -> Rgb {
    match shade {
        Shade::Face => system_color(15),
        Shade::Shadow => system_color(16),
        Shade::Highlight => system_color(20),
        Shade::Paper => PAPER,
        Shade::Faint => FAINT,
        Shade::Dark => DARK,
        Shade::Light => LIGHT,
    }
}

/// DC `dc` を `fills` で塗る。
///
/// # 契約
/// - 拒む: DC でないハンドルなら `End`
/// - 後: 地と線を DC に描く @test(sake::guests rebarpaint::the_default_host_matches_windows) @test(sake::guests rebarpaint6::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描く途中の失敗
fn draw(ctx: &mut Ctx<'_, '_, Comctl32>, dc: u32, fills: Vec<Fill>) -> Result<(), End> {
    let mut ops = Vec::with_capacity(fills.len());
    for Fill { rect, shade } in fills {
        let area = sake_gdi32::look::device(&ctx.on::<Gdi>(), API, dc, [rect.left, rect.top, rect.right, rect.bottom])?;
        ops.push(Op::Fill(area, color(shade)));
    }
    sake_gdi32::look::draw(&mut ctx.on::<Gdi>(), API, dc, &ops)?;
    Ok(())
}

impl Carry<Comctl32> for Request {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Comctl32>, keep: Keep<N>) -> Result<Carried<Told, N>, End> {
        let reply = match self {
            Self::Seen(hwnd) => Told::Seen(seen(ctx, hwnd)),
            Self::Version6 => Told::Yes(needs::is_version6(ctx)?),
            Self::Restyle { hwnd, created, kept } => Told::Yes(sake_user32::controls::restyle(&mut ctx.on::<User>(), hwnd.0, |window, ex_style| (added(Styles { window, created, kept }), ex_style))),
            Self::Parent(hwnd) => Told::Parent(match ctx.under().user.window(hwnd.0).map(|window| window.family) {
                Some(Family::Child { parent, .. }) => Some(parent),
                Some(Family::Top | Family::Owned { .. }) | None => None,
            }),
            Self::ComboBox(hwnd) => Told::Yes(ctx.dll().comboexes.contains_key(&hwnd.0)),
            Self::Adopt { child, parent } => {
                sake_user32::controls::adopt(&mut ctx.on::<User>(), Adoption { child: sake::win::args::Hwnd(child.0), parent: sake::win::args::Hwnd(parent.0) })?;
                Told::Done
            }
            Self::Client(hwnd) => Told::Client(ctx.under().user.window(hwnd.0).map(|window| crate::status::extent(window.client()))),
            Self::Call(function, args) => {
                return needs::call_user32(ctx, function.name(), args, keep);
            }
            Self::Block(bytes) => Told::Value(crate::sheet::block_of(ctx, API, &bytes)?),
            Self::Return(block) => {
                if !ctx.heap_free(block) {
                    return Err(unsupported(API, Comctl32Case::OutOfHeap));
                }
                Told::Done
            }
            Self::Frame { hwnd, fills } => {
                let fills: Vec<_> = fills.into_iter().map(|Fill { rect, shade }| (rect, color(shade))).collect();
                sake_user32::controls::fill_outside(&mut ctx.on::<User>(), sake::win::args::Hwnd(hwnd.0), &fills)?;
                Told::Done
            }
            Self::Draw { dc, fills } => {
                draw(ctx, dc, fills)?;
                Told::Done
            }
        };
        Ok(Carried::Now(reply, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Told, End> {
        needs::returned(arrived).map(Told::Value)
    }
}
