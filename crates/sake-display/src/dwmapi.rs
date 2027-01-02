//! dwmapi (デスクトップの合成) の関数の表。処理は [`sake_user32_core::dwm`]。

use sake::win::api::{Api, api};
use sake::win::ctx::{Ctx, Holds};
use sake::end::End;
use sake::win::Reply;
use sake::win::step::{Guest, concluded, guest};
use sake_save::Save;
use sake_winapi::args::{DataLength, EnumNumber, Hwnd};
use sake_winapi::guest::Va;
use sake_user32::User;
use sake_user32::desk::Desk;
use sake_user32_core::dwm::{
    Composition, Framed, def_window_proc, enable_blur, enable_composition, extend_frame, flush, get_colorization_color, get_window_attribute, invalidate_iconic, is_composition_enabled, set_window_attribute,
};

/// dwmapi の状態 (プロセスごと。`sake_windows::leaves` が持つ)。
#[derive(Debug, Default, Save)]
pub struct Dwmapi(Composition);

sake::win::leaf::leaf!(Dwmapi, Dwmapi, over Desk);

impl sake::win::ctx::SetsLastError for Dwmapi {}

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

/// 窓の枠の関数。
static APIS: [Api; 10] = [
    api!(Dwmapi, "DwmSetWindowAttribute", portable set),
    api!(Dwmapi, "DwmGetWindowAttribute", pure(framed) get_window_attribute),
    api!(Dwmapi, "DwmIsCompositionEnabled", pure(framed) is_composition_enabled),
    api!(Dwmapi, "DwmExtendFrameIntoClientArea", pure(framed) extend_frame),
    api!(Dwmapi, "DwmEnableBlurBehindWindow", pure(framed) enable_blur),
    api!(Dwmapi, "DwmDefWindowProc", pure(framed) def_window_proc),
    api!(Dwmapi, "DwmEnableComposition", pure(framed) enable_composition),
    api!(Dwmapi, "DwmFlush", pure(framed) flush),
    api!(Dwmapi, "DwmInvalidateIconicBitmaps", pure(framed) invalidate_iconic),
    api!(Dwmapi, "DwmGetColorizationColor", pure(guest::<Dwmapi>) get_colorization_color),
];

/// DwmSetWindowAttribute。隠し方が変われば画面を見せ直す。
///
/// # 契約
/// - 拒む: [`set_window_attribute`] の拒む使い方
/// - 後: [`set_window_attribute`] の答え @test(sake::guests cloak::the_default_host_matches_windows)
fn set(ctx: &mut Ctx<'_, '_, Dwmapi>, args: (Hwnd, EnumNumber, Va, DataLength)) -> Result<Reply, End> {
    let outcome = set_window_attribute(framed(ctx), args);
    let (_, desk, _, env) = ctx.layers();
    let (user, gdi) = Holds::<User>::part(desk);
    user.windows.show_veils(&mut gdi.windows, &mut env.viewer());
    concluded(ctx, "DwmSetWindowAttribute", outcome)
}

/// 窓の枠の関数が借りる状態。
fn framed<'a>(ctx: &'a mut Ctx<'_, '_, Dwmapi>) -> Framed<'a> {
    let process = ctx.process();
    let (dwm, desk, _, env) = ctx.layers();
    let (user, _) = Holds::<User>::part(desk);
    Framed { composition: &mut dwm.0, windows: &mut user.windows, guest: Guest::new(env, process) }
}
