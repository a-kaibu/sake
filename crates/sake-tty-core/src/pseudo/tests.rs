//! 実機 (Linux 6.18) の疑似端末で測った動き。

use proptest::prelude::*;

use super::{End, Flow, Opener, Pseudo, Refused, Queue, Readiness, Stall, Urgency, Wait};
use super::{Access, Caller, Controlling, Verdict};
use crate::{Control, Local, Termios};

fn opened() -> Pseudo {
    let mut pseudo = Pseudo::default();
    pseudo.set_locked(false);
    pseudo.open_slave(Opener::Ordinary).unwrap();
    pseudo
}

/// 非行単位の入力の設定。
fn raw(minimum: u8, time: u8) -> Termios {
    let mut bytes = Termios::default().bytes();
    bytes[12] &= !Local::CANONICAL.to_le_bytes()[0];
    bytes[17 + 5] = time;
    bytes[17 + 6] = minimum;
    Termios::read(&bytes)
}

#[test]
fn the_ends_open_and_close_like_linux() {
    let mut pseudo = Pseudo::default();
    assert_eq!(pseudo.open_slave(Opener::Ordinary), Err(Refused::Closed));
    assert_eq!(pseudo.master_read(10), Err(Stall::Wait));
    assert_eq!(pseudo.master_write(b"ab"), Ok((2, Vec::new())));
    pseudo.set_locked(false);
    pseudo.open_slave(Opener::Ordinary).unwrap();
    assert_eq!(pseudo.master_read(100), Ok(b"ab".to_vec()));
    assert_eq!(pseudo.slave_read(100, Urgency::Waiting), Err(Stall::Wait));
    pseudo.master_write(b"cd\n").unwrap();
    assert_eq!(pseudo.slave_read(100, Urgency::Waiting), Ok(b"abcd\n".to_vec()));
    assert_eq!(pseudo.slave_write(b"out\n"), Ok(4));
    assert!(!pseudo.close(End::Slave));
    assert_eq!(pseudo.ready(End::Master), Readiness { readable: true, writable: true, hung_up: true, error: false, urgent: false });
    assert_eq!(pseudo.master_read(100), Ok(b"cd\r\nout\r\n".to_vec()));
    assert_eq!(pseudo.master_read(100), Err(Stall::Broken));
    assert_eq!(pseudo.master_write(b"x\n"), Ok((2, Vec::new())));
    pseudo.open_slave(Opener::Ordinary).unwrap();
    assert_eq!(pseudo.slave_read(100, Urgency::Waiting), Ok(b"x\n".to_vec()));
    assert!(!pseudo.close(End::Master));
    assert_eq!(pseudo.ready(End::Slave), Readiness { readable: true, writable: true, hung_up: true, error: true, urgent: false });
    assert_eq!(pseudo.slave_read(100, Urgency::Waiting), Ok(Vec::new()));
    assert_eq!(pseudo.slave_write(b"q"), Err(Stall::Broken));
    assert!(pseudo.close(End::Slave));
}

