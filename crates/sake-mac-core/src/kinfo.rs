//! `sysctl` の `{CTL_KERN, KERN_PROC, KERN_PROC_PID, pid}` が答える `struct kinfo_proc` (macOS 26 Intel、kikizake の
//! 組 dynamic)。

use sake_num::Clamped as _;

use crate::handling::{Actions, DEFAULT, IGNORE, Number};

/// `struct kinfo_proc` の大きさ。
pub const SIZE: usize = 648;
/// 置き場を渡さずに一つのプロセスの大きさを尋ねたときの答え。macOS は増える分を見込んで五つ多く言う。
pub const ASKED: u64 = 6 * 648;
/// 置き場を渡さずに、居ないプロセスの大きさを尋ねたときの答え。
pub const ASKED_ABSENT: u64 = 5 * 648;
/// 入れ物が小さい (`ENOMEM`)。
pub const NO_MEMORY: u8 = 12;

/// `p_flag`: `P_LP64` と `P_EXEC`。
const FLAGS: u32 = 0x4004;
/// `p_stat`: `SRUN`。
const RUNNING: u8 = 2;
/// `p_comm` の大きさ (0 で終わる 16 バイトまで)。
const NAME: usize = 16;
/// 何もしないときに無視する番号 (SIGURG・SIGCHLD・SIGIO・SIGWINCH・SIGINFO) の集まり。SIGCONT は入らない。
const DEFAULT_IGNORED: u32 = (1 << 15) | (1 << 19) | (1 << 22) | (1 << 27) | (1 << 28);

/// 尋ねられたプロセス。
#[derive(Clone, Copy, Debug)]
pub struct Described<'a> {
    /// 始めた時刻 (1970 年からのナノ秒)。
    pub started: u64,
    /// 番号。
    pub process: u32,
    /// 親の番号。
    pub parent: u32,
    /// 利用者とグループ。
    pub identity: Holder,
    /// 番号ごとの動作。
    pub signals: Dispositions,
    /// 実行ファイルの道。
    pub path: &'a [u8],
}

/// プロセスの持ち主。
#[derive(Clone, Copy, Debug)]
pub struct Holder {
    /// 利用者の番号。
    pub user: u32,
    /// グループの番号。
    pub group: u32,
}

/// 動作を決めた番号の集まり。
#[derive(Clone, Copy, Debug, Default)]
pub struct Dispositions {
    /// `SIG_IGN` にした番号。
    pub ignored: u32,
    /// ハンドラを置いた番号。
    pub caught: u32,
}

impl Dispositions {
    /// `sigaction` の表の決めた動作。
    ///
    /// # 契約
    /// - 後: `SIG_IGN` の番号は `ignored`、ハンドラのある番号は `caught`、`SIG_DFL` はどちらにも無い @test(the_table_of_actions_is_split)
    #[must_use]
    pub fn of(actions: &Actions) -> Dispositions {
        let mut split = Dispositions::default();
        for number in (1..32).filter_map(Number::new) {
            match actions.action(number).handler {
                DEFAULT => {}
                IGNORE => split.ignored |= number.bit(),
                _ => split.caught |= number.bit(),
            }
        }
        split
    }

    /// `p_sigignore`: `SIG_IGN` の番号と、何もしなければ無視する番号のうちハンドラの無いもの。
    const fn shown(self) -> u32 {
        (self.ignored | DEFAULT_IGNORED) & !self.caught
    }
}

/// 壁時計の時刻 (秒とナノ秒) から、実行を始めてからのナノ秒を引いた、始めた時刻。
///
/// # 契約
/// - 後: 1970 年からのナノ秒。1970 年より前にはならない @test(a_start_is_before_now)
#[must_use]
pub fn started(seconds: i64, nanos: u32, running: u64) -> u64 {
    u64::clamped(seconds).saturating_mul(1_000_000_000).saturating_add(u64::from(nanos)).saturating_sub(running)
}

