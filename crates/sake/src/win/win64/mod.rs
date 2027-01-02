//! x64 のプログラム (PE32+)。
//!
//! スレッド一つは kome のスレッド一つで、x64 の CPU の状態 ([`WideTask`]) と、32 ビットのスレッドとしての状態
//! ([`super::ThreadState`]) の両方を持つ。プログラムは x64 の形で走り、API の入口で止まると、互換層は引数の幅を変えて 32 ビットの
//! 関数を呼ぶ。32 ビットの関数は、アプリから見えない 32 ビットのスタックで、32 ビットのスレッドと同じ仕組みで動く。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`apis`] | 幅を変えて呼べることを確かめた関数の表 |
//! | [`load`] | PE32+ のイメージをプロセスに置き、スレッドを x64 の形で始める |
//! | [`gate`] | x64 の入口・例外で止まった後の処理 |
//! | [`reenter`] | 32 ビットの関数の途中で x64 の手続きを呼び、戻ったら続ける |
//! | [`threads`] | スレッドのスタック・スレッド環境・TLS を置き、終わったら外す |

use sake_save::Save;
use sake_ordered::BTreeMap;

use kome::ThreadId;
use sake_x64::Cpu;

mod exception;
mod gate;
mod load;
mod reenter;
mod single;
mod variadic;
pub(super) use reenter::{Placed, WideFrame};
mod threads;
mod unwinder;

pub(in crate::win) use self::load::MSVCRT;
pub(in crate::win) use self::threads::EXPANSION_AT;
pub(in crate::win) use self::unwinder::Primitive;
#[cfg(kani)]
pub(in crate::win) use self::threads::EXPANSION_LEN;
use super::Windows;
use crate::guest::Va;
use crate::pe::{Exports, Tls};

/// x64 のプログラムの状態 (32 ビットのプロセスなら `None`)。
#[derive(Debug, Default, Save)]
pub(in crate::win) struct Win64 {
    /// x64 の形のスレッド。
    tasks: Option<BTreeMap<ThreadId, WideTask>>,
    /// アプリの見るプロセス環境 (PEB64)。
    environment: Option<Va>,
    /// 置いた実行ファイルの TLS のディレクトリ。
    pub(in crate::win) tls: Option<Tls>,
    /// ゲストの中で動く kernelbase.dll の基底と export。
    userland: Option<(u32, Exports)>,
}

/// 一つのスレッド。
#[derive(Debug, Save)]
struct WideTask {
    /// x64 の CPU の状態。
    cpu: Cpu,
    /// アプリの見るスレッド環境 (TEB64)。
    teb: Va,
    /// スタックの確保の先頭。
    stack: Va,
    /// TLS の内容の確保の先頭。
    tls: Option<Va>,
    /// TLS の追加の欄 (まだ使っていなければ `None`)。
    expansion: Option<Va>,
    /// x64 と 32 ビットの呼び合いの段 (後の段ほど内側)。
    levels: Vec<gate::Level>,
    /// x64 の手続きの返した、32 ビットの値を符号で広げたものでない答え (呼んだ側が受け取るまで)。
    from_guest: Option<u64>,
    /// x64 の呼び出し元へ返す、64 ビットの答え (32 ビットの関数が戻るまで)。
    to_guest: Option<u64>,
}

impl crate::win::Windows {
    /// x64 の手続きの返した、32 ビットに収まらない答えを受け取る。
    pub(in crate::win) fn take_from_guest(&mut self, thread: ThreadId) -> Option<u64> {
        self.task_wide(thread).ok().and_then(|task| task.from_guest.take())
    }

    /// x64 の呼び出し元へ返す 64 ビットの答え `value` を覚える (x64 の形のスレッドでなければ要らない)。
    pub(in crate::win) fn answering_long(&mut self, thread: ThreadId, value: u64) {
        if let Ok(task) = self.task_wide(thread) {
            task.to_guest = Some(value);
        }
    }
}

impl Win64 {
    /// x64 の形のスレッド `thread` の、スレッド環境と TLS の追加の欄。
    ///
    /// # 契約
    /// - 拒む: x64 の形のスレッドでなければ `None`
    /// - 後: TEB64 の番地と、使い始めた追加の欄の番地 @test(sake::guests x64locks::the_default_host_matches_windows)
    pub(in crate::win) fn slot_area(&self, thread: ThreadId) -> Option<(Va, Option<Va>)> {
        self.tasks.as_ref()?.get(&thread).map(|task| (task.teb, task.expansion))
    }

    /// スレッド `thread` が TLS の追加の欄 `base` を使い始めた。
    ///
    /// # 契約
    /// - 後: 以後の [`Win64::slot_area`] はその番地を返す。x64 の形のスレッドでなければ何もしない @test(sake::guests x64locks::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, ThreadId, Va))]
    pub(in crate::win) fn expanded(&mut self, thread: ThreadId, base: Va) {
        if let Some(task) = self.tasks.as_mut().and_then(|tasks| tasks.get_mut(&thread)) {
            task.expansion = Some(base);
        }
    }
}

impl WideTask {
    /// 一番内側が x64 のコードか。
    ///
    /// # 契約
    /// - 後: 32 ビットの関数の中でも、終わる途中でもないか、そこから呼ばれた手続きの中なら真 @test(sake::win64 every_listed_function_is_called) @test(sake::guests x64fls::the_default_host_matches_windows)
    const fn inside(&self) -> bool {
        match self.levels.as_slice().last() {
            None | Some(gate::Level::Called { .. } | gate::Level::Vectored { .. }) => true,
            Some(gate::Level::Flat { .. } | gate::Level::Leaving) => false,
        }
    }
}

impl Windows {
    /// スレッドが x64 の形で走るなら、その状態。
    ///
    /// # 契約
    /// - 拒む: 32 ビットのプロセスか、一番内側が 32 ビットの関数なら `None`
    /// - 後: CPU の状態 @test(sake::win64 every_listed_function_is_called)
    pub(crate) fn task64(&self, thread: ThreadId) -> Option<Cpu> {
        self.win64.tasks.as_ref()?.get(&thread).filter(|task| task.inside()).map(|task| task.cpu)
    }

    /// 動いているプロセスが x64 のプログラムか。
    ///
    /// # 契約
    /// - 後: PE32+ を置いたプロセスなら真 @test(sake::win64 an_exception_in_x64_code_ends_the_process)
    #[must_use]
    pub const fn is_wide(&self) -> bool {
        self.win64.tasks.is_some()
    }
}
