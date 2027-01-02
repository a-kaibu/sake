//! 使った時間の関数を、偽の触る所で呼ぶ。

use kome::Instant;
use proptest::prelude::*;
use sake_winapi::args::Handle;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::{Spent, TICK, get_process_times, get_system_time_adjustment, get_system_times, get_thread_times, query_process_cycle_time, query_thread_cycle_time};
use crate::handles::Object;
use crate::testing::Bytes;
use crate::thread::access::{CURRENT_PROCESS, CURRENT_THREAD};
use crate::thread::records::Lifespan;

const OUT: u32 = 0x2_0000;

struct State {
    memory: Bytes,
    life: Lifespan,
}

impl Spent for State {
    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(&mut self.memory)
    }

    fn object(&self, _: Handle) -> Option<Object> {
        None
    }

    fn caller(&self) -> Result<u32, Halt> {
        Ok(7)
    }

    fn process_life(&self) -> Lifespan {
        self.life
    }

    fn thread_life(&self, id: u32) -> Option<Lifespan> {
        (id == 7).then_some(self.life)
    }

    fn busy_nanos(&self) -> u64 {
        self.life.spent
    }

    fn now(&self) -> Instant {
        Instant::from_nanos(self.life.exited)
    }
}

fn long(state: &mut State, at: u32) -> Option<u64> {
    state.guest().read::<8>(Va::new(at)).ok().map(u64::from_le_bytes)
}

proptest! {
    #[test]
    fn times_are_written_in_whole_ticks(created in any::<u64>(), spent in 0_u64..1_000_000_000_000, thread in any::<bool>()) {
        let mut state = State { memory: Bytes::default(), life: Lifespan { created, exited: 0, spent } };
        let [first, second, third, fourth] = [0_u32, 8, 16, 24].map(|at| Va::new(OUT.saturating_add(at)));
        let answer = if thread {
            get_thread_times(&mut state, (CURRENT_THREAD, first, second, third, fourth))
        } else {
            get_process_times(&mut state, (CURRENT_PROCESS, first, second, third, fourth))
        };
        prop_assert_eq!(answer.map(|answer| answer.value).ok(), Some(1));
        prop_assert_eq!(long(&mut state, OUT), Some(created));
        prop_assert_eq!(long(&mut state, OUT.saturating_add(16)), Some(0));
        let user = long(&mut state, OUT.saturating_add(24)).unwrap();
        prop_assert!(user.is_multiple_of(TICK) && user <= spent / 100);
    }

    #[test]
    fn system_times_skip_null(uptime in 0_u64..1_000_000_000_000_000, spent in 0_u64..1_000_000_000) {
        let mut state = State { memory: Bytes::default(), life: Lifespan { created: 0, exited: uptime, spent } };
        let answer = get_system_times(&mut state, (Va::new(0), Va::new(OUT), Va::new(OUT.saturating_add(8))));
        prop_assert_eq!(answer.map(|answer| answer.value).ok(), Some(1));
        let kernel = long(&mut state, OUT).unwrap();
        let user = long(&mut state, OUT.saturating_add(8)).unwrap();
        prop_assert!(kernel.is_multiple_of(TICK) && user.is_multiple_of(TICK));
    }
}

proptest! {
    /// サイクル数はスレッドとプロセスの使ったナノ秒そのもの。
    #[test]
    fn cycles_are_the_spent_nanoseconds(spent in any::<u64>(), thread in any::<bool>()) {
        let mut state = State { memory: Bytes::default(), life: Lifespan { created: 0, exited: 0, spent } };
        let answer = if thread {
            query_thread_cycle_time(&mut state, (CURRENT_THREAD, Va::new(OUT)))
        } else {
            query_process_cycle_time(&mut state, (CURRENT_PROCESS, Va::new(OUT)))
        };
        prop_assert_eq!(answer.map(|answer| answer.value).ok(), Some(1));
        prop_assert_eq!(long(&mut state, OUT), Some(spent));
    }

    /// 調整は間隔と同じで、止めていない。
    #[test]
    fn the_clock_is_not_adjusted(spent in any::<u64>()) {
        let mut state = State { memory: Bytes::default(), life: Lifespan { created: 0, exited: 0, spent } };
        let [first, second, third] = [0_u32, 4, 8].map(|at| Va::new(OUT.saturating_add(at)));
        prop_assert_eq!(get_system_time_adjustment(&mut state, (first, second, third)).map(|answer| answer.value).ok(), Some(1));
        prop_assert_eq!(long(&mut state, OUT), Some(TICK | (TICK << 32)));
        prop_assert_eq!(state.guest().read::<4>(third).ok().map(u32::from_le_bytes), Some(0));
    }
}
