//! 実機 (Linux 6.18) の疑似端末で測った動き。

use proptest::prelude::*;

use super::{End, Flow, Pseudo, Queue, Readiness, Stall, Urgency, Wait};
use crate::{Local, Termios};

fn opened() -> Pseudo {
    let mut pseudo = Pseudo::default();
    pseudo.set_locked(false);
    pseudo.open_slave().unwrap();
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
    assert_eq!(pseudo.open_slave(), Err(Stall::Broken));
    assert_eq!(pseudo.master_read(10), Err(Stall::Wait));
    assert_eq!(pseudo.master_write(b"ab"), Ok((2, Vec::new())));
    pseudo.set_locked(false);
    pseudo.open_slave().unwrap();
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
    pseudo.open_slave().unwrap();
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
