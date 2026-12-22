//! クラスの値と追加のバイトを読み書きする関数: GetClassLongA・GetClassLongW・SetClassLongA・SetClassLongW・GetClassWord・SetClassWord。
//!
//! Windows 実機 (guest/classlong.golden、CI の windows-2025) で測った規則:
//! - 0 以上の番号は追加のバイトの位置で、語が収まれば読み書きする (端数の位置でもよい)。外は ERROR_INVALID_INDEX で 0。
//! - -34 から -1 の番号のうち、名前の無いものは読めばアトムで、書けば ERROR_INVALID_INDEX。-35 以下はどちらも ERROR_INVALID_INDEX。
//! - GCL_CBCLSEXTRA と GCW_ATOM は、SetClassLong では ERROR_INVALID_PARAMETER で 0。16 ビットの関数の負の番号は、GetClassWord の
//!   GCW_ATOM だけが読めて、他は ERROR_INVALID_INDEX。
//! - 他の番号は前の値を返して替え、最後のエラーを変えない。替えた手続き・ウィンドウの追加のバイト数は後に作るウィンドウだけに効く。
//!   替えたモジュールで GetClassInfoA がクラスを見つける。
//! - アイコンは [`super::winicon`] の [`SmallIcon`] と共に決まる ([`big_icon_error`]・[`small_icon_error`])。
//! - デスクトップは読めて、書けば ERROR_ACCESS_DENIED で 0。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0。

use core::mem::replace;

use super::class::{ClassExtra, STYLES_WITHOUT_DC};
use super::rescursor::MenuName;
use super::winicon::SmallIcon;
use super::{Class, Encoding, Hwnd, User, desktop, icons, imewnd};
use crate::end::End;
use crate::pe::Key;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::{Reply, state};

#[cfg(kani)]
mod proofs;

/// 実装している関数。
pub static APIS: [Api; 6] = [
    api!(User32, "GetClassLongA", get_class_long_a),
    api!(User32, "GetClassLongW", get_class_long_w),
    api!(User32, "SetClassLongA", set_class_long_a),
    api!(User32, "SetClassLongW", set_class_long_w),
    api!(User32, "GetClassWord", get_class_word),
    api!(User32, "SetClassWord", set_class_word),
];

/// 番号の指すクラスの値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    /// GCL_MENUNAME。
    MenuName,
    /// GCL_HBRBACKGROUND。
    Background,
    /// GCL_HCURSOR。
    Cursor,
    /// GCL_HICON。
    Icon,
    /// GCL_HICONSM。
    SmallIcon,
    /// GCL_HMODULE。
    Module,
    /// GCL_CBWNDEXTRA。
    WindowExtra,
    /// GCL_CBCLSEXTRA。
    ClassExtra,
    /// GCL_WNDPROC。
    Proc,
    /// GCL_STYLE。
    Style,
    /// GCW_ATOM。
    Atom,
    /// 名前の無い番号 (読めばアトム)。
    Unnamed,
    /// 読めるが意味の分からない Windows の内部の値 (-2・-6・-27)。
    Internal,
    /// 追加のバイトの位置。
    Extra(u32),
    /// どれでもない負の番号。
    Outside,
}

/// 番号 `index` の指す値。
///
/// # 契約
/// - 後: 0 以上は `Extra`、GCL_* と GCW_ATOM はその値、-34 から -1 の残りは -2・-6・-27 が `Internal` で他は `Unnamed`、-35 以下は `Outside` @kani(user_class_fields) @test(sake::guests classlong::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Field)]
const fn field(index: u32) -> Field {
    match index.cast_signed() {
        0.. => Field::Extra(index),
        -8 => Field::MenuName,
        -10 => Field::Background,
        -12 => Field::Cursor,
        -14 => Field::Icon,
        -16 => Field::Module,
        -18 => Field::WindowExtra,
        -20 => Field::ClassExtra,
        -24 => Field::Proc,
        -26 => Field::Style,
        -32 => Field::Atom,
        -34 => Field::SmallIcon,
        -2 | -6 | -27 => Field::Internal,
        -33..=-1 => Field::Unnamed,
        _ => Field::Outside,
    }
}

