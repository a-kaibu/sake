//! dwmapi (デスクトップの合成) の関数の表。処理は [`sake_user32_core::dwm`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::{Guest, guest};
use sake_save::Save;
use sake_user32::User;
use sake_user32::desk::Desk;
use sake_user32_core::dwm::{Framed, get_colorization_color, set_window_attribute};

/// dwmapi の状態 (プロセスごと。`sake_windows::leaves` が持つ)。窓の色は利用者の設定で、プロセスの中では変わらないので自分の状態を持たない。
#[derive(Debug, Default, Save)]
pub struct Dwmapi;

sake::win::leaf::leaf!(Dwmapi, Dwmapi, over Desk);

impl sake::win::ctx::SetsLastError for Dwmapi {}

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

/// 窓の枠の関数。
static APIS: [Api; 2] = [
    api!(Dwmapi, "DwmSetWindowAttribute", pure(framed) set_window_attribute),
    api!(Dwmapi, "DwmGetColorizationColor", pure(guest::<Dwmapi>) get_colorization_color),
];

/// 窓の枠の関数が借りる状態。
fn framed<'a>(ctx: &'a mut Ctx<'_, '_, Dwmapi>) -> Framed<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.on::<User>().into_layers();
    Framed { windows: &user.windows, guest: Guest::new(env, process) }
}
