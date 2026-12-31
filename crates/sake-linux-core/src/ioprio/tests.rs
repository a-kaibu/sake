use proptest::prelude::*;

use super::{assigned, reported, whom, IoPriority};
use crate::errno::Errno;
use crate::priority::{Holder, Named, Niceness, Which};

fn holder() -> impl Strategy<Value = Holder> {
    (1_u32..6, 1_u32..4, 0_u32..3, -20_i32..=19, any::<u16>()).prop_map(|(process, group, user, nice, io)| Holder { process, group, user, niceness: Niceness::clamped(nice), io: IoPriority(io) })
}

fn which() -> impl Strategy<Value = Which> {
    prop_oneof![(1_u32..8).prop_map(Which::Process), (1_u32..5).prop_map(Which::Group), (0_u32..4).prop_map(Which::User)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn values_are_judged_like_linux(value in any::<u32>(), privileged in any::<bool>()) {
        let class = (value / 0x2000) % 8;
        let wanted = match class {
            0 if value % 8 == 0 => Ok(value),
            1 if !privileged => Err(Errno::NotPermitted),
            1..=3 => Ok(value),
            _ => Err(Errno::Invalid),
        };
        let parsed = IoPriority::parsed(value, privileged).map(|io| u32::from(io.raw()));
        prop_assert_eq!(parsed, wanted.map(|value| value % 0x1_0000));
    }

    #[test]
    fn only_a_chosen_class_is_inherited(raw in any::<u16>()) {
        let io = IoPriority(raw);
        let chosen = (raw / 0x2000) % 8 != 0;
        prop_assert_eq!(io.inherited(), if chosen { io } else { IoPriority::default() });
    }

    #[test]
    fn an_unset_priority_follows_niceness(raw in any::<u16>(), nice in -20_i32..=19) {
        let value = IoPriority(raw).effective(Niceness::clamped(nice));
        if (raw / 0x2000) % 8 == 0 {
            prop_assert_eq!(i32::from(value), 0x4000_i32.saturating_add(nice.saturating_add(20) / 5));
        } else {
            prop_assert_eq!(value, raw);
        }
    }

    #[test]
    fn kinds_are_counted_from_one(caller in holder(), kind in 1_u32..4, who in 1_u32..5) {
        let named = whom(Named { which: kind, who }, &caller).unwrap();
        prop_assert_eq!(named, match kind { 1 => Which::Process(who), 2 => Which::Group(who), _ => Which::User(who) });
        prop_assert_eq!(whom(Named { which: 0, who }, &caller), Err(Errno::Invalid));
        prop_assert_eq!(whom(Named { which: kind.saturating_add(3), who }, &caller), Err(Errno::Invalid));
    }

    #[test]
    fn the_answer_is_the_strongest(holders in prop::collection::vec(holder(), 0..6), which in which()) {
        let values: Vec<u16> = holders.iter().filter(|holder| which.covers(holder)).map(|holder| match which {
            Which::Process(_) => holder.io.raw(),
            Which::Group(_) | Which::User(_) => holder.io.effective(holder.niceness),
        }).collect();
        prop_assert_eq!(reported(&holders, which), values.into_iter().min().ok_or(Errno::NoProcess));
    }

    #[test]
    fn others_stop_the_change(holders in prop::collection::vec(holder(), 0..6), user in 0_u32..3, which in which()) {
        let covered: Vec<Holder> = holders.iter().copied().filter(|holder| which.covers(holder)).collect();
        let allowed: Vec<u32> = covered.iter().take_while(|holder| user == 0 || user == holder.user).map(|holder| holder.process).collect();
        let wanted = if allowed.len() < covered.len() {
            Err(Errno::NotPermitted)
        } else if covered.is_empty() {
            Err(Errno::NoProcess)
        } else {
            Ok(())
        };
        prop_assert_eq!(assigned(&holders, user, which), (allowed, wanted));
    }
}