/// 読み書きの答え: 値か、最後のエラー (値は 0)。
type Answer = Result<u32, WinError>;

/// 答えを関数の返事にする。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 値ならそのまま (最後のエラーは変えない)、エラーならそれを付けて 0 @test(sake::guests classlong::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
fn reply(ctx: &mut Ctx<'_, '_, User>, answer: Answer) -> Result<Reply, End> {
    match answer {
        Ok(value) => Ok(Reply::Return(value)),
        Err(error) => ctx.fail(error, 0),
    }
}

/// デスクトップのクラスの値。
///
/// # 契約
/// - 拒む: モジュールと手続き (Windows の内部の番地) と `Internal` は、その場合
/// - 後: 様式は CS_DBLCLKS、ブラシは COLOR_BACKGROUND + 1、カーソルは IDC_ARROW、アトムは 0x8001、アイコン・メニュー・追加のバイト数は 0、0 以上の位置と `Outside` は ERROR_INVALID_INDEX @test(sake::guests classlong::the_default_host_matches_windows)
fn desktop_value(field: Field) -> Result<Answer, User32Case> {
    Ok(match field {
        Field::MenuName | Field::Icon | Field::SmallIcon | Field::WindowExtra | Field::ClassExtra => Ok(0),
        Field::Background => Ok(DESKTOP_BRUSH),
        Field::Cursor => Ok(icons::system_cursor(IDC_ARROW)),
        Field::Style => Ok(CS_DBLCLKS),
        Field::Atom | Field::Unnamed => Ok(desktop::DESKTOP_ATOM),
        Field::Module | Field::Proc | Field::Internal => return Err(User32Case::OtherClassIndex),
        Field::Extra(_) | Field::Outside => Err(WinError::INVALID_INDEX),
    })
}

/// IDC_ARROW。
const IDC_ARROW: u32 = 32512;
/// COLOR_BACKGROUND + 1。
const DESKTOP_BRUSH: u32 = 2;
/// CS_DBLCLKS。
const CS_DBLCLKS: u32 = 8;

/// クラス `class` (追加のバイト `extra`) の値 `field` を、文字種 `encoding` の関数で読んだ答え。
///
/// # 契約
/// - 拒む: システムのクラスのアイコン・様式・アトムの他の値、名前の文字列のメニュー、大きいアイコンから作った小さいアイコン、クラスと文字種の違う関数の手続き、`Internal` は、その場合
/// - 後: クラスの値。追加のバイトに収まらない位置と `Outside` は ERROR_INVALID_INDEX @test(sake::guests classlong::the_default_host_matches_windows)
///
/// 篩型で絞らない: クラスの値はどの値でも (写すだけ)
#[flux_rs::spec(fn(&Class, Option<&ClassExtra>, Encoding, Field) -> Result<Answer, User32Case>)]
fn value(class: &Class, extra: Option<&ClassExtra>, encoding: Encoding, field: Field) -> Result<Answer, User32Case> {
    if class.instance == 0 && !matches!(field, Field::Icon | Field::Style | Field::Atom | Field::Unnamed | Field::Outside) {
        return Err(User32Case::OtherClassIndex);
    }
    Ok(Ok(match field {
        Field::MenuName => match &class.menu_name {
            None => 0,
            Some(MenuName::Key(Key::Id(id))) => u32::from(*id),
            Some(MenuName::Key(Key::Name(_)) | MenuName::NonAscii(_)) => return Err(User32Case::ClassMenuNamePointer),
        },
        Field::Background => class.background,
        Field::Cursor => class.cursor,
        Field::Icon => class.icon,
        Field::SmallIcon => match class.icon_small {
            SmallIcon::Given(handle) => handle,
            SmallIcon::Absent | SmallIcon::Made if class.icon == 0 => 0,
            SmallIcon::Absent | SmallIcon::Made => return Err(User32Case::MadeSmallIconHandle),
        },
        Field::Module => class.instance,
        Field::WindowExtra => class.window_extra,
        Field::ClassExtra => extra.map_or(0, ClassExtra::length),
        Field::Proc if class.encoding == encoding => class.proc_addr,
        Field::Proc => return Err(User32Case::OtherEncodingProc),
        Field::Style => class.style,
        Field::Atom | Field::Unnamed => u32::from(class.atom),
        Field::Internal => return Err(User32Case::OtherClassIndex),
        Field::Extra(offset) => match extra.and_then(|extra| extra.long(offset)) {
            Some(bytes) => u32::from_le_bytes(bytes),
            None => return Ok(Err(WinError::INVALID_INDEX)),
        },
        Field::Outside => return Ok(Err(WinError::INVALID_INDEX)),
    }))
}

