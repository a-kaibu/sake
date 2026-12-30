//! 並べた `struct stat` を欄の位置 (xnu の bsd/sys/stat.h) で読み戻し、`utimes` の時刻を広い整数で数え直す。

use proptest::prelude::*;
use sake_files::{Device, Identity, Kind, Shown, Stamp, Stat, Time, Times};

use super::{input, node, pipe, touch};

const BILLION: i128 = 1_000_000_000;

/// `at` から `N` バイト。
fn part<const N: usize>(data: &[u8], at: usize) -> [u8; N] {
    *data.get(at..).unwrap().first_chunk().unwrap()
}

/// 読み戻した欄。
#[derive(Debug, PartialEq, Eq)]
struct Read {
    mode: u16,
    links: u16,
    number: u64,
    owner: (u32, u32),
    times: Times,
    size: u64,
    blocks: u64,
    block: u32,
}

fn read(data: &[u8]) -> Read {
    assert_eq!(data.len(), 144);
    let half = |at| u16::from_le_bytes(part(data, at));
    let word = |at| u32::from_le_bytes(part(data, at));
    let long = |at| u64::from_le_bytes(part(data, at));
    let time = |at: usize| Time { seconds: i64::from_le_bytes(part(data, at)), nanos: u32::try_from(long(at.saturating_add(8))).unwrap() };
    let times = Times { accessed: time(32), modified: time(48), changed: time(64), born: time(80) };
    Read { mode: half(4), links: half(6), number: long(8), owner: (word(16), word(20)), times, size: long(96), blocks: long(104), block: word(112) }
}

fn time() -> impl Strategy<Value = Time> {
    (any::<i64>(), 0_u32..1_000_000_000).prop_map(|(seconds, nanos)| Time { seconds, nanos })
}

fn times() -> impl Strategy<Value = Times> {
    (time(), time(), time(), time()).prop_map(|(accessed, modified, changed, born)| Times { accessed, modified, changed, born })
}

fn stat() -> impl Strategy<Value = Stat> {
    let kind = prop_oneof![Just(Kind::File), Just(Kind::Directory), Just(Kind::Link), Just(Kind::Device(Device::Null)), Just(Kind::Fifo), Just(Kind::Socket)];
    let links = prop_oneof![8 => 0_u64..70_000, 1 => any::<u64>()];
    (any::<u64>(), kind, 0_u16..0o10_000, links, any::<(u32, u32)>(), any::<(u64, u64)>(), times())
        .prop_map(|(number, kind, mode, links, (user, group), (size, held), times)| Stat { number, kind, mode, links, owner: Identity { user, group }, size, held, times, mounted: sake_files::Mounted::Root })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_node_reads_back_as_it_was(stat in stat()) {
        let (kind, blocks) = match stat.kind {
            Kind::Directory => (0o040_000, 0),
            Kind::File => (0o100_000, stat.held / 512),
            Kind::Link => (0o120_000, 0),
            Kind::Device(_) => (0o020_000, 0),
            Kind::Fifo => (0o010_000, 0),
            Kind::Socket => (0o140_000, 0),
        };
        // (リンクの数は 16 ビット)
        let expected = u16::try_from(stat.links).ok().map(|links| Read {
            mode: kind | stat.mode, links, number: stat.number, owner: (stat.owner.user, stat.owner.group), times: stat.times, size: stat.size, blocks, block: 4096,
        });
        prop_assert_eq!(node(stat).map(|data| read(&data)), expected);
    }

    #[test]
    fn a_pipe_reads_back_as_it_was(number in any::<u64>(), waiting in 0_usize..100_000, times in times(), owner in any::<(u32, u32)>()) {
        let shown = Shown::Pipe { number, mode: 0, waiting, times };
        let size = u64::try_from(waiting).unwrap();
        let expected = Read { mode: 0o010_660, links: 0, number, owner, times, size, blocks: size.div_ceil(16384), block: 16384 };
        prop_assert_eq!(pipe(shown, times, owner).map(|data| read(&data)), Some(expected));
    }

    #[test]
    fn standard_input_is_a_pipe_no_fuller_than_its_buffer(waiting in prop_oneof![0_u64..40_000, Just(16384), Just(16385), any::<u64>()], times in times(), owner in any::<(u32, u32)>()) {
        let expected = (waiting <= 16384).then(|| Read { mode: 0o010_660, links: 0, number: 0, owner, times, size: waiting, blocks: u64::from(waiting > 0), block: 16384 });
        prop_assert_eq!(input(waiting, times, owner).map(|data| read(&data)), expected);
    }

    /// マイクロ秒がどの数でも、ナノ秒を足し合わせて秒に直したものと同じ。
    #[test]
    fn a_time_to_set_is_its_nanoseconds(
        seconds in prop_oneof![any::<i64>(), -9_000_000_000_i64..9_000_000_000, Just(9_223_372_037), Just(-9_223_372_037)],
        micros in prop_oneof![-2_000_000_i32..2_000_000, any::<i32>()],
    ) {
        let nanos = i128::from(seconds).saturating_mul(BILLION).saturating_add(i128::from(micros).saturating_mul(1000));
        let nanos = nanos.clamp(i128::from(i64::MIN), i128::from(i64::MAX));
        let mut value = [0; 16];
        value.get_mut(..8).unwrap().copy_from_slice(&seconds.to_le_bytes());
        value.get_mut(8..12).unwrap().copy_from_slice(&micros.to_le_bytes());
        let expected = Stamp::At(Time { seconds: i64::try_from(nanos.div_euclid(BILLION)).unwrap(), nanos: u32::try_from(nanos.rem_euclid(BILLION)).unwrap() });
        let touched = touch([value, [0; 16]]);
        prop_assert_eq!((touched.accessed, touched.modified), (expected, Stamp::At(Time { seconds: 0, nanos: 0 })));
    }
}

#[test]
fn only_a_pipe_is_shown_as_a_pipe() {
    let times = Times { accessed: Time::default(), modified: Time::default(), changed: Time::default(), born: Time::default() };
    assert_eq!(pipe(Shown::Outside(0), times, (1, 2)), None);
}
