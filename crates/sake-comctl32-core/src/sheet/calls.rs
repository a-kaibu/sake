//! プロパティシートのページ (comctl32 の `CreatePropertySheetPage` と `DestroyPropertySheetPage`)。
//!
//! Windows 実機 (808) で測った決まり (guest/proppage.h):
//! - ページは PROPSHEETPAGE の写しで、ハンドルは写しの 8 バイト前。受け取る dwSize は 40 (`PROPSHEETPAGEA_V1_SIZE`) から 4096、旗は下の
//!   19 ビットまで。他は 0 を返し、最後のエラーは変えない。
//! - 文字列の欄は、旗で使うものだけを写しに替える (0xFFFF 以下の値は資源の番号なのでそのまま)。
//! - 呼び返しは `PSPCB_ADDREF` と `PSPCB_RELEASE` で、写しを渡す。ADDREF は dwSize が 40 より大きいときだけ。答えは使わない。
//! - W の写しの旗は下の 14 ビットだけになり、壊すときは写しの欄に従う。A の写しは渡したままの旗を見せ、壊すときは作ったときの欄に従う。

use sake_winapi::encoding::Encoding;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::alloc::{Allocate, Release};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::step::{Ask, Halt, refuse_fault};

use super::{AT_CALLBACK, AT_FLAGS, Counted, Duties, recounted};
use crate::cases::Comctl32Case;

mod creating;
mod destroying;
#[cfg(test)]
mod tests;

pub use creating::{CreatePage, Creating, Making};
pub use destroying::{Destroying, DestroyPage, forget, release_call};

/// 写しの前の、ページの見出しの長さ (ハンドルは見出しの番地)。
const PAGE_HEAD: u32 = 8;
/// `PSPCB_ADDREF`。
const PSPCB_ADDREF: u32 = 0;
/// `PSPCB_RELEASE`。
const PSPCB_RELEASE: u32 = 1;

/// 作ったページ一つの覚え。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct SheetPage {
    /// 文字列の写しのブロック。
    pub texts: Vec<u32>,
    /// A で作ったページの、作ったときの欄 (W は壊すときに写しから読む)。
    pub kept: Option<Duties>,
}

impl SheetPage {
    /// 作った関数の文字種。
    ///
    /// # 契約
    /// - 後: 作ったときの欄を取ってあれば A 版、他は W 版 @test(sake::guests sheetres::the_default_host_matches_windows)
    #[must_use]
    pub const fn encoding(&self) -> Encoding {
        match self.kept {
            Some(_) => Encoding::Ansi,
            None => Encoding::Wide,
        }
    }
}

/// ページの関数の借りるもの。
pub struct Pages<'a> {
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// 作ったページ (ハンドルごと)。
    pub pages: &'a mut BTreeMap<u32, SheetPage>,
}

/// ページの関数の頼み。
#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    /// ヒープのブロックを順に取る。答えは [`Told::Blocks`]。
    Allocate(Allocate),
    /// ヒープのブロックを放す。答えは [`Told::Released`]。
    Release(Release),
    /// ゲストの呼び返しを呼ぶ。答えは [`Told::Returned`]。
    Call(Invoke),
}

/// 頼みの答え。
#[derive(Debug, PartialEq, Eq)]
pub enum Told {
    /// 取ったブロック (取れなければ `None`)。
    Blocks(Option<Vec<u32>>),
    /// 放せたか。
    Released(bool),
    /// 呼び返しの戻り。
    Returned(Returned),
}

impl Ask for Request {
    type Reply = Told;
}

/// 頼みと違う答えが届いた。
const fn mismatched() -> Halt {
    Halt::Broken(sake_core::end::Broken::State("プロパティシートのページの頼みと違う答えが届いた"))
}

/// 写しのハンドル `page` の呼び返し `target` に `message` を知らせる呼び出し。引数はウィンドウ 0・知らせ・写しの番地。
fn notify(target: u32, message: u32, page: u32) -> Invoke {
    let copy = page.wrapping_add(PAGE_HEAD);
    Invoke { target, args: vec![Argument::Value(0), Argument::Value(message), Argument::Value(copy)] }
}

/// 番地 `count` の数に `by` を足す (32 ビットで回る)。
fn add(guest: &mut Guest<'_>, count: u32, by: u32) -> Result<(), Halt> {
    let [value] = guest.words::<1>(Va::new(count))?;
    guest.write(Va::new(count), &recounted(value, Counted(by)).to_le_bytes())
}

impl Pages<'_> {
    /// ページ `page` を壊すときに使う欄。A のページは作ったときの欄、W のページは写しの今の欄。
    fn duties(&mut self, page: u32) -> Result<Duties, Halt> {
        let unknown = Halt::Refused(Comctl32Case::UnknownPage.into());
        let known = self.pages.get(&page).ok_or(unknown)?;
        if let Some(kept) = known.kept {
            return Ok(kept);
        }
        let copy = page.wrapping_add(PAGE_HEAD);
        let flags = refuse_fault(self.guest.words::<1>(Va::new(copy.wrapping_add(AT_FLAGS))), Comctl32Case::UnknownPage);
        let rest = refuse_fault(self.guest.words::<2>(Va::new(copy.wrapping_add(AT_CALLBACK))), Comctl32Case::UnknownPage);
        let ([flags], [callback, references]) = (flags?, rest?);
        Ok(Duties { flags, callback, references })
    }
}
