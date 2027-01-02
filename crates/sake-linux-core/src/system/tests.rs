use proptest::prelude::*;

use super::*;
use crate::little::read;
use crate::timens::{Clock, Offsets};

fn system() -> impl Strategy<Value = System> {
    let amount = || prop_oneof![0..0x1_0000_0000_u64, 0x1_0000_0000..1_u64 << 40];
    (0..1_u64 << 50, [0..1_u64 << 20, 0..1 << 20, 0..1 << 20], amount(), amount(), amount(), 1..1000_u64).prop_map(|(uptime, loads, total, free, shared, processes)| System { uptime, loads, total, free: free.min(total), shared: shared.min(total), processes })
}

/// `width` バイトの語の `index` 番目の場所。
fn at(width: usize, index: usize) -> usize {
    width.saturating_mul(index)
}

/// `start` から `periods` 回の後の時刻。
fn after(start: u64, periods: u64) -> u64 {
    start.saturating_add(PERIOD.saturating_mul(periods))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn records_can_be_read_back(system in system()) {
        for (words, width, size) in [(Words::Narrow, 4, 64), (Words::Long, 8, 112)] {
            let bytes = system.record(words);
            prop_assert_eq!(bytes.len(), size);
            let seconds = read(&bytes, 0, width);
            prop_assert!(seconds.saturating_mul(SECOND) >= system.uptime && seconds.saturating_mul(SECOND) < system.uptime.saturating_add(SECOND));
            for (index, level) in system.loads.iter().enumerate() {
                prop_assert_eq!(read(&bytes, at(width, index.saturating_add(1)), width), level << 5);
            }
            let processes = at(width, 10);
            prop_assert_eq!(read(&bytes, processes, 2), system.processes);
            let unit = read(&bytes, if width == 4 { 52 } else { 104 }, 4);
            prop_assert_eq!(unit, if width == 4 && system.total > u64::from(u32::MAX) { PAGE } else { 1 });
            for (index, amount) in [system.total, system.free, system.shared].iter().enumerate() {
                prop_assert_eq!(read(&bytes, at(width, index.saturating_add(4)), width), amount.checked_div(unit).unwrap());
            }
        }
    }

    /// 間隔の回数だけ平均を取り、分けて進めても同じになる。
    #[test]
    fn load_is_taken_every_period(start in 0..1000_u64, first in 0..400_u64, rest in 0..400_u64, active in 0..5_u64) {
        let mut whole = Load::new(start);
        let mut halves = whole;
        let mut one_by_one = whole;
        let end = after(start, first.saturating_add(rest));
        whole.advance(Passed { now: end, active });
        halves.advance(Passed { now: after(start, first), active });
        halves.advance(Passed { now: end, active });
        for period in 1..=first.saturating_add(rest) {
            one_by_one.advance(Passed { now: after(start, period), active });
        }
        prop_assert_eq!(whole, halves);
        prop_assert_eq!(whole, one_by_one);
        for level in whole.levels() {
            prop_assert!(level <= active.saturating_mul(ONE));
        }
        // (何も動かなければ減っていく)
        let busy = whole;
        whole.advance(Passed { now: end.saturating_add(PERIOD), active: 0 });
        for (idle, before) in whole.levels().iter().zip(busy.levels()) {
            prop_assert!(*idle <= before);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_texts_can_be_read_back(total in 0..1_u64 << 44, committed in any::<u64>(), up in 0..1_u64 << 60, busy in 0..1_u64 << 60, boot in 0..1_u64 << 60, loads in [0..1_u64 << 30, 0..1 << 30, 0..1 << 30]) {
        let usage = Usage { total, free: total / 3, shared: 4096, private: 8192, mapped: 12288, committed, locked: 0 };
        let text = String::from_utf8(usage.meminfo()).unwrap();
        let field = |name: &str| text.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix(':')?.strip_suffix(" kB")?.trim().parse::<u64>().ok());
        prop_assert_eq!(field("MemTotal"), Some(total / 1024));
        prop_assert_eq!(field("MemAvailable"), Some(total / 3 / 1024));
        prop_assert_eq!(field("Active"), Some(20));
        prop_assert_eq!(field("Committed_AS"), Some(committed / 1024));

        let paging = String::from_utf8(usage.vmstat()).unwrap();
        let count = |name: &str| paging.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix(' ')?.parse::<u64>().ok());
        prop_assert_eq!(count("nr_free_pages"), Some(total / 3 / 4096));
        prop_assert_eq!(count("nr_anon_pages"), Some(2));
        prop_assert_eq!(count("pswpout"), Some(0));

        let seconds = |word: &str| {
            let (whole, part) = word.split_once('.').unwrap();
            assert_eq!(part.len(), 2);
            whole.parse::<u64>().unwrap().saturating_mul(100).saturating_add(part.parse::<u64>().unwrap())
        };
        let shift = Offsets { monotonic: 0, boottime: boot.cast_signed() }.of(Clock::Boottime);
        let text = String::from_utf8(uptime(Ran { uptime: up, busy, shift })).unwrap();
        let words: Vec<_> = text.split_whitespace().map(seconds).collect();
        prop_assert_eq!(words, vec![up.saturating_add(boot) / 10_000_000, up.saturating_sub(busy) / 10_000_000]);

        let text = String::from_utf8(loadavg(loads, Tasks { runnable: 2, total: 5, last: 9 })).unwrap();
        let words: Vec<_> = text.split_whitespace().collect();
        for (word, level) in words.iter().zip(loads) {
            // (2048 分の 1 の値を 100 分の 1 にした誤差は 1 以内)
            prop_assert!(seconds(word).abs_diff(level.saturating_mul(100) / ONE) <= 1);
        }
        prop_assert_eq!(&words[3..], &["2/5", "9"]);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn statistics_add_up(times in (0_u64..1 << 50, 0_u64..1 << 50, 0_u64..1 << 50), counts in any::<[u64; 5]>()) {
        let (uptime, busy, niced) = times;
        let [booted, switches, started, running, blocked] = counts;
        let counted = Counted { uptime, busy, niced, booted, switches, started, running, blocked };
        let text = String::from_utf8(statistics(&counted)).unwrap();
        let lines: Vec<Vec<&str>> = text.lines().map(|line| line.split_ascii_whitespace().collect()).collect();
        let names: Vec<&str> = lines.iter().map(|line| line[0]).collect();
        prop_assert_eq!(names, ["cpu", "cpu0", "intr", "ctxt", "btime", "processes", "procs_running", "procs_blocked", "softirq"]);
        prop_assert_eq!(&lines[0][1..], &lines[1][1..]);
        let value = |line: usize, field: usize| lines[line][field].parse::<u64>().unwrap();
        let used = value(0, 1).saturating_add(value(0, 2));
        // (刻みへの切り捨てを二度するので、和は 1 だけ少ないことがある)
        prop_assert!((busy / 10_000_000).saturating_sub(used) <= 1);
        prop_assert_eq!(value(0, 2), niced.min(busy) / 10_000_000);
        prop_assert_eq!(value(0, 4), uptime.saturating_sub(busy) / 10_000_000);
        for (line, expected) in (3..8).zip([switches, booted, started, running, blocked]) {
            prop_assert_eq!(value(line, 1), expected);
        }
    }
}

#[test]
fn the_version_is_one_line() {
    assert_eq!(version(c"6.8.0", c"#1 SMP"), b"Linux version 6.8.0 (sake@sake) #1 SMP\n");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_name_ends_at_the_first_nul(shown in proptest::collection::vec(1_u8..=255, 0..=64), hidden in proptest::option::of(proptest::collection::vec(any::<u8>(), 0..8))) {
        let mut name = shown.clone();
        if let Some(hidden) = hidden {
            name.push(0);
            name.extend(hidden);
        }
        let text = name_setting(&name);
        prop_assert_eq!(text.split_last(), Some((&b'\n', shown.as_slice())));
    }
}
