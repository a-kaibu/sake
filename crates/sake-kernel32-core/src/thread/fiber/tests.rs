//! 模型のプロセスで、ファイバーの関数の任意の列を呼び、別に書いた様子と比べる。

use proptest::prelude::*;
use sake_cpu::Reg;
use sake_mem::guest::Va;
use sake_winapi::args::{DataLength, Flags};
use sake_winapi::error::WinError;
use sake_winapi::exception::Detail;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Halt};

use super::Floats;
use super::calls::{Deleting, convert_fiber_to_thread, convert_thread_to_fiber_ex, create_fiber_ex, delete_fiber, discard, is_thread_a_fiber};
use super::switch::{Switched, switch};
use crate::boundary::GATE_FIRST;
use crate::exception::thread::{Back, NO_HANDLER};

mod world;

use world::{BOTTOM, CLEANUP, Held, World};

/// 模型のスレッドの数。
const THREADS: u32 = 3;

/// 列の一手。番号は、スレッドと、作った順のファイバーを選ぶ。
#[derive(Clone, Copy, Debug)]
enum Act {
    Work(u16),
    Convert(bool),
    Revert,
    Create { floats: bool, start: u32, parameter: u32 },
    Switch { to: usize, back: Back },
    Delete(usize),
    Exit,
}

/// ファイバーのいる所。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Spot {
    On(usize),
    Fresh { start: u32, parameter: u32 },
    Slept(Held),
    Ended,
}

/// 作って消していないファイバー。
#[derive(Clone, Debug)]
struct Known {
    record: u32,
    floats: Option<Floats>,
    spot: Spot,
}

fn any_act() -> impl Strategy<Value = Act> {
    prop_oneof![
        3 => any::<u16>().prop_map(Act::Work),
        2 => any::<bool>().prop_map(Act::Convert),
        1 => Just(Act::Revert),
        3 => any::<(bool, u32, u32)>().prop_map(|(floats, start, parameter)| Act::Create { floats, start, parameter }),
        6 => (0usize..8, any::<u32>(), any::<u32>()).prop_map(|(to, ret, esp)| Act::Switch { to, back: Back { ret, esp } }),
        2 => (0usize..8).prop_map(Act::Delete),
        1 => Just(Act::Exit),
    ]
}

/// 模型のプロセスと、別に書いた様子。
struct Pair {
    world: World,
    known: Vec<Known>,
}

impl Pair {
    /// 今のスレッドの上のファイバー。
    fn current(&self) -> Option<usize> {
        self.known.iter().position(|known| known.spot == Spot::On(self.world.caller))
    }

    fn known(&mut self, index: usize) -> Result<&mut Known, TestCaseError> {
        self.known.get_mut(index).ok_or_else(|| TestCaseError::fail("ファイバーが無い"))
    }

    fn step(&mut self, act: Act) -> Result<(), TestCaseError> {
        let before = self.world.held()?;
        match act {
            Act::Work(value) => self.world.work(value)?,
            Act::Convert(floats) => {
                let answer = convert_thread_to_fiber_ex(&mut self.world, (Va::new(7), Flags(u32::from(floats))))?;
                if self.current().is_some() {
                    prop_assert_eq!(answer, Answer::fail(WinError::ALREADY_FIBER, 0));
                } else {
                    prop_assert_eq!(answer.error, None);
                    let floats = floats.then_some(Floats::FRESH);
                    self.known.push(Known { record: answer.value, floats, spot: Spot::On(self.world.caller) });
                }
                prop_assert_eq!(self.world.held()?, before);
            }
            Act::Revert => {
                let answer = convert_fiber_to_thread(&mut self.world, ())?;
                if let Some(index) = self.current() {
                    prop_assert_eq!(answer, Answer::new(1));
                    prop_assert_eq!(self.world.shown()?, 0);
                    self.known.remove(index);
                } else {
                    prop_assert_eq!(answer, Answer::fail(WinError::ALREADY_THREAD, 0));
                }
                prop_assert_eq!(self.world.held()?, before);
            }
            Act::Create { floats, start, parameter } => {
                let args = (DataLength(0), DataLength(0), Flags(u32::from(floats)), Va::new(start), Va::new(parameter));
                let answer = create_fiber_ex(&mut self.world, args)?;
                prop_assert_eq!(answer.error, None);
                let [data] = Guest::sole(&mut self.world).words(Va::new(answer.value))?;
                prop_assert_eq!(data, parameter);
                self.known.push(Known { record: answer.value, floats: floats.then_some(Floats::FRESH), spot: Spot::Fresh { start, parameter } });
                prop_assert_eq!(self.world.held()?, before);
            }
            Act::Switch { to, back } => self.switch(to, back)?,
            Act::Delete(index) => self.delete(index)?,
            Act::Exit => {
                if let Some(index) = self.current() {
                    self.known(index)?.spot = Spot::Ended;
                }
                self.world.exit()?;
            }
        }
        self.agree()
    }

