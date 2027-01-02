//! シグナルを記述子で読む (`signalfd`) ときの、取り出しと `signalfd_siginfo` の並び。

use sake_num::{Absent, OrAbsent as _};

use crate::signal::Signal;
use super::siginfo::{INFO_LEN, info};
use super::{Cause, ProcessSignals, Queue, Signals, Waiting};
use crate::userns::Ids;

/// `signalfd_siginfo` のバイト数。
pub const RECORD_LEN: usize = 128;

impl Signals {
    /// このスレッドに残っているシグナル (止めていないものも)。
    ///
    /// # 契約
    /// - 後: 番号 1 を最下位のビットとする、両方の列の並び @test(sake-linux-core signals::descriptor::tests::a_descriptor_takes_the_set_in_delivery_order)
    #[must_use]
    pub fn raised(&self, process: &ProcessSignals) -> u64 {
        let mut set = process.queued();
        for waiting in &self.pending {
            set |= waiting.signal.bit();
        }
        set
    }

    /// 残っているシグナルのうち `set` にあるものを一つ取り出す。スレッドの列が先で、列の中は配る順。
    ///
    /// # 契約
    /// - 後: 取り出したものは列から無くなる。無ければ `None` で何も変えない @test(sake-linux-core signals::descriptor::tests::a_descriptor_takes_the_set_in_delivery_order)
    pub fn dequeue(&mut self, process: &mut ProcessSignals, set: u64) -> Option<(Signal, Cause)> {
        let wanted = |signal: Signal| set & signal.bit() != 0;
        let (queue, index) = match Self::first(&self.pending, wanted) {
            Some((index, _)) => (Queue::Thread, index),
            None => (Queue::Process, Self::first(&process.pending, wanted)?.0),
        };
        let Waiting { signal, cause } = self.take(process, queue, index);
        Some((signal, cause))
    }
}

/// siginfo の原因ごとの欄の使い方 (Linux の `siginfo_layout`)。
#[derive(Clone, Copy)]
enum Layout {
    /// 送ったプロセスと利用者。
    Kill,
    /// 送ったプロセスと利用者と値。
    Queued,
    /// POSIX のタイマーの番号と過ぎた回数と値。
    Timer,
    /// 終わった子。
    Child,
    /// 失敗した番地。
    Fault,
    /// 用意のできた記述子と旗 (SIL_POLL)。
    Poll,
}

/// `code` と番号 `number` の欄の使い方。
const fn layout(number: u8, code: i32) -> Layout {
    match (number, code) {
        // (SI_TIMER は -2)
        (_, -2) => Layout::Timer,
        // (SI_TKILL は -6)
        (_, -6) => Layout::Kill,
        (_, i32::MIN..=-1) => Layout::Queued,
        // (SI_USER と SI_KERNEL)
        (_, 0 | 0x80..=i32::MAX) => Layout::Kill,
        // (SIGCHLD の CLD_*)
        (17, _) => Layout::Child,
        // (SIGILL・SIGTRAP・SIGBUS・SIGFPE・SIGSEGV)
        (4 | 5 | 7 | 8 | 11, _) => Layout::Fault,
        // (SIGCHLD と失敗のシグナルでなく、POLL_IN から POLL_HUP までの番号 1..=6 は知らせの欄。SIGSYS は seccomp)
        (number, 1..=6) if number != 31 => Layout::Poll,
        _ => Layout::Kill,
    }
}

/// `image` の `at` からの 4 バイト。
fn word(image: &[u8; INFO_LEN], at: usize) -> [u8; 4] {
    image.get(at..).and_then(|rest| rest.first_chunk()).copied().absent(Absent::PastEnd, [0; 4])
}

/// `signalfd_siginfo` の並び。
///
/// # 契約
/// - 後: 番号・si_code と、原因の使う欄の 128 バイト。利用者の番号は `users` で受ける側のもの @test(sake-linux-core signals::descriptor::tests::the_record_keeps_the_fields_of_the_cause)
#[must_use]
pub fn record(number: u8, cause: Cause, users: Ids) -> [u8; RECORD_LEN] {
    let image = info(number, cause, users);
    let code = word(&image, 8);
    // (64 ビットの siginfo の欄を、signalfd_siginfo の欄へ移す: (移す先, 元))
    let fields: &[(usize, usize)] = match layout(number, i32::from_le_bytes(code)) {
        // pid, uid
        Layout::Kill => &[(12, 16), (16, 20)],
        // pid, uid, int, ptr
        Layout::Queued => &[(12, 16), (16, 20), (44, 24), (48, 24), (52, 28)],
        // tid, overrun, int, ptr
        Layout::Timer => &[(24, 16), (32, 20), (44, 24), (48, 24), (52, 28)],
        // pid, uid, status, utime, stime
        Layout::Child => &[(12, 16), (16, 20), (40, 24), (56, 32), (60, 36), (64, 40), (68, 44)],
        // addr
        Layout::Fault => &[(72, 16), (76, 20)],
        // band, fd
        Layout::Poll => &[(28, 16), (20, 24)],
    };
    let mut out = [0; RECORD_LEN];
    let head = [(0, u32::from(number).to_le_bytes()), (4, word(&image, 4)), (8, code)];
    let moved = fields.iter().map(|&(to, from)| (to, word(&image, from)));
    for (to, bytes) in head.into_iter().chain(moved) {
        for (slot, byte) in out.iter_mut().skip(to).zip(bytes) {
            *slot = byte;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::pidns::Shown;
    use crate::userns::Global;

    proptest! {
        #[test]
        fn a_descriptor_takes_the_set_in_delivery_order(numbers in prop::collection::vec(1_u8..=31, 0..8), set: u64) {
            let (mut signals, mut process) = (Signals::default(), ProcessSignals::default());
            for &number in &numbers {
                signals.post(&mut process, Signal::numbered(number.into()).unwrap(), Cause::Kernel, Queue::Process);
            }
            let raised = signals.raised(&process);
            let mut taken = 0_u64;
            while let Some((signal, _)) = signals.dequeue(&mut process, set) {
                prop_assert!(set & signal.bit() != 0);
                prop_assert!(taken & signal.bit() == 0);
                taken |= signal.bit();
            }
            prop_assert_eq!(taken, raised & set);
            prop_assert_eq!(signals.raised(&process), raised & !set);
        }

        #[test]
        fn the_record_keeps_the_fields_of_the_cause(process: u32, user: u32, status: u32, ticks: u32, address: u64) {
            let sent = record(10, Cause::Sent { process: Shown::initial(process), user: Global::new(user) }, Ids::Initial);
            prop_assert_eq!(&sent[0..4], &10_u32.to_le_bytes());
            prop_assert_eq!(&sent[12..16], &process.to_le_bytes());
            prop_assert_eq!(&sent[16..20], &user.to_le_bytes());
            let child = record(17, Cause::Child { code: 1, process: Shown::initial(process), user: Global::new(user), status, ticks }, Ids::Initial);
            prop_assert_eq!(&child[40..44], &status.to_le_bytes());
            prop_assert_eq!(&child[56..60], &ticks.to_le_bytes());
            let fault = record(11, Cause::Fault { code: 1, address }, Ids::Initial);
            prop_assert_eq!(&fault[72..80], &address.to_le_bytes());
            prop_assert_eq!(&fault[12..16], &[0; 4]);
        }
    }
}
