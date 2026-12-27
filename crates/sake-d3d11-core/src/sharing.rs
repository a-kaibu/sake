//! 共有の資源のハンドル。
//!
//! ハンドルはカーネルのハンドルの形 (下の 2 ビットが 2、上の 2 ビットが 1) で、渡した順に 4 ずつ進む
//! (guest/d3d11handle.golden の答えは形と、同じ資源なら同じ値であること)。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

/// 一つ目に渡すハンドル。
const FIRST: u32 = 0x4000_0002;

/// 渡したハンドルと相手。相手が消えても番号は使い直さない。
#[derive(Debug, Clone, PartialEq, Eq, Save)]
pub struct Handles<T> {
    /// 渡した順の相手。
    #[save(1)]
    targets: Vec<T>,
}

impl<T> Default for Handles<T> {
    fn default() -> Self {
        Handles { targets: Vec::new() }
    }
}

impl<T: Copy + PartialEq> Handles<T> {
    /// `target` のハンドル。初めての相手には次の番号を渡す。
    ///
    /// # 契約
    /// - 拒む: 番号が 32 ビットを超えるなら `None`
    /// - 後: 同じ相手には同じハンドル、違う相手には違うハンドル @test(a_handle_finds_its_target)
    pub fn give(&mut self, target: T) -> Option<u32> {
        let at = self.targets.iter().position(|known| *known == target).absent(Absent::NotFound, self.targets.len());
        let handle = u32::try_from(at).ok()?.checked_mul(4)?.checked_add(FIRST)?;
        if at == self.targets.len() {
            self.targets.push(target);
        }
        Some(handle)
    }

    /// ハンドル `handle` の相手。
    ///
    /// # 契約
    /// - 拒む: 渡したことのない値は `None`
    /// - 後: [`Handles::give`] の相手 @test(a_handle_finds_its_target)
    #[must_use]
    pub fn find(&self, handle: u32) -> Option<T> {
        let past = handle.checked_sub(FIRST)?;
        if past & 3 != 0 {
            return None;
        }
        self.targets.get(sake_num::host_len(past.wrapping_shr(2))).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::Handles;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn a_handle_finds_its_target(targets in proptest::collection::vec(0u8..8, 0..16), other: u32) {
            let mut handles = Handles::default();
            let given: Vec<u32> = targets.iter().map(|target| handles.give(*target).unwrap()).collect();
            for (target, handle) in targets.iter().zip(&given) {
                prop_assert_eq!(handles.find(*handle), Some(*target));
                prop_assert_eq!(handle & 0xC000_0003, 0x4000_0002);
                prop_assert_eq!(handles.give(*target), Some(*handle));
            }
            prop_assert_eq!(handles.find(other).is_some(), given.contains(&other));
        }
    }
}
