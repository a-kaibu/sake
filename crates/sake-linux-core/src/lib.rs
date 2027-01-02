//! Linux Personality の、ゲストにも kome にも触れない判断。値を受けて値を返す。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`affinity`] | 動ける CPU の集まり |
//! | [`capability`] | `capget`・`capset` の欄と、持つ権限 |
//! | [`clone`] | `clone`・`clone3` の旗と引数 |
//! | [`cmdline`] | `/proc/<番号>/cmdline` の内容 |
//! | [`cpuinfo`] | `/proc/cpuinfo` の内容 |
//! | [`dirent`] | ディレクトリの名前一つの並び |
//! | [`errno`] | エラー番号 |
//! | [`inode`] | stat・statx の欄の並び |
//! | [`inotify`] | inotify の見張りの表と知らせの列 |
//! | [`interface`] | ソケットへの口の `ioctl` |
//! | [`ioctl`] | 装置だけが知る `ioctl` の命令 |
//! | [`namespace`] | 名前空間の記述子への `ioctl` |
//! | [`groups`] | プロセスグループとセッション、`kill` と `wait4` の相手 |
//! | [`priority`] | nice 値の相手と許し、順番の長さ |
//! | [`privileged`] | 特権の要る呼び出しの、特権の無い利用者への答え |
//! | [`ptrace`] | 追う側と追われるスレッドの停止と再開 |
//! | [`signal`] | シグナルの番号と、既定の動作 |
//! | [`sched_attr`] | `sched_getattr`・`sched_setattr` の形と判断 |
//! | [`schedule`] | プロセスの順番、`wait4` の答え、待つもの、シグナルを送れるか |
//! | [`signals`] | シグナルごとの動作、止めているシグナル、残っているシグナルと配る判断、別のスタック |
//! | [`system`] | 負荷の平均と `sysinfo` の並び |
//! | [`stat`] | `/proc/<番号>/stat` の一行 |
//! | [`time`] | 時刻と待ち時間の判断と換算 |
//! | [`userns`] | 利用者の名前空間の番号の対応と、対応を書くときの判断 |
//! | [`uts`] | 機械の名前の名前空間の表と、名前の長さの判断 |
//! | [`waiting`] | `waitid` の引数と `siginfo` の欄 |
//! | [`volume`] | `statfs` の並びと、`/proc/mounts` の内容 |

// Flux の標準ライブラリの篩型。全ての製品の crate が読む。
#[cfg(flux)]
extern crate flux_core;

pub mod adjtime;
pub mod advice;
pub mod affinity;
pub mod capability;
pub mod clone;
pub mod cmdline;
pub mod coredump;
pub mod cpuinfo;
pub mod dirent;
#[cfg(test)]
mod little;
pub mod epoll;
pub mod errno;
pub mod futex;
pub mod groups;
pub mod inode;
pub mod inotify;
pub mod ipc;
pub mod interface;
pub mod ioctl;
pub mod ioprio;
pub mod jobcontrol;
pub mod locks;
pub mod net;
pub mod limits;
pub mod maps;
pub mod memory_lock;
pub mod mounting;
pub mod namespace;
pub mod netlink;
pub mod persona;
pub mod owned;
pub mod pidns;
pub mod posix_timer;
pub mod priority;
pub mod privileged;
pub mod ptrace;
#[cfg(kani)]
mod proofs;
pub mod remap;
pub mod robust;
pub mod sched_attr;
pub mod sched_policy;
pub mod seccomp;
pub mod schedule;
pub mod select;
pub mod setns;
pub mod signal;
pub mod signals;
pub mod smaps;
pub mod socket;
pub mod stat;
pub mod status;
pub mod system;
pub mod time;
pub mod timens;
pub mod uring;
pub mod ttyctl;
pub mod timer;
pub mod userns;
pub mod uts;
pub mod volume;
pub mod waiting;
pub mod xattr;
