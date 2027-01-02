//! クラスの照会 (`GetClassInfoA`・`W`・`ExA`・`ExW`)。
//!
//! W の版が照会するのは同じ実行ファイルが登録した通常の W のクラスで、名前が無いときに、コモンコントロール・システム・
//! `RichEdit` のクラスの名前かは DLL に尋ねる。A の版は [`ansi`]。

pub mod ansi;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use core::marker::PhantomData;

use sake_core::end::Case;
use sake_winapi::encoding::Encoding;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_winapi::args::{Hinstance, Wide};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step, refuse_fault};

use super::{Class, ClassExtra, ClassIcons, Small};
use crate::cases::User32Case;
use crate::classscope::named;
use crate::findwindow::SYSTEM_CLASSES;
use crate::names::class_name;

/// WNDCLASSEXW の大きさ。
pub const WNDCLASSEX_LEN: u32 = 48;

/// 照会の関数が借りる状態。
pub struct View<'a> {
    /// 登録したクラス (アトムの順)。
    pub classes: &'a BTreeMap<u16, Class>,
    /// クラスの追加のバイト。
    pub extras: &'a BTreeMap<u16, ClassExtra>,
    /// 実行ファイルのモジュール。
    pub image_base: u32,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 名前 `key` のクラスを、実行ファイルの外の DLL が持つか尋ねる。
#[derive(Debug)]
pub struct Owned {
    /// 大文字にした名前。
    pub key: Vec<u8>,
    /// 照会したモジュール。
    pub instance: u32,
    /// 照会した名前の番地。
    pub name: u32,
}

impl Ask for Owned {
    type Reply = bool;
}

/// i386 の WNDCLASSEXW の 12 語。元の W の手続きと問うたモジュール `asking`、クラスの追加のバイト数 `extra`、照会した名前を返し、
/// メニュー・小アイコンは 0。
///
/// # 契約
/// - 後: 上の 12 語 @kani(user_wide_class_descriptor_words) @test(a_found_class_is_described)
#[must_use]
pub const fn wide_info(class: &Class, asking: Hinstance, extra: u32, name: Va) -> [u32; 12] {
    [
        WNDCLASSEX_LEN, class.style, class.proc_addr, extra, class.window_extra, asking.0,
        class.icons.big, class.cursor, class.background, 0, name.get(), 0,
    ]
}

/// `GetClassInfoExW` の答えを測ったクラスか: アイコンとメニューの無い W のクラス。
const fn wide_info_measured(class: &Class) -> bool {
    matches!(class.encoding, Encoding::Wide) && matches!(class.icons, ClassIcons { big: 0, small: Small::Missing, replaced: false }) && class.menu_name.is_none()
}

/// 扱わない使い方。
fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// 照会の結果。
enum Looked {
    /// 見つけたクラスのアトムと 12 語。
    Found(u16, [u32; 12]),
    /// 実行ファイルに無い名前。
    Unknown(Owned),
}

impl View<'_> {
    /// モジュール `instance` の名前 `name` の W のクラスを引く。
    fn look(&mut self, instance: Hinstance, name: Va) -> Result<Looked, Halt> {
        if instance.0 == 0 || instance.0 != self.image_base || name.get() >> 16 == 0 {
            return Err(refused(User32Case::OtherClassQuery));
        }
        let Ok(mut key) = class_name::<Wide>(&mut self.guest, name)? else { return Err(refused(User32Case::OtherClassQuery)) };
        key.make_ascii_uppercase();
        if key.is_empty() || SYSTEM_CLASSES.contains(&key.as_slice()) {
            return Err(refused(User32Case::EmptyNameOrSystemClass));
        }
        let Some(atom) = named(self.classes, &key, instance.0) else { return Ok(Looked::Unknown(Owned { key, instance: instance.0, name: name.get() })) };
        let class = self.classes.get(&atom).filter(|class| wide_info_measured(class)).ok_or(refused(User32Case::OtherClassForm))?;
        let extra = self.extras.get(&atom).map(ClassExtra::length).absent(Absent::NotFound, 0);
        Ok(Looked::Found(atom, wide_info(class, instance, extra, name)))
    }

    /// WNDCLASSW の 10 語を `wc` へ書く。
    fn write_short(&mut self, wc: Va, fields: [u32; 12]) -> Result<(), Halt> {
        let [_, style, proc_addr, class_extra, window_extra, owner, icon, cursor, background, menu_name, name, _] = fields;
        refuse_fault(self.guest.write_words(wc, &[style, proc_addr, class_extra, window_extra, owner, icon, cursor, background, menu_name, name]), User32Case::UnwritableWndClassA)
    }

    /// cbSize が 48 の WNDCLASSEX の残りの 11 語を `wc` へ書く。
    fn write_long(&mut self, wc: Va, fields: [u32; 12], unwritable: User32Case) -> Result<(), Halt> {
        let size = refuse_fault(self.guest.words::<1>(wc), User32Case::UnreadableOrWrongCbSize)?;
        if size != [WNDCLASSEX_LEN] {
            return Err(refused(User32Case::UnreadableOrWrongCbSize));
        }
        let body = wc.checked_add(4).ok_or(refused(unwritable))?;
        let [_, style, proc_addr, class_extra, window_extra, owner, icon, cursor, background, menu_name, name, small] = fields;
        refuse_fault(self.guest.write_words(body, &[style, proc_addr, class_extra, window_extra, owner, icon, cursor, background, menu_name, name, small]), unwritable)
    }
}

/// W の照会の関数。`EX` は `GetClassInfoExW`。
///
/// # 契約
/// - 拒む: 実行ファイル以外のモジュール、アトム、システムか空の名前、測っていない形のクラス、DLL の持つ名前、書けない構造体と 48 でない cbSize は止まる
/// - 後: 見つければ構造体を書いてアトムを返し最後のエラーは変えない。無ければ書かずに ERROR_CLASS_DOES_NOT_EXIST で 0 @test(a_found_class_is_described) @test(sake::classexw measured_registration_rows_match_windows) @test(sake::guests wideclass::the_default_host_matches_windows) @test(sake::guests noclass::the_default_host_matches_windows)
pub struct GetClassInfoWide<const EX: bool>(PhantomData<()>);

/// GetClassInfoW。
pub type GetClassInfoW = GetClassInfoWide<false>;
/// GetClassInfoExW。
pub type GetClassInfoExW = GetClassInfoWide<true>;

impl<const EX: bool> Operation for GetClassInfoWide<EX> {
    type Args = (Hinstance, Va, Va);
    type State<'a> = View<'a>;
    type Ask = Owned;
    type Next = ();

    fn start(mut state: View<'_>, (instance, name, wc): (Hinstance, Va, Va)) -> Result<Step<Owned, ()>, Halt> {
        match state.look(instance, name)? {
            Looked::Unknown(owned) => Ok(Step::Ask(owned, ())),
            Looked::Found(atom, fields) => {
                if EX {
                    state.write_long(wc, fields, User32Case::UnwritableWndClassExW)?;
                } else {
                    state.write_short(wc, fields)?;
                }
                Ok(Step::Done(Answer::new(u32::from(atom))))
            }
        }
    }

    fn resume(_: View<'_>, (): (), owned: bool) -> Result<Step<Owned, ()>, Halt> {
        if owned {
            return Err(refused(User32Case::OtherClassForm));
        }
        Ok(Step::Done(Answer::fail(WinError::CLASS_DOES_NOT_EXIST, 0)))
    }
}