/// `hwnd` のクラスと追加のバイトを借りる。
///
/// # 契約
/// - 拒む: クラスの表に無いアトムなら `Unsupported`、無いウィンドウは `None`
/// - 後: ウィンドウのクラスと、その追加のバイト @test(sake::guests classlong::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<Option<(&mut Class, Option<&mut ClassExtra>)>, End>)]
fn class_of<'c>(ctx: &'c mut Ctx<'_, '_, User>, api: &'static str, hwnd: u32) -> Result<Option<(&'c mut Class, Option<&'c mut ClassExtra>)>, End> {
    let Some(atom) = ctx.dll().windows.get(&Hwnd(hwnd)).map(|window| window.atom) else { return Ok(None) };
    let local = &mut ctx.dll_mut().local;
    let class = local.classes.get_mut(&atom).ok_or(unsupported(api, User32Case::WindowWithoutClass))?;
    Ok(Some((class, local.class_bytes.get_mut(&atom))))
}

/// 文字種 `encoding` の GetClassLong。
///
/// # 契約
/// - 拒む: [`value`]・[`desktop_value`]・[`class_of`] の拒むもの
/// - 後: [`value`] (デスクトップは [`desktop_value`]) の答え @test(sake::guests classlong::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Encoding, (u32, u32)) -> Result<Reply, End>)]
fn get_long(ctx: &mut Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, (hwnd, index): (u32, u32)) -> Result<Reply, End> {
    let answer = if hwnd == desktop::DESKTOP {
        desktop_value(field(index))
    } else {
        let Some((class, extra)) = class_of(ctx, api, hwnd)? else { return imewnd::missing(ctx, hwnd, 0) };
        value(class, extra.as_deref(), encoding, field(index))
    };
    let answer = answer.map_err(|case| unsupported(api, case))?;
    reply(ctx, answer)
}

/// 文字種 `encoding` の SetClassLong。
///
/// # 契約
/// - 拒む: [`value`] の拒む値の書き換え、名前の文字列のメニュー、1024 を超えるウィンドウの追加のバイト数、今か新しい様式に [`STYLES_WITHOUT_DC`] の他の印があるもの、[`set_icon`] の拒むものなら `Unsupported`
/// - 後: 前の値を返して替え、最後のエラーは変えない (アイコンは [`set_icon`])。GCL_CBCLSEXTRA と GCW_ATOM は ERROR_INVALID_PARAMETER、名前の無い番号・追加のバイトに収まらない位置・`Outside` は ERROR_INVALID_INDEX、デスクトップは ERROR_ACCESS_DENIED、無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 @test(sake::guests classlong::the_default_host_matches_windows) @test(sake::guests classstyle::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — アイコンを替えた後、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Encoding, (u32, u32, u32)) -> Result<Reply, End>)]
fn set_long(ctx: &mut Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, (hwnd, index, new): (u32, u32, u32)) -> Result<Reply, End> {
    if hwnd == desktop::DESKTOP {
        return ctx.fail(WinError::ACCESS_DENIED, 0);
    }
    let field = field(index);
    let Some((class, extra)) = class_of(ctx, api, hwnd)? else { return imewnd::missing(ctx, hwnd, 0) };
    let answer = match field {
        Field::Icon | Field::SmallIcon => return set_icon(ctx, api, hwnd, field == Field::SmallIcon, new),
        Field::ClassExtra | Field::Atom => Err(WinError::INVALID_PARAMETER),
        Field::Unnamed => Err(WinError::INVALID_INDEX),
        Field::MenuName | Field::Background | Field::Cursor | Field::Module | Field::WindowExtra | Field::Proc | Field::Style | Field::Internal | Field::Extra(_) | Field::Outside => {
            let answer = value(class, extra.as_deref(), encoding, field).map_err(|case| unsupported(api, case))?;
            match (field, extra) {
                (Field::Extra(offset), Some(extra)) => extra.set_long(offset, new),
                _ if answer.is_ok() => store(class, field, new).map_err(|case| unsupported(api, case))?,
                _ => {}
            }
            answer
        }
    };
    reply(ctx, answer)
}

