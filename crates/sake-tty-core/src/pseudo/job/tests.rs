//! 後ろのグループの判断の試験。

use proptest::prelude::*;

use super::super::{Access, Caller, Controlling, Pseudo, Termios, Verdict};

/// 錠を外して従属側を開いた端末。
fn opened() -> Pseudo {
    let mut pseudo = Pseudo::default();
    pseudo.set_locked(false);
    assert_eq!(pseudo.open_slave(super::super::Opener::Ordinary), Ok(()));
    pseudo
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
            let mut bytes = pseudo.termios().bytes();
            bytes[13] |= 1;
            pseudo.set_termios(Termios::read(&bytes));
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
