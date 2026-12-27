//! LSA のポリシーの権利とハンドルの性質。

use proptest::prelude::*;

use super::{Access, Asked, Policies, asked};

proptest! {
    /// 管理者に上げていないプロセスは、誰でも開ける権利だけを開け、アカウントを作る権利は拒まれる。
    #[test]
    fn the_public_rights_open_without_elevation(access in any::<u32>(), elevated in any::<bool>()) {
        let answer = asked(access, elevated);
        prop_assert_eq!(answer == Asked::Denied, !elevated && access & 0x10 != 0);
        if answer == Asked::Granted {
            prop_assert_eq!(access & !0x0811, 0);
            prop_assert!(elevated || access & 0x10 == 0);
        }
        for public in [0x1, 0x800] {
            prop_assert_eq!(asked(public, elevated), Asked::Granted);
        }
    }

    /// ハンドルは開いている間だけ知られ、閉じても他は残る。
    #[test]
    fn handles_are_distinct_until_closed(wanted in 1usize..8, gone in any::<prop::sample::Index>()) {
        let mut policies = Policies::default();
        let opened: Vec<u32> = (0..wanted).map(|at| policies.open(Access(u32::try_from(at).unwrap())).unwrap()).collect();
        let closed = gone.index(opened.len());
        prop_assert!(policies.close(opened[closed]));
        prop_assert!(!policies.close(opened[closed]));
        prop_assert!(!policies.closed(opened[0].wrapping_add(1)));
        for (at, handle) in opened.iter().enumerate() {
            prop_assert!(*handle != 0);
            prop_assert_eq!(policies.holds(*handle), at != closed);
            prop_assert_eq!(policies.closed(*handle), at == closed);
            prop_assert_eq!(policies.access(*handle), (at != closed).then(|| Access(u32::try_from(at).unwrap())));
        }
    }
}