/// アイコンと追加のバイトの他の、書ける値 `field` を `new` に替える。
///
/// # 契約
/// - 前: [`value`] が値を返した `field` で、アイコンでも追加のバイトでもない @caller
/// - 拒む: 名前の文字列のメニュー、1024 を超えるウィンドウの追加のバイト数、今か新しい様式に [`STYLES_WITHOUT_DC`] の他の印があるものは、その場合
/// - 後: その値だけが `new` になる @test(sake::guests classlong::the_default_host_matches_windows)
/// - 変える: class
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 値はどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut Class, Field, u32) -> Result<(), User32Case>)]
fn store(class: &mut Class, field: Field, new: u32) -> Result<(), User32Case> {
    match field {
        Field::MenuName => {
            let id = u16::try_from(new).map_err(|_| User32Case::ClassMenuNamePointer)?;
            class.menu_name = (id != 0).then_some(MenuName::Key(Key::Id(id)));
        }
        Field::Background => class.background = new,
        Field::Cursor => class.cursor = new,
        Field::Module => class.instance = new,
        Field::WindowExtra if new > super::class::EXTRA_LIMIT => return Err(User32Case::WindowExtraOver1024),
        Field::WindowExtra => class.window_extra = new,
        Field::Proc => class.proc_addr = new,
        Field::Style if (class.style | new) & !STYLES_WITHOUT_DC != 0 => return Err(User32Case::UnmeasuredClassStyle),
        Field::Style => class.style = new,
        Field::Icon | Field::SmallIcon | Field::ClassExtra | Field::Atom | Field::Unnamed | Field::Internal | Field::Extra(_) | Field::Outside => {}
    }
    Ok(())
}

/// クラスの大きいアイコン (`small` なら小さいアイコン) を `new` に替える。
///
/// # 契約
/// - 前: `hwnd` は在るウィンドウ @caller
/// - 拒む: システムのクラスの小さいアイコン、種類を測っていないアイコンなら `Unsupported`
/// - 後: 前の大きいアイコン (`small` なら渡されていた小さいアイコン、無ければ 0) を返す。小さいアイコンを大きいアイコンから作り直せば、その最後のエラーにする ([`super::winicon::ClassIcon::made`]) @test(sake::guests classicon::the_default_host_matches_windows) @test(sake::guests classlong::the_default_host_matches_windows) @test(the_delphiapp_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — アイコンを替えた後、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引いて比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32, bool, u32) -> Result<Reply, End>)]
fn set_icon(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: u32, small: bool, new: u32) -> Result<Reply, End> {
    let (class, _) = class_of(ctx, api, hwnd)?.ok_or(state("アイコンを替えるクラスが無い"))?;
    let (big, given) = (class.icon, class.icon_small);
    if small && class.instance == 0 {
        return Err(unsupported(api, User32Case::OtherClassIndex));
    }
    let kind = super::winicon::class_icon(ctx, api, if small { big } else { new })?;
    let (class, _) = class_of(ctx, api, hwnd)?.ok_or(state("アイコンを替えるクラスが無い"))?;
    let (old, (next, error)) = if small {
        (if let SmallIcon::Given(handle) = given { handle } else { 0 }, SmallIcon::replaced(new, kind))
    } else {
        class.icon_replaced = true;
        (replace(&mut class.icon, new), given.after_big(big, new, kind))
    };
    class.icon_small = next;
    match error {
        Some(error) => ctx.fail(error, old),
        None => Ok(Reply::Return(old)),
    }
}

