//! 16 ビットの Windows (3.x) のプログラムの状態と、16 ビットの形の実行に要るもの。
//!
//! 一つのタスクは kome のスレッド一つで、16 ビットの CPU の状態 ([`sake_win16_core::system::Task`]) と、32 ビットのスレッドとしての状態
//! ([`super::ThreadState`]) の両方を持つ。プログラムは 16 ビットの形で走り、API の入口で止まると、sake-wow が引数を広げて
//! 32 ビットの関数を呼ぶ。32 ビットの関数の待ち・呼び戻し・例外は、32 ビットのスレッドと同じ仕組みで動く。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`load`] | NE のイメージをプロセスに置き、タスクを作る |
//! | [`needs`] | sake-wow がプロセス全体に頼むこと |
//! | [`world`] | 16 ビットの実行器から見た CPU の外 |

use sake_save::Save;

use kome::{Resource, ThreadId};
use sake_win16::names::Names;
use sake_cpu::segmented::SegCpu;
use sake_cpu::segmented::exec::{FarGate, Stop};
use sake_win16::selector::Descriptor;
use sake_win16_core::system::{Procedure, System, Task};

pub use sake_win16_core::cases;
mod load;
pub mod needs;
mod world;

pub(crate) use self::world::World16;
use super::api::At;
use super::ctx::{Borrowed, Ctx, DllState, Within};
use super::leaf::{Loans, Requests};
use super::{Core, Env, Windows, state};
use crate::end::End;

/// 16 ビットのプログラムの状態 (32 ビットのプロセスなら空)。
#[derive(Debug, Default, Save)]
pub struct Win16 {
    /// 動いているシステム。
    system: Option<System>,
}

impl Win16 {
    /// 動いている 16 ビットのシステムを借りる。
    ///
    /// # 契約
    /// - 拒む: 32 ビットのプロセスなら `End`
    /// - 後: 動いているシステム @test(sake::win16 a_task_starts_with_its_registers)
    #[flux_rs::spec(fn(&mut Self) -> Result<&mut System, End>)]
    pub fn running(&mut self) -> Result<&mut System, End> {
        self.system.as_mut().ok_or(state("16 ビットの状態が無い"))
    }

    /// スレッド `thread` のタスク。
    ///
    /// # 契約
    /// - 拒む: 16 ビットのタスクでなければ `End`
    /// - 後: タスクを借りる参照 @test(sake::win16 a_task_starts_with_its_registers)
    #[flux_rs::spec(fn(&mut Self, ThreadId) -> Result<&mut Task, End>)]
    pub fn task(&mut self, thread: ThreadId) -> Result<&mut Task, End> {
        self.running()?.tasks.get_mut(&thread).ok_or(state("16 ビットのタスクの状態が無い"))
    }
}

/// 状態は [`Windows`] の中にある。
impl DllState for Win16 {
    type Lent = Within;

    type Side = Within;

    type Under = Within;

    fn lend<'l>(_: &'l mut Loans<'_>, _: kome::ProcessId) -> Option<Borrowed<'l, Self>> {
        Some((&mut [], &mut [], &mut []))
    }

    fn split<'a>(win: &'a mut Windows, _: &'a mut Within) -> (&'a mut Self, &'a mut Core) {
        (&mut win.win16, &mut win.core)
    }

    fn of<'a>(win: &'a Windows, _: &'a Within) -> &'a Self {
        &win.win16
    }
}

/// 16 ビットの形で止まった後の処理。
type Stopped = fn(&mut Ctx<'_, '_, Win16>, Requests<'_, '_>, Stop) -> Result<(), End>;

/// 16 ビットのプログラムの関数と、二つの形の間の移り方 (sake-wow)。
#[derive(Clone, Copy, Debug)]
pub struct Steps16 {
    /// モジュールの関数 (名前は大文字) を実装しているか。
    pub offers: fn(&str, &str) -> bool,
    /// 16 ビットの形で走っていたスレッドが、入口・割り込み・例外で止まった。
    pub stopped: Stopped,
    /// 16 ビットの側から呼んだ 32 ビットの関数が、値を返した。
    pub resumed: fn(&mut Ctx<'_, '_, Win16>, u32) -> Result<(), End>,
    /// 32 ビットの側が 16 ビットの手続きを呼んだ。
    pub procedure: fn(&mut Ctx<'_, '_, Win16>, Procedure) -> Result<(), End>,
}

