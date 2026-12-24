//! 葉の DLL: 他の DLL から呼ばれず、関数の表と処理を sake の外の crate に置ける DLL の口。
//!
//! sake は [`Leaf`] を通して、葉の DLL の関数の表とファイルの読み込みの続きを引く。処理の関数を持つ crate が
//! sake に依存し、sake はその crate に依存しないので、処理を直しても sake を作り直さない。

use kome::{IoId, IoOutcome};

use super::api::{Api, At, Dll};
use super::env::Env;
use super::{Answered, Windows};
use crate::end::End;
use crate::svc::files::FileKey;

/// 葉の DLL が出して、終端した読み込み。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Finished<'a> {
    /// 読み込みの要求の番号。
    pub(crate) io: IoId,
    /// 読んだファイル。
    pub(crate) file: FileKey,
    /// 終端の仕方。
    pub(crate) outcome: IoOutcome,
    /// 読んだ中身。
    pub(crate) data: &'a [u8],
}

/// 葉の DLL。
pub(crate) trait Leaf: Sync + core::fmt::Debug {
    /// どの DLL か。
    fn dll(&self) -> Dll;

    /// その DLL の関数の表の全て。
    fn tables(&self) -> &'static [&'static [Api]];

    /// [`crate::win::pending::Whole::Leaf`] で出した読み込みを読み終えた後の答え。
    ///
    /// # Errors
    /// 葉の DLL の続きの処理が実行を止めるとき。
    fn settled(&self, win: &mut Windows, env: &mut Env<'_>, at: At, read: Finished<'_>) -> Result<Answered, End>;
}

/// 実行に組み込む葉の DLL の一覧。
#[derive(Clone, Copy, Debug)]
pub struct Leaves(&'static [&'static dyn Leaf]);

impl PartialEq for Leaves {
    fn eq(&self, other: &Self) -> bool {
        self.0.iter().map(|leaf| leaf.dll()).eq(other.0.iter().map(|leaf| leaf.dll()))
    }
}

impl Eq for Leaves {}

impl Leaves {
    /// sake の中の葉の DLL (gdiplus)。
    pub const BUILTIN: Leaves = Leaves(&[&super::gdiplus::GdiplusLeaf]);

    /// `dll` の葉の DLL。
    pub(crate) fn get(self, dll: Dll) -> Option<&'static dyn Leaf> {
        self.0.iter().copied().find(|leaf| leaf.dll() == dll)
    }

    /// `dll` の関数の表 (葉の DLL はその表、他は sake の中の表)。
    #[must_use]
    pub fn tables(self, dll: Dll) -> &'static [&'static [Api]] {
        self.get(dll).map_or_else(|| dll.builtin_tables(), |leaf| leaf.tables())
    }

    /// `dll` の、import の記号の関数 (葉の DLL の表にも当てる)。
    #[must_use]
    pub fn find_symbol(self, dll: Dll, symbol: &crate::pe::Symbol) -> Option<&'static Api> {
        super::api::find_symbol_in(self.tables(dll), dll, symbol)
    }
}