/// クラスの 16 ビットの語を読み、`new` があれば書き換える。
///
/// # 契約
/// - 拒む: システムのクラスの追加のバイト、[`class_of`] の拒むものなら `Unsupported`、最後のエラーを書けなければ `End`
/// - 後: 前の語。読むときの GCW_ATOM はアトム。他の負の番号と追加のバイトに収まらない位置は ERROR_INVALID_INDEX、デスクトップへの書き込みは ERROR_ACCESS_DENIED、無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 @test(sake::guests classlong::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (u32, u32), Option<u16>) -> Result<Reply, End>)]
fn word(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (hwnd, index): (u32, u32), new: Option<u16>) -> Result<Reply, End> {
    let field = field(index);
    let reads_atom = field == Field::Atom && new.is_none();
    let answer = if hwnd == desktop::DESKTOP {
        match new {
            Some(_) => Err(WinError::ACCESS_DENIED),
            None if reads_atom => Ok(desktop::DESKTOP_ATOM),
            None => Err(WinError::INVALID_INDEX),
        }
    } else {
        let Some((class, extra)) = class_of(ctx, api, hwnd)? else { return imewnd::missing(ctx, hwnd, 0) };
        match field {
            Field::Extra(_) if class.instance == 0 => return Err(unsupported(api, User32Case::OtherClassIndex)),
            Field::Extra(offset) => extra.and_then(|extra| extra.word(offset, new)).ok_or(WinError::INVALID_INDEX),
            _ if reads_atom => Ok(u32::from(class.atom)),
            Field::MenuName | Field::Background | Field::Cursor | Field::Icon | Field::SmallIcon | Field::Module | Field::WindowExtra | Field::ClassExtra
            | Field::Proc | Field::Style | Field::Atom | Field::Unnamed | Field::Internal | Field::Outside => Err(WinError::INVALID_INDEX),
        }
    };
    reply(ctx, answer)
}

/// # 契約
/// - 拒む: [`get_long`] の拒むもの
/// - 後: [`get_long`] の A 版 @test(sake::guests classlong::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`get_long`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_class_long_a(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32)) -> Result<Reply, End> {
    get_long(ctx, "GetClassLongA", Encoding::Ansi, args)
}

/// # 契約
/// - 拒む: [`set_long`] の拒むもの
/// - 後: [`set_long`] の A 版 @test(sake::guests classlong::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`set_long`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn set_class_long_a(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32, u32)) -> Result<Reply, End> {
    set_long(ctx, "SetClassLongA", Encoding::Ansi, args)
}

/// # 契約
/// - 拒む: [`get_long`] の拒むもの
/// - 後: [`get_long`] の W 版 @test(sake::guests classlong::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`get_long`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_class_long_w(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32)) -> Result<Reply, End> {
    get_long(ctx, "GetClassLongW", Encoding::Wide, args)
}

/// # 契約
/// - 拒む: [`set_long`] の拒むもの
/// - 後: [`set_long`] の W 版 @test(sake::guests classlong::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`set_long`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn set_class_long_w(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32, u32)) -> Result<Reply, End> {
    set_long(ctx, "SetClassLongW", Encoding::Wide, args)
}

/// # 契約
/// - 拒む: [`word`] の拒むもの
/// - 後: [`word`] @test(sake::guests classlong::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`word`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_class_word(ctx: &mut Ctx<'_, '_, User>, at: (u32, u32)) -> Result<Reply, End> {
    word(ctx, "GetClassWord", at, None)
}

/// # 契約
/// - 拒む: [`word`] の拒むもの
/// - 後: [`word`] で `value` の下の 16 ビットに替える @test(sake::guests classlong::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`word`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn set_class_word(ctx: &mut Ctx<'_, '_, User>, (hwnd, index, value): (u32, u32, u32)) -> Result<Reply, End> {
    let [low, high, ..] = value.to_le_bytes();
    word(ctx, "SetClassWord", (hwnd, index), Some(u16::from_le_bytes([low, high])))
}