/// `data` の `at` からに `value` を置く。
fn place(data: &mut [u8], at: usize, value: &[u8]) {
    for (to, byte) in data.iter_mut().skip(at).zip(value) {
        *to = *byte;
    }
}

/// そのプロセスの `struct kinfo_proc`。実行ファイルの名前は道の最後の部分の始めの 16 バイト。
///
/// # 契約
/// - 後: 大きさは [`SIZE`] で、番号・親・持ち主が欄にあり、名前は 0 で終わる @test(a_process_is_described_by_its_fields)
#[must_use]
pub fn described(process: &Described<'_>) -> Vec<u8> {
    let mut data = vec![0; SIZE];
    let Holder { user, group } = process.identity;
    let name = process.path.rsplit(|byte| *byte == b'/').next().into_iter().flatten().copied().take(NAME).collect::<Vec<u8>>();
    // p_starttime (秒とマイクロ秒)
    place(&mut data, 0, &(process.started / 1_000_000_000).to_le_bytes());
    place(&mut data, 8, &(process.started % 1_000_000_000 / 1000).to_le_bytes());
    place(&mut data, 32, &FLAGS.to_le_bytes());
    place(&mut data, 36, &[RUNNING]);
    place(&mut data, 40, &process.process.to_le_bytes());
    place(&mut data, 232, &process.signals.shown().to_le_bytes());
    place(&mut data, 236, &process.signals.caught.to_le_bytes());
    place(&mut data, 243, &name);
    // e_pcred の実と保存の番号
    for (at, number) in [(392, user), (396, user), (400, group), (404, group)] {
        place(&mut data, at, &number.to_le_bytes());
    }
    // e_ucred: 実効の利用者と、グループの並び (一つ)
    place(&mut data, 420, &user.to_le_bytes());
    place(&mut data, 424, &1u16.to_le_bytes());
    place(&mut data, 428, &group.to_le_bytes());
    // e_ppid・e_pgid・e_jobc・e_tdev (端末は無い)
    place(&mut data, 560, &process.parent.to_le_bytes());
    place(&mut data, 564, &process.process.to_le_bytes());
    place(&mut data, 568, &1u16.to_le_bytes());
    place(&mut data, 572, &u32::MAX.to_le_bytes());
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handling::Action;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn a_start_is_before_now(seconds in 0i64..1_000_000_000, nanos in 0u32..1_000_000_000, running: u64) {
            let now = u64::clamped(seconds).saturating_mul(1_000_000_000).saturating_add(u64::from(nanos));
            prop_assert_eq!(started(seconds, nanos, running), now.saturating_sub(running));
        }

        #[test]
        fn the_table_of_actions_is_split(number in 1i32..32, handler: u64) {
            let mut actions = Actions::default();
            let number = Number::new(number).unwrap();
            actions.put(number, Action { handler, ..Action::default() });
            let split = Dispositions::of(&actions);
            prop_assert_eq!(split.ignored, if handler == IGNORE { number.bit() } else { 0 });
            prop_assert_eq!(split.caught, if handler > IGNORE { number.bit() } else { 0 });
        }

        #[test]
        fn a_process_is_described_by_its_fields(started: u64, process: u32, parent: u32, user: u32, group: u32, ignored: u32, caught: u32, path in "[a-z/]{0,40}") {
            let shown = described(&Described { started, process, parent, identity: Holder { user, group }, signals: Dispositions { ignored, caught }, path: path.as_bytes() });
            let word = |at: usize| u32::from_le_bytes(*shown[at..].first_chunk().unwrap());
            prop_assert_eq!(shown.len(), SIZE);
            prop_assert_eq!((word(40), word(560), word(392), word(400)), (process, parent, user, group));
            prop_assert_eq!(word(236), caught);
            prop_assert_eq!(word(232) & caught, 0);
            prop_assert_eq!(word(232) & ignored, ignored & !caught);
            prop_assert_eq!(shown[259], 0);
        }
    }
}
