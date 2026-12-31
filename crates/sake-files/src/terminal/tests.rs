use proptest::prelude::*;
use sake_tty_core::{Access as Use, Caller, End, Urgency, Verdict};

use crate::path::{From, Path};
use crate::terminal::{Aim, Claim, Claimant, Ending, Handover, Raise, Raised};
use crate::tests::files;
use crate::{Access, Create, Failure, Identity, LastLink, Open, Process, Refusal, Status};

const fn read_write() -> Open {
    Open { access: Access::ReadWrite, status: Status::NONE, create: Create::No, link: LastLink::Follow, truncate: false, directory: false, largest: None, close_on_exec: false, kept: 0 }
}

const fn at(name: &[u8]) -> Path<'_> {
    Path { from: From::Current, name }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// 元側を開くと従属側の名前ができ、元側を閉じると消える。閉じた番号は、両側が閉じるまで使わない。
    #[test]
    fn the_master_makes_the_slave_name(typed in "[a-z]{1,8}", slave_first: bool) {
        let mut files = files();
        files.show_devices(Identity { user: 0, group: 0 }).unwrap();
        let master = files.open(at(b"/dev/ptmx"), read_write()).unwrap();
        prop_assert_eq!(files.terminal_of(master), Ok(Some((0, End::Master))));
        prop_assert_eq!(files.open(at(b"/dev/pts/0"), read_write()), Err(Failure::Refused(Refusal::Io)));
        files.terminal(master, |_, pseudo| pseudo.set_locked(false)).unwrap();
        let slave = files.open(at(b"/dev/pts/0"), read_write()).unwrap();
        prop_assert_eq!(files.terminal_of(slave), Ok(Some((0, End::Slave))));
        let line = [typed.as_bytes(), b"\n"].concat();
        files.terminal(master, |_, pseudo| pseudo.master_write(&line)).unwrap();
        prop_assert!(files.ready(slave).unwrap().read);
        let read = files.terminal(slave, |_, pseudo| pseudo.slave_read(100, Urgency::Waiting)).unwrap();
        prop_assert_eq!(read, Some(Ok(line)));
        let (first, second) = if slave_first { (slave, master) } else { (master, slave) };
        files.close(first).unwrap();
        if !slave_first {
            prop_assert!(files.ready(slave).unwrap().ended);
            prop_assert!(files.open(at(b"/dev/pts/0"), read_write()).is_err());
            let next = files.open(at(b"/dev/ptmx"), read_write()).unwrap();
            prop_assert_eq!(files.terminal_of(next), Ok(Some((1, End::Master))));
            files.close(next).unwrap();
        }
        files.close(second).unwrap();
        prop_assert!(files.open(at(b"/dev/pts/0"), read_write()).is_err());
        let again = files.open(at(b"/dev/ptmx"), read_write()).unwrap();
        prop_assert_eq!(files.terminal_of(again), Ok(Some((0, End::Master))));
    }

    /// 制御端末は一つのセッションのもので、子は写して持ち、長が手放せば誰も持たない。
    #[test]
    fn sessions_hold_their_terminal(session in 100_u32..200, other in 200_u32..300, ending in prop_oneof![Just(Ending::Released), Just(Ending::Exited)]) {
        let mut files = files();
        files.show_devices(Identity { user: 0, group: 0 }).unwrap();
        prop_assert_eq!(files.open(at(b"/dev/tty"), read_write()), Err(Failure::Refused(Refusal::NoControllingTerminal)));
        let master = files.open(at(b"/dev/ptmx"), read_write()).unwrap();
        let claimant = Claimant { session, group: session };
        files.adopt_terminal(0, claimant).unwrap();
        prop_assert_eq!(files.controlling_terminal(), Some(0));
        files.terminal(master, |_, pseudo| pseudo.set_locked(false)).unwrap();
        let own = files.open(at(b"/dev/tty"), read_write()).unwrap();
        prop_assert_eq!(files.terminal_of(own), Ok(Some((0, End::Slave))));
        // (他のセッションは、特権で奪うときだけ)
        files.leave_terminal();
        let stranger = Claimant { session: other, group: other };
        prop_assert_eq!(files.claim_terminal(0, stranger, Claim::Gently), Err(Failure::Refused(Refusal::NotPermitted)));
        files.adopt_terminal(0, stranger).unwrap();
        prop_assert_eq!(files.controlling_terminal(), None);
        files.claim_terminal(0, stranger, Claim::Steal).unwrap();
        prop_assert_eq!(files.claim_terminal(0, stranger, Claim::Gently), Ok(()));
        let background = Caller { group: session, deaf: false, orphaned: false };
        prop_assert_eq!(files.terminal_verdict(0, Use::Read, background), Verdict::Signal);
        prop_assert_eq!(files.terminal_verdict(1, Use::Read, background), Verdict::Allowed);
        files.set_foreground(Handover { number: 0, group: session });
        files.raise_foreground(0, Raise::Interrupt);
        prop_assert_eq!(files.take_raised(), vec![Raised { aim: Aim::Group(session), signal: Raise::Interrupt }]);
        prop_assert_eq!(files.terminal_verdict(0, Use::Read, background), Verdict::Allowed);
        let child = Process(9999);
        files.fork(child).unwrap();
        prop_assert_eq!(files.terminal_of_process(child).map(|(number, held)| (number, held.session, held.foreground)), Some((0, other, session)));
        files.disband_terminal(ending);
        prop_assert_eq!(files.controlling_terminal(), None);
        prop_assert_eq!(files.terminal_of_process(child), None);
        let hangup = Raised { aim: Aim::Group(session), signal: Raise::Hangup };
        let resume = Raised { aim: Aim::Group(session), signal: Raise::Continue };
        prop_assert_eq!(files.take_raised(), if ending == Ending::Released { vec![hangup, resume] } else { vec![hangup] });
        files.raise_group(other, Raise::Window);
        prop_assert_eq!(files.take_raised(), vec![Raised { aim: Aim::Group(other), signal: Raise::Window }]);
    }
}
