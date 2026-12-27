//! スレッドの番と、実行の止まり方。

use kome::{AddrWidth, InstanceId, Limits, Prot, Resource};
use proptest::prelude::*;
use sake_core::end::Broken;
use sake_core::host::Control;
use sake_guestmem::region::VecRegion;
use sake_isa::{Addr64, Bus as _};
use sake_process::abort::{Abort, Spent, remaining};
use sake_process::space::{Ran, Space, Why};

use crate::space::{alone, holding, ran};

proptest! {
    /// スレッドをどの順に終わらせても、残りのスレッドは動き、アドレス空間はそのまま。最後の一つは終わらせられない。
    #[test]
    fn a_thread_ends_without_ending_the_space(order in Just([0usize, 1, 2, 3]).prop_shuffle(), kept in 1..4usize) {
        let (mut spaces, process) = holding(&[(0x1000..0x2000, b"a")]);
        let mut space = spaces.of(process);
        let threads = [(); 4].map(|()| space.thread().unwrap());
        let (left, ended) = order.split_at(kept);
        for who in ended {
            prop_assert_eq!(space.end_thread(threads[*who]), Ok(()));
            prop_assert!(space.turn(threads[*who], 1, |_| None, |_, _| ran(Why::Budget, 1)).is_err());
            prop_assert!(space.resume(threads[*who]).is_err());
        }
        for who in left {
            let done = space.turn(threads[*who], 1, |_| None, |memory, _| {
                let mut byte = [0];
                assert_eq!(memory.load(Addr64::new(0x1000), &mut byte).ok().map(|()| byte), Some(*b"a"));
                ran(Why::Budget, 1)
            });
            prop_assert!(done.is_ok());
        }
        if let [last] = left {
            prop_assert_eq!(space.end_thread(threads[*last]), Err(Abort::Broken(Broken::State("最後のスレッドを終わらせた"))));
        } else {
            prop_assert_eq!(space.finish(), Ok(()));
        }
    }
}

struct Stopping(bool);

impl Control for Stopping {
    fn begin(&mut self) -> InstanceId {
        InstanceId::new(1)
    }

    fn halted(&mut self) -> bool {
        self.0
    }
}

#[test]
fn a_run_goes_on_until_the_host_or_the_limit_stops_it() {
    for (halted, steps, limit, answer) in [
        (false, 0, 10, Ok(10)),
        (false, 9, 10, Ok(1)),
        (false, 10, 10, Err(Abort::StepLimit)),
        (false, 11, 10, Err(Abort::StepLimit)),
        (false, 0, u64::MAX, Ok(u64::MAX)),
        (true, 0, 10, Err(Abort::Halted)),
        (true, 10, 10, Err(Abort::Halted)),
    ] {
        assert_eq!(remaining(&mut Stopping(halted), Spent { steps, limit }), answer);
    }
}

/// 命令の数を使い切ったスレッドはそのまま次へ進み、他の理由で止まったスレッドは、戻すまで進まない。
#[test]
fn a_thread_waits_until_it_is_resumed() {
    let (mut spaces, process) = alone(Limits::DEFAULT, AddrWidth::Bits64);
    let mut space = spaces.of(process);
    space.place(&(0x1000..0x2000), Prot::READ_WRITE, &[]).unwrap().unwrap();
    let thread = space.thread().unwrap();
    let first = space.turn(thread, 7, |_| None, |_, budget| ran(Why::Budget, budget)).unwrap();
    assert_eq!(first, Ran { exit: Why::Budget, why: Why::Budget, steps: 7 });
    // 実行の中で書いた内容は、実行の後に見える。
    let trapped = space.turn(thread, 1, |_| None, |memory, _| {
        memory.store(Addr64::new(0x1000), b"in").unwrap();
        ran(Why::Trap, 1)
    });
    assert_eq!(trapped, Ok(Ran { exit: Why::Trap, why: Why::Trap, steps: 1 }));
    let mut seen = [0; 2];
    assert!(space.read(0x1000, &mut seen).unwrap());
    assert_eq!(&seen, b"in");
    let idle = |space: &mut Space<'_, VecRegion>| assert!(matches!(space.turn(thread, 1, |_| None, |_, _| ran(Why::Trap, 1)), Err(Abort::Broken(Broken::Kernel(_)))));
    idle(&mut space);
    space.resume(thread).unwrap();
    assert!(matches!(space.resume(thread), Err(Abort::Broken(Broken::Kernel(_)))));
    // 触れられない番地で止まったスレッドも、戻すまで進まない。
    let faulted = space.turn(thread, 1, |_| None, |memory, _| {
        assert!(memory.load(Addr64::new(0x9000), &mut [0]).is_err());
        ran(Why::Fault, 0)
    });
    assert_eq!(faulted, Ok(Ran { exit: Why::Fault, why: Why::Fault, steps: 0 }));
    idle(&mut space);
    assert_eq!(space.finish(), Ok(()));
}

/// 実行器の障害と、理由の無いメモリの失敗は、ゲストの結果にせず実行を止める。
#[test]
fn a_broken_run_stops_the_process() {
    for (broken, answer) in [(Err(Broken::Executor("誤り")), Broken::Executor("誤り")), (ran(Why::Fault, 0), Broken::State("メモリの失敗の理由が無い"))] {
        let (mut spaces, process) = alone(Limits::DEFAULT, AddrWidth::Bits32);
        let mut space = spaces.of(process);
        let thread = space.thread().unwrap();
        assert_eq!(space.turn(thread, 1, |_| None, |_, _| broken), Err(Abort::Broken(answer)));
    }
    let (mut spaces, process) = alone(Limits::DEFAULT.with_threads(0), AddrWidth::Bits32);
    let mut space = spaces.of(process);
    assert_eq!(space.thread(), Err(Abort::Limit(Resource::Threads)));
    assert_eq!(space.finish(), Ok(()));
}
