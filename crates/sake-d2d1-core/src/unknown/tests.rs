use proptest::prelude::*;

use super::*;
use crate::cases::D2d1Case;
use crate::drawing::refused;

/// 番地 1 の物の参照の数。
struct One(u32);

impl References for One {
    fn add_ref(&mut self, at: u32) -> Result<u32, Halt> {
        if at != 1 {
            return Err(refused(D2d1Case::NotObject));
        }
        self.0 = self.0.wrapping_add(1);
        Ok(self.0)
    }
}

proptest! {
    #[test]
    fn each_call_counts_one(before in 0..1000u32, calls in 1..8u32) {
        let mut objects = One(before);
        for call in 1..=calls {
            let answer = add_ref(Counting { objects: &mut objects }, (ComObject(1),));
            prop_assert_eq!(answer, Ok(Answer::new(before.wrapping_add(call))));
        }
        let other = add_ref(Counting { objects: &mut objects }, (ComObject(2),));
        prop_assert!(other.is_err());
    }
}