    fn switch(&mut self, to: usize, back: Back) -> Result<(), TestCaseError> {
        let Some(target) = self.known.get(to).cloned() else { return Ok(()) };
        let (mut before, floats, shown) = (self.world.held()?, self.world.floats()?, self.world.shown()?);
        let switched = switch(&mut self.world, back, Va::new(target.record));
        let Some(from) = self.current() else {
            let Switched::Raise(exception) = switched? else { return Err(TestCaseError::fail("ファイバーでないスレッドが切り替わった")) };
            prop_assert_eq!(exception.eip, back.ret);
            prop_assert!(matches!(exception.detail, Detail::Access(touched) if touched.addr == shown.wrapping_add(0xB8)));
            prop_assert_eq!(self.world.held()?, before);
            return Ok(());
        };
        let mut next = match target.spot {
            Spot::On(thread) if thread == self.world.caller => {
                prop_assert_eq!(switched?, Switched::Stay);
                prop_assert_eq!(self.world.held()?, before);
                return Ok(());
            }
            Spot::On(_) | Spot::Ended => {
                prop_assert!(matches!(switched, Err(Halt::Refused(_))));
                prop_assert_eq!(self.world.held()?, before);
                return Ok(());
            }
            Spot::Fresh { start, parameter } => {
                prop_assert_eq!(switched?, Switched::Run);
                self.started(start, parameter)?
            }
            Spot::Slept(held) => {
                prop_assert_eq!(switched?, Switched::Run);
                held
            }
        };
        (next.regs.fs_base, next.regs.gs_base) = (before.regs.fs_base, before.regs.gs_base);
        prop_assert_eq!(self.world.held()?, next);
        prop_assert_eq!(self.world.floats()?, target.floats.unwrap_or(floats));
        before.regs.eip = back.ret;
        before.regs.set_reg(Reg::Esp, back.esp);
        let left = self.known(from)?;
        left.floats = left.floats.map(|_| floats);
        left.spot = Spot::Slept(before);
        self.known(to)?.spot = Spot::On(self.world.caller);
        Ok(())
    }

    /// 始める関数の先頭にいるファイバーの、あるべき様子: スタックの上の端に、戻り先・引数・例外の登録の底がある。
    fn started(&mut self, start: u32, parameter: u32) -> Result<Held, TestCaseError> {
        let now = self.world.held()?;
        let [_, top, limit] = now.edges;
        let esp = top.wrapping_sub(16);
        let words: [u32; 4] = Guest::sole(&mut self.world).words(Va::new(esp))?;
        prop_assert_eq!(words, [GATE_FIRST, parameter, NO_HANDLER, BOTTOM]);
        prop_assert_eq!(self.world.stacks.get(&limit).copied(), Some(top.wrapping_sub(limit)));
        let mut regs = sake_cpu::Regs::new(start);
        regs.set_reg(Reg::Esp, esp);
        Ok(Held { regs, edges: [top.wrapping_sub(8), top, limit], stack: Va::new(limit), callbacks: Vec::new(), value: None })
    }