#[test]
fn controls_act_like_linux() {
    let mut pseudo = opened();
    pseudo.set_packet(true);
    assert_eq!(pseudo.master_read(10), Err(Stall::Wait));
    pseudo.slave_write(b"hi").unwrap();
    assert_eq!(pseudo.master_read(10), Ok(b"\0hi".to_vec()));
    for (flow, status) in [(Flow::Stop, 4), (Flow::Start, 8)] {
        pseudo.flow(End::Slave, flow);
        assert!(pseudo.ready(End::Master).urgent);
        assert_eq!(pseudo.master_read(10), Ok(vec![status]));
    }
    pseudo.flush(End::Slave, Queue::Both);
    assert_eq!(pseudo.master_read(10), Ok(vec![3]));
    let mut without = Termios::default().bytes();
    without[1] &= !4;
    pseudo.set_termios(Termios::read(&without));
    assert_eq!(pseudo.master_read(10), Ok(vec![16]));
    pseudo.set_termios(Termios::default());
    assert_eq!(pseudo.master_read(10), Ok(vec![32]));
    pseudo.set_packet(false);

    // 従属側の TCIFLUSH はこだまを残し、元側の TCIFLUSH は捨てる。元側の TCOFLUSH は打った字を残す。
    pseudo.master_write(b"abc\n").unwrap();
    pseudo.flush(End::Slave, Queue::Input);
    assert_eq!(pseudo.slave_read(10, Urgency::Waiting), Err(Stall::Wait));
    assert_eq!(pseudo.master_read(10), Ok(b"abc\r\n".to_vec()));
    pseudo.master_write(b"abc\n").unwrap();
    pseudo.flush(End::Master, Queue::Output);
    assert_eq!(pseudo.slave_read(10, Urgency::Waiting), Ok(b"abc\n".to_vec()));
    pseudo.flush(End::Master, Queue::Input);
    assert_eq!(pseudo.master_read(10), Err(Stall::Wait));

    pseudo.flow(End::Master, Flow::Stop);
    assert_eq!(pseudo.master_write(b"q"), Err(Stall::Wait));
    pseudo.flow(End::Master, Flow::Start);
    pseudo.flow(End::Slave, Flow::Stop);
    assert_eq!(pseudo.slave_write(b"zz"), Err(Stall::Wait));
    pseudo.master_write(b"one").unwrap();
    pseudo.flow(End::Slave, Flow::Start);
    assert_eq!(pseudo.master_read(10), Err(Stall::Wait));
    pseudo.slave_write(b"W").unwrap();
    assert_eq!(pseudo.master_read(10), Ok(b"oneW".to_vec()));
    pseudo.flow(End::Slave, Flow::SendStop);
    assert_eq!(pseudo.master_read(10), Ok(vec![19]));

    assert!(pseudo.set_window([25, 0, 80, 0, 0, 0, 0, 0]));
    assert!(!pseudo.set_window([25, 0, 80, 0, 0, 0, 0, 0]));
}

#[test]
fn raw_reads_follow_the_minimum_and_the_time() {
    let mut pseudo = opened();
    pseudo.set_termios(raw(1, 0));
    assert_eq!(pseudo.slave_read(10, Urgency::Nonblocking), Err(Stall::Wait));
    pseudo.set_termios(raw(0, 0));
    assert_eq!(pseudo.slave_read(10, Urgency::Waiting), Ok(Vec::new()));
    assert!(!pseudo.ready(End::Slave).readable);
    pseudo.set_termios(raw(5, 0));
    assert_eq!(pseudo.patience(), None);
    pseudo.master_write(b"ab").unwrap();
    assert!(!pseudo.ready(End::Slave).readable);
    assert_eq!(pseudo.slave_read(10, Urgency::Waiting), Err(Stall::Wait));
    assert_eq!(pseudo.slave_read(10, Urgency::Nonblocking), Ok(b"ab".to_vec()));
    pseudo.set_termios(raw(0, 3));
    assert_eq!(pseudo.patience(), Some(Wait::FromStart(3)));
    assert_eq!(pseudo.slave_read(10, Urgency::Waiting), Err(Stall::Wait));
    assert_eq!(pseudo.slave_read(10, Urgency::Expired), Ok(Vec::new()));
    pseudo.set_termios(raw(5, 3));
    assert_eq!(pseudo.patience(), Some(Wait::BetweenBytes(3)));
    assert_eq!(pseudo.slave_read(10, Urgency::Expired), Err(Stall::Wait));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn readiness_agrees_with_reading(typed in prop::collection::vec(prop_oneof![Just(b'\n'), Just(b'a'), Just(127), Just(19), Just(17)], 0..40), minimum in 0_u8..4, canonical: bool) {
        let mut pseudo = opened();
        if !canonical {
            pseudo.set_termios(raw(minimum, 0));
        }
        if !typed.is_empty() {
            pseudo.master_write(&typed).unwrap();
        }
        let ready = pseudo.ready(End::Slave);
        let queued = pseudo.queued(End::Slave);
        let shown = pseudo.queued(End::Master);
        prop_assert_eq!(pseudo.ready(End::Master).readable, shown > 0);
        if ready.readable {
            let read = pseudo.slave_read(100, Urgency::Waiting).unwrap();
            prop_assert!(read.len() <= queued);
        } else if canonical {
            prop_assert_eq!(pseudo.slave_read(100, Urgency::Waiting), Err(Stall::Wait));
        }
    }
}

