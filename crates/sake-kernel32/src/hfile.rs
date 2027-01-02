//! 16 ビットの Windows から残るファイルの関数 (kernel32 の `_lopen`・`_lcreat`・`_lclose`・`_lread`・`_hread`・`_lwrite`・
//! `_hwrite`・`_llseek`)。
//!
//! どれも今のファイルの関数の上に乗る。開く・作る・位置を動かす関数は [`sake_winfiles::hfile`]。失敗は HFILE_ERROR (-1) を
//! 返し、読み書きは転送量そのものを返す。長さ 0 の書き込みは何も書かずにファイルの長さを今の位置にする (guest/lfile.golden)。

use sake::win::api::{Api, api};
use sake::win::kernel32::opening::creating;
use sake::win::kernel32::releasing::releasing;
use sake::win::kernel32::seeking::{seeking, truncating};
use sake_winfiles::hfile as winfiles;
use sake_winfiles::readwrite::{Lread, Lwrite};

use crate::moving::Mover;

/// 関数の表。
pub static APIS: [Api; 8] = [
    api!(Kernel32, "_hread", narrow step(truncating, via Mover) Lread),
    api!(Kernel32, "_hwrite", narrow step(truncating, via Mover) Lwrite),
    api!(Kernel32, "_lclose", narrow pure(releasing) winfiles::lclose),
    api!(Kernel32, "_lcreat", narrow pure(creating) winfiles::lcreat),
    api!(Kernel32, "_llseek", narrow pure(seeking) winfiles::llseek),
    api!(Kernel32, "_lopen", narrow pure(creating) winfiles::lopen),
    api!(Kernel32, "_lread", narrow step(truncating, via Mover) Lread),
    api!(Kernel32, "_lwrite", narrow step(truncating, via Mover) Lwrite),
];
