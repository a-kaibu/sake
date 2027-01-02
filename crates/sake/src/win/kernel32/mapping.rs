//! 名前の付いた共有メモリ (kernel32 の CreateFileMappingA・OpenFileMappingA・MapViewOfFile・MapViewOfFileEx・
//! UnmapViewOfFile)。
//!
//! 写像 (セクション) はページファイルを裏にする kome の一つの実体で、見え方 (view) はその実体を利用者の範囲へ
//! 置いたマッピング。同じ写像の見え方は同じ内容を共有し、FILE_MAP_COPY の見え方は kome の書き込み時の複製の
//! 権限で置くので、書いたページだけがそのプロセスの新しい実体へ写る (guest/filemap.golden の view.copy.*)。
//! 名前は [`crate::win::kernel32::objects`] の名前空間にあり、最後のハンドルが閉じると消える。写像そのものは
//! 見え方が残る間は生きる (guest/filemap2.golden の views_only.*)。見え方の置き方・外し方・VirtualQuery の
//! 見え方は [`crate::win::kernel32::vm`] の見え方の部分にある。
//!
//! 規則は全て Windows 実機で測った (guest/filemap.golden・guest/filemap2.golden・guest/sharemap.golden)。ファイルを裏にする
//! 写像は [`backed`] にある。

pub use sake_kernel32_core::handles::SectionRights;

pub use crate::guest::{PAGE, align_up};

pub use sake_kernel32_core::sync::{SectionKey, SectionProtect, ViewKind};

pub mod shell;
pub use self::shell::sections;

pub mod table;
pub(in crate::win) use self::table::{Mappings, release};

pub mod backed;
mod image;
pub(in crate::win) use self::backed::{SectionReads, written};
