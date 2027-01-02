//! LoadAcceleratorsA・W。
//!
//! モジュールが NULL なら実行ファイル。在る表は (モジュール, 名前) ごとの共有のハンドルを返して最後のエラーを変えず、無い表は NULL と
//! ERROR_RESOURCE_NAME_NOT_FOUND。

use std::marker::PhantomData;
use sake_winapi::encoding::Letters;
use sake_core::end::Case;
use sake_pe::Key;
use sake_winapi::args::Hinstance;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::Accels;
use super::rows::parse;
use crate::cases::User32Case;
use crate::tableask::{Found, TableResource, name_at};

#[cfg(test)]
mod tests;

/// アクセラレータの表の資源の種類 (RT_ACCELERATOR)。
const RT_ACCELERATOR: u16 = 9;

/// LoadAcceleratorsA・W の借りる状態。
pub struct Loading<'a> {
    /// アクセラレータの表。
    pub accels: &'a mut Accels,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 実行ファイルのモジュール。
    pub image_base: u32,
}

/// 扱わない使い方。
fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// `LoadAcceleratorsA`・`LoadAcceleratorsW`。
pub struct LoadAccelerators<L>(PhantomData<L>);

impl<L: Letters> Operation for LoadAccelerators<L> {
    type Args = (Hinstance, Va);
    type State<'a> = Loading<'a>;
    type Ask = TableResource;
    type Next = (u32, Key);

    fn start(mut view: Loading<'_>, (module, name): (Hinstance, Va)) -> Result<Step<TableResource, Self::Next>, Halt> {
        let module = if module.0 == 0 { view.image_base } else { module.0 };
        let key = name_at::<L>(view.guest.reborrow(), name)?;
        if let Some(handle) = view.accels.reload(&(module, key.clone())) {
            return Ok(Step::Done(Answer::new(handle)));
        }
        Ok(Step::Ask(TableResource { kind: RT_ACCELERATOR, module, key: key.clone() }, (module, key)))
    }

    fn resume(view: Loading<'_>, next: Self::Next, reply: Option<Found>) -> Result<Step<TableResource, Self::Next>, Halt> {
        let Some((_, bytes)) = reply else {
            return Ok(Step::Done(Answer::fail(WinError::RESOURCE_NAME_NOT_FOUND, 0)));
        };
        let rows = parse(&bytes).map_err(refused)?;
        let handle = view.accels.insert_loaded(next, rows).ok_or(refused(User32Case::AcceleratorHandlesExhausted))?;
        Ok(Step::Done(Answer::new(handle)))
    }
}
