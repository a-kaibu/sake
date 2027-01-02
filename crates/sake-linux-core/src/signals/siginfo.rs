//! 64 ビットの CPU の siginfo の並び。

use super::{Cause, words};
use crate::userns::Ids;

/// siginfo のバイト数。
pub const INFO_LEN: usize = 128;

/// siginfo の並び。
///
/// # 契約
/// - 後: 番号と原因の 128 バイト (64 ビットの並び)。利用者の番号は `users` で受ける側のもの @test(the_cause_is_written_as_siginfo)
#[must_use]
pub fn info(number: u8, cause: Cause, users: Ids) -> [u8; INFO_LEN] {
    let (code, fields): (u32, [u64; 4]) = match cause {
        Cause::Sent { process, user } => (0, [pair(process.number(), users.seen(user)), 0, 0, 0]),
        // (SI_TKILL は -6)
        Cause::Directed { process, user } => (6_u32.wrapping_neg(), [pair(process.number(), users.seen(user)), 0, 0, 0]),
        // (SI_KERNEL)
        Cause::Kernel => (0x80, [0; 4]),
        Cause::Child { code, process, user, status, ticks } => (code, [pair(process.number(), users.seen(user)), status.into(), ticks.into(), 0]),
        // (ptrace の停止は、止まったプロセスの番号と利用者)
        Cause::Trapped { code, process, user } => (code, [pair(process.number(), users.seen(user)), 0, 0, 0]),
        Cause::Fault { code, address } => (code, [address, 0, 0, 0]),
        Cause::Rewritten { info, .. } => return info.image(),
        // (SYS_SECCOMP は 1)
        Cause::Syscall { address, number, architecture, .. } => (1, [address, pair(number, architecture), 0, 0]),
        // (SI_TIMER は -2)
        Cause::Timer { stamp, value, overrun } => (2_u32.wrapping_neg(), [pair(stamp.id, overrun), value, 0, 0]),
        // (si_band は long、si_fd は int)
        Cause::Ready { code, band, fd } => (code, [band.into(), fd.cast_unsigned().into(), 0, 0]),
    };
    let mut out = [0; INFO_LEN];
    let bytes = u32::from(number).to_le_bytes().into_iter().chain(u32::from(cause.errno()).to_le_bytes()).chain(code.to_le_bytes()).chain([0; 4]).chain(words(&fields));
    for (slot, byte) in out.iter_mut().zip(bytes) {
        *slot = byte;
    }
    out
}

/// 二つの 32 ビットの欄を並べた 64 ビット。
fn pair(low: u32, high: u32) -> u64 {
    u64::from(high) << 32 | u64::from(low)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::pidns::Spaces;
    use crate::userns::Global;

    proptest! {
        #[test]
        fn the_cause_is_written_as_siginfo(number in 1_u8..=64, process: u32, user: u32, address: u64) {
            let fault = info(number, Cause::Fault { code: 1, address }, Ids::Initial);
            prop_assert_eq!(fault[0], number);
            prop_assert_eq!(&fault[8..12], &1_u32.to_le_bytes());
            prop_assert_eq!(&fault[16..24], &address.to_le_bytes());
            let from = Spaces::default().view(1).shown(process);
            let sent = info(number, Cause::Sent { process: from, user: Global::new(user) }, Ids::Initial);
            prop_assert_eq!(&sent[16..20], &process.to_le_bytes());
            prop_assert_eq!(&sent[20..24], &user.to_le_bytes());
            let unmapped = info(number, Cause::Sent { process: from, user: Global::new(user) }, Ids::Mapped(None));
            prop_assert_eq!(&unmapped[20..24], &65534_u32.to_le_bytes());
        }
    }
}
