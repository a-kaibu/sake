//! `SetClassLongA`・`SetClassLongW`。アイコンの組を替えるのは DLL に尋ねる。
//!
//! Windows 実機 guest/classlong.golden・classicon.golden。

use std::marker::PhantomData;
use sake_winapi::encoding::Letters;
use sake_winapi::args::{Hwnd, Index, WindowWord};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{Field, View, field, refused, replied, store, value};
use crate::cases::User32Case;
use crate::stray::missing;
use crate::window::DESKTOP;

/// クラスのアイコンを替える頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IconChange {
    /// クラスのアトム。
    pub atom: u16,
    /// 小さいアイコンを替える。
    pub small: bool,
    /// 新しいアイコン。
    pub icon: u32,
}

impl Ask for IconChange {
    /// 前のアイコンと、小さいアイコンを作り直したときの最後のエラー。
    type Reply = (u32, Option<WinError>);
}

/// `SetClassLongA` (`L` が [`Ansi`](sake_winapi::args::Ansi)) と `SetClassLongW`。
///
/// # 契約
/// - 拒む: [`value`] の拒む値の書き換え、名前の文字列のメニュー、1024 を超えるウィンドウの追加のバイト数、今か新しい様式に [`crate::classes::STYLES_WITHOUT_DC`] と `CS_PARENTDC` の他の印があるか `CS_PARENTDC` を付け外すもの、システムのクラスの小さいアイコンは止まる
/// - 後: 前の値を返して替え、最後のエラーは変えない (アイコンは DLL に尋ねた答え)。`GCL_CBCLSEXTRA` と `GCW_ATOM` は `ERROR_INVALID_PARAMETER`、名前の無い番号・追加のバイトに収まらない位置・`Outside` は `ERROR_INVALID_INDEX`、デスクトップは `ERROR_ACCESS_DENIED`、無いウィンドウは `ERROR_INVALID_WINDOW_HANDLE` で 0 @test(a_set_class_long_returns_the_previous_value) @test(sake::guests classlong::the_default_host_matches_windows) @test(sake::guests classstyle::the_default_host_matches_windows)
pub struct SetClassLong<L>(PhantomData<L>);

impl<L: Letters> Operation for SetClassLong<L> {
    type Args = (Hwnd, Index, WindowWord);
    type State<'a> = View<'a>;
    type Ask = IconChange;
    type Next = ();

    fn start(mut view: View<'_>, (hwnd, index, new): (Hwnd, Index, WindowWord)) -> Result<Step<IconChange, ()>, Halt> {
        if hwnd.0 == DESKTOP {
            return Ok(Step::Done(Answer::fail(WinError::ACCESS_DENIED, 0)));
        }
        let encoding = L::ENCODING;
        let field = field(index.0);
        let strays = view.strays;
        let Some((class, extra)) = view.class_of(hwnd)? else { return missing(&strays, hwnd, 0).map(Step::Done) };
        let looked = match field {
            Field::Icon | Field::SmallIcon => {
                let small = field == Field::SmallIcon;
                if small && class.instance == 0 {
                    return Err(refused(User32Case::OtherClassIndex));
                }
                return Ok(Step::Ask(IconChange { atom: class.atom, small, icon: new.0 }, ()));
            }
            Field::ClassExtra | Field::Atom => Err(WinError::INVALID_PARAMETER),
            Field::Unnamed => Err(WinError::INVALID_INDEX),
            Field::MenuName | Field::Background | Field::Cursor | Field::Module | Field::WindowExtra | Field::Proc | Field::Style | Field::Internal | Field::Extra(_) | Field::Outside => {
                let looked = value(class, extra.as_deref(), encoding, field).map_err(refused)?;
                match (field, extra) {
                    (Field::Extra(offset), Some(extra)) => extra.set_long(offset, new.0.to_le_bytes()),
                    _ if looked.is_ok() => store(class, (field, new.0)).map_err(refused)?,
                    _ => {}
                }
                looked
            }
        };
        Ok(Step::Done(replied(looked)))
    }

    fn resume(_: View<'_>, (): (), (old, error): (u32, Option<WinError>)) -> Result<Step<IconChange, ()>, Halt> {
        Ok(Step::Done(match error {
            Some(error) => Answer::fail(error, old),
            None => Answer::new(old),
        }))
    }
}
