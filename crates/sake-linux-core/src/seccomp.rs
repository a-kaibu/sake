//! seccomp(2) の判断: 濾過の命令の列を確かめて動かし、重ねた濾過の答えを一つにし、スレッドの縛りを替える。
//!
//! Linux の `kernel/seccomp.c` と、`net/core/filter.c` の classic BPF の確かめ方。

mod confinement;
mod data;
mod ioctl;
mod listeners;
mod notify;
mod program;
mod run;
mod verdict;

pub use self::confinement::{Confinement, Filters, Refused};
pub use self::data::Data;
pub use self::ioctl::{notice, Adding, Command};
pub use self::listeners::Listeners;
pub use self::notify::{Queue, Received, Reply, NOTICE_BYTES, REPLY_BYTES};
pub use self::program::{Instruction, Program, MOST_INSTRUCTIONS};
pub use self::verdict::{Action, Verdict};

#[cfg(test)]
mod tests;
