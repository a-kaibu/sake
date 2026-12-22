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

use std::collections::BTreeMap;

use kome::ThreadId;
use sake_x64::Cpu;

mod apis;
mod gate;
mod load;

pub(in crate::win) use self::apis::Wide;
use super::Windows;
use crate::guest::Va;

/// x64 のプログラムの状態 (32 ビットのプロセスなら `None`)。
#[derive(Debug, Default)]
pub(in crate::win) struct Win64 {
    /// x64 の形のスレッド。
    tasks: Option<BTreeMap<ThreadId, WideTask>>,
}

/// 一つのスレッド。
#[derive(Debug)]
struct WideTask {
    /// x64 の CPU の状態。
    cpu: Cpu,
    /// アプリの見るスレッド環境 (TEB64)。
    teb: Va,
    /// x64 と 32 ビットの呼び合いの段 (後の段ほど内側)。
    levels: Vec<gate::Level>,
}

impl WideTask {
    /// 一番内側が x64 のコードか。
    ///
    /// # 契約
    /// - 後: 32 ビットの関数の中でも、終わる途中でもなければ真 @test(sake::win64 every_listed_function_is_called)
    #[flux_rs::spec(fn(&Self) -> bool)]
    const fn inside(&self) -> bool {
        self.levels.is_empty()
    }
}

impl Windows {
    /// スレッドが x64 の形で走るなら、その状態。
    ///
    /// # 契約
    /// - 拒む: 32 ビットのプロセスか、一番内側が 32 ビットの関数なら `None`
    /// - 後: CPU の状態 @test(sake::win64 every_listed_function_is_called)
    #[flux_rs::spec(fn(&Self, ThreadId) -> Option<Cpu>)]
    pub(crate) fn task64(&self, thread: ThreadId) -> Option<Cpu> {
        self.win64.tasks.as_ref()?.get(&thread).filter(|task| task.inside()).map(|task| task.cpu)
    }

    /// 動いているプロセスが x64 のプログラムか。
    ///
    /// # 契約
    /// - 後: PE32+ を置いたプロセスなら真 @test(sake::win64 an_exception_in_x64_code_is_named)
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub(in crate::win) const fn is_wide(&self) -> bool {
        self.win64.tasks.is_some()
    }
}
