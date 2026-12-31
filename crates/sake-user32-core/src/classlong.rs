//! クラスの値と追加のバイトを読み書きする関数: `GetClassLongA`・`GetClassLongW`・`GetClassWord`・`SetClassWord` と、`SetClassLong` の
//! 読み書きの規則。
//!
//! Windows 実機 (guest/classlong.golden、CI の windows-2025) で測った規則:
//! - 0 以上の番号は追加のバイトの位置で、語が収まれば読み書きする (端数の位置でもよい)。外は `ERROR_INVALID_INDEX` で 0。
//! - -34 から -1 の番号のうち、名前の無いものは読めばアトムで、書けば `ERROR_INVALID_INDEX`。-35 以下はどちらも `ERROR_INVALID_INDEX`。
//! - `GCL_CBCLSEXTRA` と `GCW_ATOM` は、`SetClassLong` では `ERROR_INVALID_PARAMETER` で 0。16 ビットの関数の負の番号は、`GetClassWord` の
//!   `GCW_ATOM` だけが読めて、他は `ERROR_INVALID_INDEX`。
//! - 他の番号は前の値を返して替え、最後のエラーを変えない。替えた手続き・ウィンドウの追加のバイト数は後に作るウィンドウだけに効く。替えたモジュールで `GetClassInfoA` がクラスを見つける。
//! - デスクトップは読めて、書けば `ERROR_ACCESS_DENIED`、無いウィンドウは `ERROR_INVALID_WINDOW_HANDLE` で、どちらも 0。

#[cfg(kani)]
mod proofs;
pub mod set;
#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_kernel32_core::encoding::Encoding;
use sake_num::{Absent, OrAbsent};
use sake_ordered::BTreeMap;
use sake_pe::Key;
use sake_winapi::args::{Hwnd, Index, Number};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use crate::cases::User32Case;
use crate::classes::{Class, ClassExtra, EXTRA_LIMIT, MenuName, STYLES_WITHOUT_DC, Small};
use crate::desktop_window::DESKTOP_ATOM;
use crate::window::DESKTOP;
use crate::stray::{Strays, missing};
use crate::windows::Windows;

/// 処理の関数に貸す状態。
pub struct View<'a> {
    /// ウィンドウ。
    pub windows: &'a Windows,
    /// 登録したクラス (アトムの順)。
    pub classes: &'a mut BTreeMap<u16, Class>,
    /// クラスの追加のバイト。
    pub extras: &'a mut BTreeMap<u16, ClassExtra>,
    /// 表に無いハンドル。
    pub strays: Strays<'a>,
    /// `IDC_ARROW` のハンドル。
    pub arrow: u32,
}

