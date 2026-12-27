//! 処理器の問い合わせの関数 (kernel32 の `GetSystemInfo`・`IsWow64Process`・`GetNumaNodeProcessorMask` など)。
//!
//! sake は処理器を 1 つの組の [`CORES`] 個、NUMA のノードを 1 個と見せる。呼んだスレッドが走る処理器の番号は、実機では呼ぶたびに
//! 変わりうる (guest/numaspin.golden は範囲の中かだけを測る)。sake はいつも 0 を答える。

mod logical;
mod numa;
mod system;
mod wow64;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

pub use logical::{get_logical_processor_information, get_logical_processor_information_ex};
pub use numa::{current_processor_number_ex, highest_node_number, node_processor_mask, node_processor_mask_ex, zero_without_changes};
pub use system::{USER_LIMIT, get_native_system_info, get_system_info, is_processor_feature_present, large_page_minimum, processor_group_count, processors_in_group};
pub use wow64::{is_wow64_process, is_wow64_process2};

use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;
use sake_winapi::word::Word;

use crate::cases::Kernel32Case;
use crate::handles::Handles;

#[cfg(any(kani, test))]
use super::CORES;

/// 処理器の関数の借りる状態。
pub struct Processors<'a> {
    /// ハンドルの表。
    pub handles: &'a Handles,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
    /// 呼んだプログラムの番地の幅。
    pub word: Word,
}

/// 扱わない使い方で止める。
fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}
