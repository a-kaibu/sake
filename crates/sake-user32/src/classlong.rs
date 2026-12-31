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

use sake::win::args::{Index, WindowWord};
use super::class::icon;
use sake_user32_core::classlong::{self, Field, Looked, field, store, value};
use sake_user32_core::stray::Strays;
use sake_user32_core::classes::ClassExtra;
use super::{Class, Encoding, Hwnd, User, desktop, icons, imewnd};
use sake::end::End;
use sake::win::api::{Api, unsupported};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::{Reply, state};

/// 実装している関数。
pub static APIS: [Api; 6] = [
    row!(User32, "GetClassLongA", narrow pure(view) classlong::get_class_long_a, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "GetClassLongW", narrow pure(view) classlong::get_class_long_w, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "SetClassLongA", set_class_long_a),
    row!(User32, "SetClassLongW", set_class_long_w),
    row!(User32, "GetClassWord", narrow pure(view) classlong::get_class_word, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "SetClassWord", narrow pure(view) classlong::set_class_word, crate::frame::FirstUse::UNMEASURED),
];

/// 答えを関数の返事にする。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 値ならそのまま (最後のエラーは変えない)、エラーならそれを付けて 0 @test(sake::guests classlong::the_default_host_matches_windows)
fn reply(ctx: &mut Ctx<'_, '_, User>, answer: Looked) -> Result<Reply, End> {
    match answer {
        Ok(value) => Ok(Reply::Return(value)),
        Err(error) => ctx.fail(error, 0),
    }
}

/// `hwnd` のクラスと追加のバイトを借りる。
///
/// # 契約
/// - 拒む: クラスの表に無いアトムなら `Unsupported`、無いウィンドウは `None`
/// - 後: ウィンドウのクラスと、その追加のバイト @test(sake::guests classlong::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<Option<(&mut Class, Option<&mut ClassExtra>)>, End>)]
fn class_of<'c>(ctx: &'c mut Ctx<'_, '_, User>, api: &'static str, hwnd: u32) -> Result<Option<(&'c mut Class, Option<&'c mut ClassExtra>)>, End> {
    let Some(atom) = ctx.dll().windows.get(&Hwnd(hwnd)).map(|window| window.atom) else { return Ok(None) };
    let local = &mut ctx.dll_mut().local;
    let class = local.classes.get_mut(&atom).ok_or(unsupported(api, User32Case::WindowWithoutClass))?;
    Ok(Some((class, local.class_bytes.get_mut(&atom))))
}

/// 文字種 `encoding` の SetClassLong。
///
/// # 契約
/// - 拒む: [`value`] の拒む値の書き換え、名前の文字列のメニュー、1024 を超えるウィンドウの追加のバイト数、今か新しい様式に [`STYLES_WITHOUT_DC`] と CS_PARENTDC の他の印があるか CS_PARENTDC を付け外すもの、[`set_icon`] の拒むものなら `Unsupported`
/// - 後: 前の値を返して替え、最後のエラーは変えない (アイコンは [`set_icon`])。GCL_CBCLSEXTRA と GCW_ATOM は ERROR_INVALID_PARAMETER、名前の無い番号・追加のバイトに収まらない位置・`Outside` は ERROR_INVALID_INDEX、デスクトップは ERROR_ACCESS_DENIED、無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 @test(sake::guests classlong::the_default_host_matches_windows) @test(sake::guests classstyle::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Encoding, (Hwnd, Index, WindowWord)) -> Result<Reply, End>)]
fn set_long(ctx: &mut Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, (hwnd, index, new): (Hwnd, Index, WindowWord)) -> Result<Reply, End> {
    if hwnd.0 == desktop::DESKTOP {
        return ctx.fail(WinError::ACCESS_DENIED, 0);
    }
    let field = field(index.0);
    let Some((class, extra)) = class_of(ctx, api, hwnd.0)? else { return imewnd::missing(ctx, hwnd.0, crate::imewnd::Answer(0)) };
    let answer = match field {
        Field::Icon => return set_icon(ctx, api, hwnd.0, icon::Slot::Big, new.0),
        Field::SmallIcon => return set_icon(ctx, api, hwnd.0, icon::Slot::Small, new.0),
        Field::ClassExtra | Field::Atom => Err(WinError::INVALID_PARAMETER),
        Field::Unnamed => Err(WinError::INVALID_INDEX),
        Field::MenuName | Field::Background | Field::Cursor | Field::Module | Field::WindowExtra | Field::Proc | Field::Style | Field::Internal | Field::Extra(_) | Field::Outside => {
            let answer = value(class, extra.as_deref(), encoding, field).map_err(|case| unsupported(api, case))?;
            match (field, extra) {
                (Field::Extra(offset), Some(extra)) => extra.set_long(offset, new.0.to_le_bytes()),
                _ if answer.is_ok() => store(class, (field, new.0)).map_err(|case| unsupported(api, case))?,
                _ => {}
            }
            answer
        }
    };
    reply(ctx, answer)
}

/// クラスのアイコン `slot` を `new` に替える。
///
/// # 契約
/// - 前: `hwnd` は在るウィンドウ @caller
/// - 拒む: システムのクラスの小さいアイコン、[`icon::replace`] の拒むものなら `Unsupported`
/// - 後: [`icon::replace`] の前のアイコンを返し、小さいアイコンを作り直せばその最後のエラーにする @test(sake::guests classicon::the_default_host_matches_windows) @test(sake::guests classlong::the_default_host_matches_windows) @test(sake::translated guest::delphiapp::the_translated_run_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32, icon::Slot, u32) -> Result<Reply, End>)]
fn set_icon(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: u32, slot: icon::Slot, new: u32) -> Result<Reply, End> {
    let (class, _) = class_of(ctx, api, hwnd)?.ok_or(state("アイコンを替えるクラスが無い"))?;
    if slot == icon::Slot::Small && class.instance == 0 {
        return Err(unsupported(api, User32Case::OtherClassIndex));
    }
    let atom = class.atom;
    let (old, error) = icon::replace(ctx.dll_mut(), atom, slot, new).map_err(|case| unsupported(api, case))?;
    match error {
        Some(error) => ctx.fail(error, old),
        None => Ok(Reply::Return(old)),
    }
}

/// # 契約
/// - 拒む: [`set_long`] の拒むもの
/// - 後: [`set_long`] の A 版 @test(sake::guests classlong::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`set_long`] の失敗
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Index, WindowWord)) -> Result<Reply, End>)]
fn set_class_long_a(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, Index, WindowWord)) -> Result<Reply, End> {
    set_long(ctx, "SetClassLongA", Encoding::Ansi, args)
}

/// # 契約
/// - 拒む: [`set_long`] の拒むもの
/// - 後: [`set_long`] の W 版 @test(sake::guests classlong::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`set_long`] の失敗
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Index, WindowWord)) -> Result<Reply, End>)]
fn set_class_long_w(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, Index, WindowWord)) -> Result<Reply, End> {
    set_long(ctx, "SetClassLongW", Encoding::Wide, args)
}

/// クラスの値の関数の借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> classlong::View<'a> {
    let arrow = icons::system_cursor(IDC_ARROW);
    let User { windows, local, inherited, ime_windows, .. } = ctx.dll_mut();
    classlong::View { windows, classes: &mut local.classes, extras: &mut local.class_bytes, strays: Strays { combo: inherited, ime: ime_windows }, arrow }
}
/// IDC_ARROW。
const IDC_ARROW: u32 = 32512;
