//! shlwapi のパスの関数の規則。
//!
//! 規則は Windows 実機の格子 (guest/pathgrid.h: 6 字 × 長さ 0〜4 の全ての文字列と手で選んだ文字列を 24 種の関数に通した
//! 出力、guest/pathgrid.golden・pathgridw.golden・pathgrid.ja-golden) から決めた。A の関数は `\\?\` の接頭辞を知らない
//! (W だけが `\\?\C:`・`\\?\UNC\` を根として扱う)。どの関数も、終わりの 0 を含めたバッファ ([`Buffer`]) を書き換える。
//!
//! 文字は単位 (A はバイト、W は UTF-16 の単位) の列で、A の 932 では先頭のバイトと次のバイトを一つの字として歩く
//! ([`Walk`])。区切りの `\` (0x5C) は 2 バイトの字の 2 バイト目にも現れるので、字の頭だけを区切りとして見る。

mod applying;
pub mod calls;
pub use self::applying::{Op, Answer, DOT_EXE, apply, walks};
mod asking;
pub use self::asking::{is_root, is_relative, is_unc, drive_number, is_file_spec, is_unc_server, is_unc_server_share};
mod finding;
pub use self::finding::{find_file_name, find_extension, skip_root, find_next_component, get_args};
use self::finding::{last_head, first_bare_space};
mod editing;
pub use self::editing::{remove_file_spec, remove_backslash, add_backslash, strip_path, strip_to_root, remove_extension, unquote_spaces, remove_blanks, remove_args, quote_spaces, add_extension, rename_extension};
mod walking;
use self::walking::{at, cut_trimmed, head_before, step, find_head, heads_of, separator, spaces_from};
mod buffer;
pub use self::buffer::{Form, Walk, Buffer};
mod join;
mod root;
pub use self::join::{Part, append, appended, bare_root, below, canonicalize, combine, joined, part_end, part_of, step_back};
use sake_num::{Absent, OrAbsent};
use self::root::{VOLUME_END, after_root, drive_at, plain_unc, prefixed_disk, prefixed_unc, prefixed_volume, question, root_drive_at, root_only, starts};

/// `\`。
pub const BACKSLASH: u16 = 0x5C;
/// `/`。
const SLASH: u16 = 0x2F;
/// `:`。
pub const COLON: u16 = 0x3A;
/// `.`。
const DOT: u16 = 0x2E;
/// 空白。
pub const SPACE: u16 = 0x20;
/// `"`。
const QUOTE: u16 = 0x22;
/// `?`。
const QUESTION: u16 = 0x3F;
/// 終わりの 0。
const NUL: u16 = 0;
/// MAX_PATH (終わりの 0 を含む単位の数の上限)。
pub const MAX_PATH: usize = 260;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
