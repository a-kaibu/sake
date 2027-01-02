//! `UnregisterClassA` と `UnregisterClassW`。

#[cfg(test)]
mod tests;

use sake_winapi::encoding::Letters;
use sake_core::end::Case;
use sake_ordered::BTreeMap;
use sake_winapi::args::Hinstance;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::User32Case;
use crate::classes::{Class, ClassExtra};
use crate::{classscope, names};

/// クラスの分け合う DC。
pub trait SharedDcs {
    /// クラス `atom` の分け合う DC を渡しているか。
    fn shares(&self, atom: u16) -> bool;
}

/// 処理の関数に貸す状態。
pub struct View<'a> {
    /// 登録したクラス (アトムの順)。
    pub classes: &'a mut BTreeMap<u16, Class>,
    /// クラスの追加のバイト。
    pub extras: &'a mut BTreeMap<u16, ClassExtra>,
    /// 渡した DC。
    pub dcs: &'a dyn SharedDcs,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 名前かアトムのクラスを消す。クラスを登録した文字種は問わない。
///
/// # Errors
///
/// 名前を読めないか、CS_CLASSDC の DC を分け合うクラス。
///
/// # 契約
/// - 拒む: 名前を読めないか、分け合う DC のあるクラス
/// - 後: 名前が無ければ ERROR_CLASS_DOES_NOT_EXIST、アトムが無ければ ERROR_INVALID_HANDLE、ウィンドウが残っていれば ERROR_CLASS_HAS_WINDOWS で FALSE。他はクラスと追加のバイトを消して TRUE @test(only_an_unused_class_is_removed) @test(sake::guests wclass::the_default_host_matches_windows)
pub fn unregister_class<L: Letters>(mut view: View<'_>, (asked, instance): (Va, Hinstance)) -> Result<Answer, Halt> {
    let (found, missing) = match names::class_name::<L>(&mut view.guest, asked)? {
        Ok(mut text) => {
            text.make_ascii_uppercase();
            (classscope::named(view.classes, &text, instance.0), WinError::CLASS_DOES_NOT_EXIST)
        }
        Err(atom) => (classscope::atomic(view.classes, atom, instance.0), WinError::INVALID_HANDLE),
    };
    let Some((atom, class)) = found.and_then(|atom| view.classes.get(&atom).map(|class| (atom, class))) else {
        return Ok(Answer::fail(missing, 0));
    };
    if class.windows.alive() {
        return Ok(Answer::fail(WinError::CLASS_HAS_WINDOWS, 0));
    }
    if view.dcs.shares(atom) {
        return Err(Halt::Refused(Case::from(User32Case::ClassDcUnregister)));
    }
    view.classes.remove(&atom);
    view.extras.remove(&atom);
    Ok(Answer::new(1))
}
