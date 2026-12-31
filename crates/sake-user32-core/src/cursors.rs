//! カーソルとアイコンの表: 作ったカーソル、資源の共有のカーソルとアイコン、CreateIcon のアイコン、スレッドの今のカーソルと表示の数。
//!
//! カーソルは作った順の奇数のハンドルで、今のカーソルはスレッドごとに持つ (guest/cursor.golden の Windows 実機: 始めの GetCursor は NULL で
//! ない、作ったカーソルとは違うカーソル。今のカーソルの DestroyCursor は FALSE で、選ばれなくなったときに消え、それを外す SetCursor は
//! NULL を返す)。

use sake_save::Save;

pub mod calls;
pub mod icons;
mod made;
mod shapes;
mod table;
mod usage;
#[cfg(test)]
mod tests;

pub use self::shapes::{Cursor, IconSize, Mono, Picture, Xor};
pub use self::table::Cursors;
pub use self::usage::{Usage, icon_usage};

/// ExtractIconA の取り出すアイコンの幅と高さ (SM_CXICON・SM_CYICON)。
const FOLDER_SIDE: u32 = 32;

/// カーソルのハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub struct Hcursor(pub u32);

/// 始めの今のカーソル (システムの矢印)。
pub const ARROW: Hcursor = Hcursor(0x0001_0003);

/// 最初のカーソルのハンドル (奇数で、ウィンドウのハンドルと重ならない範囲)。
const FIRST_CURSOR: u32 = 0x0003_0001;
