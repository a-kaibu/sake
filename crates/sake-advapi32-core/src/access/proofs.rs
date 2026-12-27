use super::member::other_account;
use super::{Asked, Decision, Desired, Held, MAXIMUM_ALLOWED, Mapping};

#[kani::proof]
fn access_masks() {
    let mapping = Mapping { read: kani::any(), write: kani::any(), execute: kani::any(), all: kani::any() };
    let mask: u32 = kani::any();
    let mapped = mapping.map(mask);
    assert_eq!(mapped & mask & 0x0FFF_FFFF, mask & 0x0FFF_FFFF);
    if mask & 0xF000_0000 == 0 {
        assert_eq!(mapped, mask);
    }
    let held: u32 = kani::any();
    assert_eq!(Held(held).all(Desired(mask)), held | mask == held);
    assert_eq!(Held(held).any(Desired(mask)), held & mask != 0);
    assert_eq!(Desired(mask).asked() == Asked::Generic, mask >> 28 != 0);
    assert_eq!(Desired(mask).asked() == Asked::Listed, mask & !0x021F_FFFF == 0);
}

#[kani::proof]
fn access_decisions() {
    let (held, desired): (u32, u32) = (kani::any(), kani::any());
    let decision = Decision::of(Held(held), Desired(desired));
    if decision.status {
        assert!(decision.granted != 0 && decision.granted & !held == 0);
        assert_eq!(desired & !MAXIMUM_ALLOWED & !decision.granted, 0);
    } else {
        assert_eq!(decision, Decision::DENIED);
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn access_members() {
    let [a, b, c, rid]: [u32; 4] = kani::any();
    let machine_users = a == 1_935_655_697 && b == 854_245_398 && c == 1_177_238_915 && rid == 513;
    assert!(other_account([a, b, c, rid]).is_none() == machine_users);
}