impl Windows {
    /// プロセスが 16 ビットのプログラムか。16 ビットのプログラムには最後のエラーを読む口が無い。
    ///
    /// # 契約
    /// - 後: 16 ビットのプログラムなら真 @test(sake::win16gui a_timer_sends_its_message_until_killed)
    #[must_use]
    pub const fn sixteen_bit(&self) -> bool {
        self.win16.system.is_some()
    }

    /// 16 ビットのプログラムがコントロールに渡した番地 `pointer` の、プロセスの番地。32 ビットのプログラムならそのまま。
    ///
    /// # 契約
    /// - 拒む: 16 ビットのプログラムの far の番地が指す所の無ければ `None`
    /// - 後: プロセスの番地 @test(sake::guests listplain::the_default_host_matches_windows)
    #[must_use]
    pub fn flat_pointer(&self, pointer: u32) -> Option<u32> {
        match &self.win16.system {
            Some(system) => system.far(pointer),
            None => Some(pointer),
        }
    }

    /// 16 ビットのプログラムがコントロールに渡したハンドルの番号 `value` の 32 ビットの値。32 ビットのプログラムならそのまま。
    ///
    /// # 契約
    /// - 後: 16 ビットのプログラムなら番号の指すハンドル @test(sake::win16icon a_sixteen_bit_program_swaps_a_static_icon)
    #[must_use]
    pub fn widened_handle(&self, value: u32) -> u32 {
        match &self.win16.system {
            Some(system) => system.wide_handle(value),
            None => value,
        }
    }

    /// コントロールが返すハンドル `value` の、呼んだプログラムの幅の形。
    ///
    /// # 契約
    /// - 拒む: 16 ビットの番号が尽きたら `End`
    /// - 後: 16 ビットのプログラムなら番号、32 ビットならそのまま @test(sake::win16icon a_sixteen_bit_program_swaps_a_static_icon)
    pub fn narrowed_handle(&mut self, value: u32) -> Result<u32, End> {
        match &mut self.win16.system {
            Some(system) => system.handles.narrow(value).map(u32::from).ok_or(End::Limit(Resource::HostMemory)),
            None => Ok(value),
        }
    }

    /// スレッド `thread` が 16 ビットの形で走るときの、CPU の状態と API の入口のセグメント。
    pub(crate) fn segmented(&self, thread: ThreadId) -> Option<(SegCpu, FarGate)> {
        self.win16.system.as_ref()?.segmented(thread)
    }

    /// セレクター `selector` の記述子。
    pub(crate) fn descriptor(&self, selector: u16) -> Option<Descriptor> {
        self.win16.system.as_ref()?.selectors.find(selector)
    }

    /// 16 ビットの形で走らせた後の CPU の状態を置く。
    #[flux_rs::spec(fn(&mut Self, ThreadId, SegCpu) -> Result<(), End>)]
    pub(crate) fn set_segmented(&mut self, thread: ThreadId, cpu: SegCpu) -> Result<(), End> {
        self.win16.task(thread)?.cpu = cpu;
        Ok(())
    }

    /// 16 ビットのプログラムの関数。
    fn steps16(&self) -> Result<Steps16, End> {
        self.core.leaves.sixteen().ok_or(state("16 ビットの関数を実行に入れていない"))
    }

    /// 16 ビットの形で走っていたスレッド `thread` が `stop` で止まった。
    #[flux_rs::spec(fn(&mut Self, &mut Loans, &mut Env, ThreadId, Stop) -> Result<(), End>)]
    pub(crate) fn stopped16(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, thread: ThreadId, stop: Stop) -> Result<(), End> {
        let steps = self.steps16()?;
        (steps.stopped)(&mut Ctx::new(self, env, At { thread, eip: 0 }), Requests::new(loans), stop)
    }

    /// 16 ビットの側から呼んだ 32 ビットの関数が `value` を返した。
    #[flux_rs::spec(fn(&mut Self, &mut Env, At, u32) -> Result<(), End>)]
    pub(in crate::win) fn resume16(&mut self, env: &mut Env<'_>, at: At, value: u32) -> Result<(), End> {
        let steps = self.steps16()?;
        (steps.resumed)(&mut Ctx::new(self, env, at), value)
    }

    /// 32 ビットの側が 16 ビットの手続き `procedure` を呼んだ。
    #[flux_rs::spec(fn(&mut Self, &mut Env, At, Procedure) -> Result<(), End>)]
    pub(in crate::win) fn procedure16(&mut self, env: &mut Env<'_>, at: At, procedure: Procedure) -> Result<(), End> {
        let steps = self.steps16()?;
        (steps.procedure)(&mut Ctx::new(self, env, at), procedure)
    }
}
