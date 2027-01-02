//! クラスの値と追加のバイトを読み書きする関数: GetClassLongA・GetClassLongW・SetClassLongA・SetClassLongW・GetClassWord・SetClassWord。
//!
//! Windows 実機 (guest/classlong.golden、CI の windows-2025) で測った規則:
//! - 0 以上の番号は追加のバイトの位置で、語が収まれば読み書きする (端数の位置でもよい)。外は ERROR_INVALID_INDEX で 0。
//! - -34 から -1 の番号のうち、名前の無いものは読めばアトムで、書けば ERROR_INVALID_INDEX。-35 以下はどちらも ERROR_INVALID_INDEX。
//! - GCL_CBCLSEXTRA と GCW_ATOM は、SetClassLong では ERROR_INVALID_PARAMETER で 0。16 ビットの関数の負の番号は、GetClassWord の
//!   GCW_ATOM だけが読めて、他は ERROR_INVALID_INDEX。
//! - 他の番号は前の値を返して替え、最後のエラーを変えない。替えた手続き・ウィンドウの追加のバイト数は後に作るウィンドウだけに効く。
//!   替えたモジュールで GetClassInfoA がクラスを見つける。
//! - アイコンは [`icon`] の組として決まる ([`icon::replace`])。
//! - デスクトップは読めて、書けば ERROR_ACCESS_DENIED で 0。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0。

use sake_winapi::args::{Ansi, Wide};
use super::class::icon;
use sake_user32_core::classlong;
use sake_user32_core::classlong::set::{IconChange, SetClassLong};
use sake_user32_core::stray::Strays;
use super::{User, icons};
use sake::end::End;
use sake::win::api::{Api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use core::fmt::Debug;

/// 実装している関数。
pub static APIS: [Api; 6] = [
    row!(User32, "GetClassLongA", narrow pure(view) classlong::get_class_long_a, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "GetClassLongW", narrow pure(view) classlong::get_class_long_w, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "SetClassLongA", narrow step(view) SetClassLong<Ansi>, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "SetClassLongW", narrow step(view) SetClassLong<Wide>, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "GetClassWord", narrow pure(view) classlong::get_class_word, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "SetClassWord", narrow pure(view) classlong::set_class_word, crate::frame::FirstUse::UNMEASURED),
];

impl Carry<User> for IconChange {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<(u32, Option<WinError>), N>, End> {
        let slot = if self.small { icon::Slot::Small } else { icon::Slot::Big };
        let replaced = icon::replace(ctx.dll_mut(), self.atom, slot, self.icon).map_err(|case| unsupported(keep.api(), case))?;
        Ok(Carried::Now(replaced, keep))
    }

    fn received(_: Arrived<'_>) -> Result<(u32, Option<WinError>), End> {
        Err(state("その場で済むアイコンの替えに、済んだ知らせが届いた"))
    }
}

/// クラスの値の関数の借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> classlong::View<'a> {
    let arrow = icons::system_cursor(IDC_ARROW);
    let User { windows, local, inherited, ime_windows, .. } = ctx.dll_mut();
    classlong::View { windows, classes: &mut local.classes, extras: &mut local.class_bytes, strays: Strays { combo: inherited, ime: ime_windows }, arrow }
}
/// IDC_ARROW。
const IDC_ARROW: u32 = 32512;