/// 番号の指すクラスの値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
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
#[must_use]
pub const fn field(index: u32) -> Field {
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
pub type Looked = Result<u32, WinError>;

/// デスクトップのクラスの値。
///
/// # 契約
/// - 拒む: モジュールと手続き (Windows の内部の番地) と `Internal` は、その場合
/// - 後: 様式は CS_DBLCLKS、ブラシは COLOR_BACKGROUND + 1、カーソルは IDC_ARROW、アトムは 0x8001、アイコン・メニュー・追加のバイト数は 0、0 以上の位置と `Outside` は ERROR_INVALID_INDEX @test(sake::guests classlong::the_default_host_matches_windows)
const fn desktop_value(field: Field, arrow: u32) -> Result<Looked, User32Case> {
    Ok(match field {
        Field::MenuName | Field::Icon | Field::SmallIcon | Field::WindowExtra | Field::ClassExtra => Ok(0),
        Field::Background => Ok(DESKTOP_BRUSH),
        Field::Cursor => Ok(arrow),
        Field::Style => Ok(CS_DBLCLKS),
        Field::Atom | Field::Unnamed => Ok(DESKTOP_ATOM),
        Field::Module | Field::Proc | Field::Internal => return Err(User32Case::OtherClassIndex),
        Field::Extra(_) | Field::Outside => Err(WinError::INVALID_INDEX),
    })
}

/// COLOR_BACKGROUND + 1。
const DESKTOP_BRUSH: u32 = 2;
/// CS_DBLCLKS。
const CS_DBLCLKS: u32 = 8;

/// クラス `class` (追加のバイト `extra`) の値 `field` を、文字種 `encoding` の関数で読んだ答え。
///
/// # 契約
/// - 拒む: システムのクラスのアイコン・様式・アトムの他の値、名前の文字列のメニュー、大きいアイコンから作った小さいアイコン、クラスと文字種の違う関数の手続き、`Internal` は、その場合
/// - 後: クラスの値。追加のバイトに収まらない位置と `Outside` は ERROR_INVALID_INDEX @test(sake::guests classlong::the_default_host_matches_windows)
pub fn value(class: &Class, extra: Option<&ClassExtra>, encoding: Encoding, field: Field) -> Result<Looked, User32Case> {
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
        Field::Icon => class.icons.big,
        Field::SmallIcon => match class.icons.small {
            Small::Given(handle) => handle,
            Small::Missing | Small::Made if class.icons.big == 0 => 0,
            Small::Missing | Small::Made => return Err(User32Case::MadeSmallIconHandle),
        },
        Field::Module => class.instance,
        Field::WindowExtra => class.window_extra,
        Field::ClassExtra => extra.map(ClassExtra::length).absent(Absent::NotFound, 0),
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

/// アイコンと追加のバイトの他の、書ける値 `field` を `new` に替える。
///
/// # 契約
/// - 前: [`value`] が値を返した `field` で、アイコンでも追加のバイトでもない @caller
/// - 拒む: 名前の文字列のメニュー、1024 を超えるウィンドウの追加のバイト数、今か新しい様式に [`STYLES_WITHOUT_DC`] の他の印があるものは、その場合
/// - 後: その値だけが `new` になる @test(sake::guests classlong::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Class, (Field, u32)) -> Result<(), User32Case>)]
pub fn store(class: &mut Class, (field, new): (Field, u32)) -> Result<(), User32Case> {
    match field {
        Field::MenuName => {
            let id = u16::try_from(new).map_err(|_| User32Case::ClassMenuNamePointer)?;
            class.menu_name = (id != 0).then_some(MenuName::Key(Key::Id(id)));
        }
        Field::Background => class.background = new,
        Field::Cursor => class.cursor = new,
        Field::Module => class.instance = new,
        Field::WindowExtra if new > EXTRA_LIMIT => return Err(User32Case::WindowExtraOver1024),
        Field::WindowExtra => class.window_extra = new,
        Field::Proc => class.proc_addr = new,
        Field::Style if (class.style ^ new) & crate::styles::CS_PARENTDC != 0 || (class.style | new) & !(STYLES_WITHOUT_DC | crate::styles::CS_PARENTDC) != 0 => return Err(User32Case::UnmeasuredClassStyle),
        Field::Style => class.style = new,
        Field::Icon | Field::SmallIcon | Field::ClassExtra | Field::Atom | Field::Unnamed | Field::Internal | Field::Extra(_) | Field::Outside => {}
    }
    Ok(())
}

impl View<'_> {
    /// `hwnd` のクラスと追加のバイト。無いウィンドウは `None`。
    fn class_of(&mut self, hwnd: Hwnd) -> Result<Option<(&mut Class, Option<&mut ClassExtra>)>, Halt> {
        let Some(atom) = self.windows.get(&hwnd).map(|window| window.atom) else { return Ok(None) };
        let class = self.classes.get_mut(&atom).ok_or(refused(User32Case::WindowWithoutClass))?;
        Ok(Some((class, self.extras.get_mut(&atom))))
    }

    fn get_long(&mut self, encoding: Encoding, (hwnd, index): (Hwnd, Index)) -> Result<Answer, Halt> {
        let looked = if hwnd.0 == DESKTOP {
            desktop_value(field(index.0), self.arrow)
        } else {
            let Some((class, extra)) = self.class_of(hwnd)? else { return missing(&self.strays, hwnd, 0) };
            value(class, extra.as_deref(), encoding, field(index.0))
        };
        Ok(replied(looked.map_err(refused)?))
    }

    fn word(&mut self, (hwnd, index): (Hwnd, Index), new: Option<u16>) -> Result<Answer, Halt> {
        let field = field(index.0);
        let reads_atom = field == Field::Atom && new.is_none();
        let looked = if hwnd.0 == DESKTOP {
            match new {
                Some(_) => Err(WinError::ACCESS_DENIED),
                None if reads_atom => Ok(DESKTOP_ATOM),
                None => Err(WinError::INVALID_INDEX),
            }
        } else {
            let Some((class, extra)) = self.class_of(hwnd)? else { return missing(&self.strays, hwnd, 0) };
            if let Field::Extra(offset) = field {
                if class.instance == 0 {
                    return Err(refused(User32Case::OtherClassIndex));
                }
                extra.and_then(|extra| extra.word(offset, new)).ok_or(WinError::INVALID_INDEX)
            } else if reads_atom {
                Ok(u32::from(class.atom))
            } else {
                Err(WinError::INVALID_INDEX)
            }
        };
        Ok(replied(looked))
    }
}

fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// 値ならそのまま (最後のエラーは変えない)、エラーならそれを付けて 0。
const fn replied(looked: Looked) -> Answer {
    match looked {
        Ok(value) => Answer::new(value),
        Err(error) => Answer::fail(error, 0),
    }
}

/// `GetClassLongA`。
///
/// # Errors
///
/// 扱わないクラスの値。
///
/// # 契約
/// - 後: クラスの値 (デスクトップは決まった値) @test(a_class_long_follows_its_field) @test(sake::guests classlong::the_default_host_matches_windows)
pub fn get_class_long_a(mut view: View<'_>, args: (Hwnd, Index)) -> Result<Answer, Halt> {
    view.get_long(Encoding::Ansi, args)
}

/// `GetClassLongW`。
///
/// # Errors
///
/// 扱わないクラスの値。
///
/// # 契約
/// - 後: [`get_class_long_a`] の W 版 @test(a_class_long_follows_its_field) @test(sake::guests classlong::the_default_host_matches_windows)
pub fn get_class_long_w(mut view: View<'_>, args: (Hwnd, Index)) -> Result<Answer, Halt> {
    view.get_long(Encoding::Wide, args)
}

/// `GetClassWord`。
///
/// # Errors
///
/// システムのクラスの追加のバイト。
///
/// # 契約
/// - 後: 語。読むときの `GCW_ATOM` はアトム。他の負の番号と収まらない位置は `ERROR_INVALID_INDEX` で 0 @test(a_class_word_is_exchanged) @test(sake::guests classlong::the_default_host_matches_windows)
pub fn get_class_word(mut view: View<'_>, args: (Hwnd, Index)) -> Result<Answer, Halt> {
    view.word(args, None)
}

/// `SetClassWord`。
///
/// # Errors
///
/// システムのクラスの追加のバイト。
///
/// # 契約
/// - 後: 下の 16 ビットに替えて前の語を返す。デスクトップは `ERROR_ACCESS_DENIED` で 0 @test(a_class_word_is_exchanged) @test(sake::guests classlong::the_default_host_matches_windows)
pub fn set_class_word(mut view: View<'_>, (hwnd, index, value): (Hwnd, Index, Number)) -> Result<Answer, Halt> {
    let [low, high, ..] = value.0.to_le_bytes();
    view.word((hwnd, index), Some(u16::from_le_bytes([low, high])))
}
