//! `SHBrowseForFolder` の従来型の箱 (guest/shbrowse.golden・shbrowsemore.golden) の計算。
//!
//! Windows 実機で測った決まり:
//! - 箱は #32770 で、題名は `Browse for Folder` (ファイルも選ぶときは `Browse for Files or Folders`)。子は説明の Static、
//!   隠れた状態の Static、SysTreeView32、OK と Cancel の順。
//! - 木の根は指定のフォルダーで、開いて選んだ状態で始まる。子はフォルダー、ファイルの順に、大文字にした単位の順で並ぶ。
//!   隠しとシステムの項目は出さない。ファイルの名前は知っている種類の拡張子を隠す。
//! - 子の印 (cChildren) は、ファイルも選ぶときは全てのフォルダーに、他は下にフォルダーのあるフォルダーに付く。
//! - コールバックは BFFM_INITIALIZED の後に根の BFFM_SELCHANGED を受ける。従来型は BFFM_SETEXPANDED と、木に無い
//!   項目への BFFM_SETSELECTION を無視し、答えはどれも 0。

mod dialog;
mod flags;
mod layout;
mod listing;
mod request;
mod template;
#[cfg(test)]
mod tests;

pub use self::dialog::{Boxes, Browse, BrowseCase, BrowseProc, Export, Next, Open, Request as Ask, Returns, Target, Told};
pub use self::flags::{Classic, Refused, classic};
pub use self::layout::{Controls, Rect, controls};
pub use self::listing::{Child, Entry, LeftOut, children};
pub use self::request::{Request, request};