    fn delete(&mut self, index: usize) -> Result<(), TestCaseError> {
        let Some(target) = self.known.get(index).cloned() else { return Ok(()) };
        let record = Va::new(target.record);
        let before = self.world.held()?;
        let deleting = delete_fiber(&mut self.world, record);
        let value = match target.spot {
            Spot::On(thread) => {
                if thread == self.world.caller {
                    prop_assert_eq!(deleting?, Deleting::EndsThread);
                } else {
                    prop_assert!(matches!(deleting, Err(Halt::Refused(_))));
                }
                return Ok(());
            }
            Spot::Slept(held) => held.value,
            Spot::Fresh { .. } | Spot::Ended => None,
        };
        prop_assert_eq!(deleting?, Deleting::Cleans(value.map(|value| (CLEANUP, value)).into_iter().collect()));
        prop_assert_eq!(discard(&mut self.world, record)?, Answer::new(0));
        prop_assert!(matches!(discard(&mut self.world, record), Err(Halt::Refused(_))));
        self.known.remove(index);
        prop_assert_eq!(self.world.held()?, before);
        Ok(())
    }

    /// 記録とスタックは、持ち主のいる分だけがあり、どのスレッドも自分のファイバーを答える。
    fn agree(&mut self) -> Result<(), TestCaseError> {
        let mut records: Vec<u32> = self.known.iter().map(|known| known.record).collect();
        records.sort_unstable();
        prop_assert_eq!(self.world.heap.blocks.keys().copied().collect::<Vec<_>>(), records);
        let resting = self.known.iter().filter(|known| matches!(known.spot, Spot::Fresh { .. } | Spot::Slept(_))).count();
        prop_assert_eq!(self.world.stacks.len(), resting.saturating_add(self.world.threads.len()));
        let current = self.current().and_then(|index| self.known.get(index)).map(|known| known.record);
        prop_assert_eq!(is_thread_a_fiber(&mut self.world, ())?, Answer::new(u32::from(current.is_some())));
        if let Some(record) = current {
            prop_assert_eq!(self.world.shown()?, record);
        }
        Ok(())
    }
}

proptest! {
    /// 任意の列の後で、どのファイバーも離れた時の自分の様子から続き、記録とスタックは余らず足りる。
    #[test]
    fn any_switches_give_every_fiber_back_its_own_state(acts in proptest::collection::vec((0usize..3, any_act()), 0..60)) {
        let mut pair = Pair { world: World::new(THREADS)?, known: Vec::new() };
        for (caller, act) in acts {
            pair.world.caller = caller;
            pair.step(act)?;
        }
    }

    /// 断る呼び出しは、エラーだけを答えて、スレッドも記録もスタックも変えない。
    #[test]
    fn refused_calls_change_nothing(flags in 2u32.., size in 0x7FFF_0001u32.., start: u32) {
        let mut world = World::new(1)?;
        let before = (world.held()?, world.shown()?, world.stacks.clone());
        let at = Va::new(start);
        let create = |world: &mut World, reserve: u32, flags: u32| create_fiber_ex(world, (DataLength(0), DataLength(reserve), Flags(flags), at, at));
        prop_assert_eq!(convert_thread_to_fiber_ex(&mut world, (at, Flags(flags)))?, Answer::fail(WinError::INVALID_PARAMETER, 0));
        prop_assert_eq!(create(&mut world, size, flags)?, Answer::fail(WinError::INVALID_PARAMETER, 0));
        prop_assert_eq!(create(&mut world, size, 0)?, Answer::fail(WinError::INVALID_PARAMETER, 0));
        prop_assert_eq!(convert_fiber_to_thread(&mut world, ())?, Answer::fail(WinError::ALREADY_THREAD, 0));
        prop_assert!(matches!(delete_fiber(&mut world, at), Err(Halt::Refused(_))));
        world.room = 0;
        prop_assert_eq!(create(&mut world, 0, 0)?, Answer::fail(WinError::NOT_ENOUGH_MEMORY, 0));
        // 記録を取れなければ、先に取ったスタックを返す。
        world.room = 1;
        while sake_winapi::alloc::Blocks::take(&mut world, 0x40, false)?.is_some() {}
        prop_assert_eq!(create(&mut world, 0, 0)?, Answer::fail(WinError::NOT_ENOUGH_MEMORY, 0));
        prop_assert_eq!(convert_thread_to_fiber_ex(&mut world, (at, Flags(0)))?, Answer::fail(WinError::NOT_ENOUGH_MEMORY, 0));
        prop_assert_eq!((world.held()?, world.shown()?, world.stacks.clone()), before);
    }
}