/// 端末にする操作一つ。
#[derive(Clone, Debug)]
enum Step {
    Open,
    Exclusive(bool),
    Close(End),
    Type(Vec<u8>),
    Show(usize),
    Write(Vec<u8>),
    Read(usize),
    Window([u8; 8]),
    Settings(u8, u8),
    Packet(bool),
    Flush(End, Queue),
    Flow(End, Flow),
}

fn step() -> impl Strategy<Value = Step> {
    let end = prop_oneof![Just(End::Master), Just(End::Slave)];
    let queue = prop_oneof![Just(Queue::Input), Just(Queue::Output), Just(Queue::Both)];
    let flow = prop_oneof![Just(Flow::Stop), Just(Flow::Start), Just(Flow::SendStop), Just(Flow::SendStart)];
    let text = "[a\n\x03\x13\x11]{0,6}".prop_map(String::into_bytes);
    prop_oneof![
        Just(Step::Open),
        any::<bool>().prop_map(Step::Exclusive),
        end.clone().prop_map(Step::Close),
        text.clone().prop_map(Step::Type),
        (0_usize..6).prop_map(Step::Show),
        text.prop_map(Step::Write),
        (0_usize..6).prop_map(Step::Read),
        any::<[u8; 8]>().prop_map(Step::Window),
        (0_u8..3, 0_u8..3).prop_map(|(minimum, time)| Step::Settings(minimum, time)),
        any::<bool>().prop_map(Step::Packet),
        (end.clone(), queue).prop_map(|(end, queue)| Step::Flush(end, queue)),
        (end, flow).prop_map(|(end, flow)| Step::Flow(end, flow)),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    /// どの順に操作しても、長さは頼んだ以下で、状態は `poll` の様子と食い違わない。
    #[test]
    fn any_order_of_operations_stays_consistent(steps in prop::collection::vec(step(), 0..60)) {
        let mut pseudo = opened();
        let (mut master, mut slaves) = (true, 1_u32);
        for step in steps {
            match step {
                Step::Open => slaves = slaves.saturating_add(u32::from(pseudo.open_slave(Opener::Ordinary).is_ok())),
                Step::Exclusive(exclusive) => {
                    let other = pseudo.exclusive(End::Master);
                    pseudo.set_exclusive(End::Slave, exclusive);
                    prop_assert_eq!(pseudo.exclusive(End::Slave), exclusive);
                    prop_assert_eq!(pseudo.exclusive(End::Master), other);
                    if exclusive && pseudo.connected() && !pseudo.locked() {
                        prop_assert_eq!(pseudo.clone().open_slave(Opener::Ordinary), Err(Refused::Exclusive));
                        prop_assert_eq!(pseudo.clone().open_slave(Opener::Privileged), Ok(()));
                    }
                }
                Step::Close(End::Master) if master => {
                    master = false;
                    prop_assert_eq!(pseudo.close(End::Master), slaves == 0);
                }
                Step::Close(End::Slave) if slaves > 0 => {
                    slaves = slaves.saturating_sub(1);
                    prop_assert_eq!(pseudo.close(End::Slave), slaves == 0 && !master);
                }
                Step::Close(_) => {}
                Step::Type(bytes) => {
                    if let Ok((taken, _)) = pseudo.master_write(&bytes) {
                        prop_assert!(taken <= bytes.len());
                    }
                }
                Step::Show(room) => {
                    let ready = pseudo.ready(End::Master);
                    match pseudo.master_read(room) {
                        Ok(data) => prop_assert!(data.len() <= room),
                        Err(stall) => prop_assert!(!ready.readable && (stall == Stall::Broken) == ready.hung_up),
                    }
                }
                Step::Write(bytes) => {
                    let ready = pseudo.ready(End::Slave);
                    match pseudo.slave_write(&bytes) {
                        Ok(taken) => prop_assert!(taken <= bytes.len()),
                        Err(stall) => prop_assert!((stall == Stall::Broken) != pseudo.connected() && (!ready.writable || ready.error)),
                    }
                }
                Step::Read(room) => {
                    let time = pseudo.termios().character(Control::Time);
                    let timed = !pseudo.termios().local(Local::CANONICAL) && time != 0;
                    prop_assert_eq!(pseudo.patience().is_some(), timed);
                    if let Ok(data) = pseudo.slave_read(room, Urgency::Nonblocking) {
                        prop_assert!(data.len() <= room);
                    }
                }
                Step::Window(window) => {
                    let before = pseudo.window();
                    prop_assert_eq!(pseudo.set_window(window), before != window);
                    prop_assert_eq!(pseudo.window(), window);
                }
                Step::Settings(minimum, time) => {
                    pseudo.set_termios(raw(minimum, time));
                    prop_assert_eq!(pseudo.termios(), &raw(minimum, time));
                }
                Step::Packet(on) => {
                    pseudo.set_packet(on);
                    prop_assert_eq!(pseudo.packet(), on);
                }
                Step::Flush(end, queue) => {
                    pseudo.flush(end, queue);
                    if end == End::Slave && queue != Queue::Output {
                        prop_assert_eq!(pseudo.queued(End::Slave), 0);
                    }
                }
                Step::Flow(end, flow) => {
                    pseudo.flow(end, flow);
                    if (end, flow) == (End::Slave, Flow::Stop) && pseudo.connected() {
                        prop_assert!(!pseudo.ready(End::Slave).writable);
                    }
                }
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 前面のグループは何でもできて、後ろのグループは無視できないものだけ通らない。
    #[test]
    fn the_foreground_group_may_do_anything(session in 1_u32..5, foreground in 1_u32..5, group in 1_u32..5, deaf: bool, orphaned: bool, tostop: bool) {
        let mut pseudo = opened();
        let caller = Caller { group, deaf, orphaned };
        for access in [Access::Read, Access::Write, Access::Change] {
            prop_assert_eq!(pseudo.check(access, caller), Verdict::Allowed);
        }
        let controlling = Controlling { session, foreground };
        prop_assert_eq!(pseudo.set_controlling(Some(controlling)), None);
        prop_assert_eq!(pseudo.controlling(), Some(controlling));
        if tostop {
            let mut settings = *pseudo.termios();
            let mut bytes = settings.bytes();
            bytes[13] |= 1;
            settings = Termios::read(&bytes);
            pseudo.set_termios(settings);
        }
        for access in [Access::Read, Access::Write, Access::Change] {
            let verdict = pseudo.check(access, caller);
            if group == foreground || (access == Access::Write && !tostop) {
                prop_assert_eq!(verdict, Verdict::Allowed);
            } else if access == Access::Read {
                prop_assert_eq!(verdict, if deaf || orphaned { Verdict::Refused } else { Verdict::Signal });
            } else {
                prop_assert_eq!(verdict, if deaf { Verdict::Allowed } else if orphaned { Verdict::Refused } else { Verdict::Signal });
            }
        }
        prop_assert_eq!(pseudo.set_controlling(None), Some(controlling));
    }
}
