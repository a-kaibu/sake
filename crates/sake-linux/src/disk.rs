//! プロセスから見えるファイル。意味は [`sake_files`] が持ち、ここは Linux の規則と標準の入出力を決める。

use sake::host::{Stream, WallClock};
use sake_cpu::alu::low32;
use sake_files::store::{InMemory, Store};
use sake_files::{Access, Answer, Files, Reading, Rules, Start, Time};

use crate::stack::Identity;

/// 標準の入出力の番号 (`Files::attach` に渡すもの)。
const INPUT: u32 = 0;
const OUTPUT: u32 = 1;
const ERROR: u32 = 2;
/// 始めの umask。
const MASK: u16 = 0o022;
/// 記述子の数の上限 (RLIMIT_NOFILE の既定)。
pub(crate) const DESCRIPTORS: u32 = 1024;

/// カーネルが粗い時計を進める間 (CONFIG_HZ = 250 の一刻み) のナノ秒。
pub(crate) const TICK: u64 = 4_000_000;
/// [`WallClock`] の一つのナノ秒。
const WALL_UNIT: u64 = 100;

/// 粗い時計の指す、壁時計の時刻。
///
/// # 契約
/// - 後: `wall` 以前の、一番近い刻みの時刻 @test(sake-linux disk::tests::files_keep_the_time_of_the_last_tick)
pub(crate) const fn coarse(wall: WallClock) -> WallClock {
    WallClock { utc: wall.utc.saturating_sub(wall.utc % (TICK / WALL_UNIT)), bias: wall.bias }
}

/// ファイルに残す、壁時計の時刻。Linux は粗い時計の時刻を残すので、同じ刻みの中の操作は同じ時刻になる。
///
/// # 契約
/// - 後: 1970 年 1 月 1 日 0 時 (UTC) からの、粗い時計の時刻。それより前なら 0 @test(times_match_linux) @test(sake-linux disk::tests::files_keep_the_time_of_the_last_tick)
pub(crate) const fn stamp(wall: WallClock) -> Time {
    let ticks = coarse(wall).utc.saturating_sub(WallClock::EPOCH_1970);
    Time { seconds: (ticks / 10_000_000).cast_signed(), nanos: low32((ticks % 10_000_000).wrapping_mul(100)) }
}

/// プロセスの外へつながる記述子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Port {
    /// 標準入力の読む端。
    Input,
    /// 標準出力か標準エラーの書く端。
    Output(Stream),
}

/// Linux の規則で動く、標準の入出力の開いたファイルの表と木。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disk<S> {
    pub(crate) files: Files<S>,
    /// 標準の入出力をつないだ時刻。
    pub(crate) started: Time,
}

/// メモリの中のファイルの内容の大きさの上限 (バイト)。
const FILES_MAX: u64 = 1 << 30;

/// 始めのディレクトリの権限。木はこの実行だけのもので、使う人が持つ。
const HOME_MODE: u16 = 0o755;

/// 時刻 `wall` に作った、`identity` の持つ空のディレクトリに居るプロセスのファイル。書いたファイルはメモリの中だけにある。
///
/// # 契約
/// - 拒む: 標準の入出力を開けなければ、その理由
/// - 後: 標準の入出力だけが開いている @test(sake-linux disk::tests::a_program_starts_in_an_empty_directory)
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(Identity, WallClock) -> Result<Disk<InMemory>, sake_files::Failure>)]
pub fn home(identity: Identity, wall: WallClock) -> Answer<Disk<InMemory>> {
    Disk::new(identity, HOME_MODE, Reading::Relative, InMemory::new(FILES_MAX), wall)
}

impl<S: Store> Disk<S> {
    /// 時刻 `wall` に作った、`identity` の持つ、権限 `mode` の空の根のディレクトリに居て、標準の入出力だけが開いているプロセスのファイル。
    /// 読んだ時刻は `reading` の通りに残す。
    ///
    /// # 契約
    /// - 拒む: 標準の入出力を開けなければ、その理由
    /// - 後: 記述子 0 は読む端、1 と 2 は書く端 @test(files_match_linux)
    ///
    /// 篩型で絞らない: 権限はどの値でも
    #[flux_rs::spec(fn(Identity, u16, Reading, S, WallClock) -> Result<Self, sake_files::Failure>)]
    pub fn new(identity: Identity, mode: u16, reading: Reading, store: S, wall: WallClock) -> Answer<Disk<S>> {
        let now = stamp(wall);
        let own = sake_files::Identity { user: identity.user, group: identity.group };
        let mut files = Files::new(Rules { reading, ..Rules::LINUX }, Start { identity: own, root: own, mode, mask: MASK, descriptors: DESCRIPTORS.cast_signed(), now }, store);
        files.attach(0, INPUT, Access::Read)?;
        files.attach(1, OUTPUT, Access::Write)?;
        files.attach(2, ERROR, Access::Write)?;
        Ok(Disk { files, started: now })
    }

    /// 記述子 `fd` の指す、外への口。
    ///
    /// # 契約
    /// - 拒む: 開いていなければその理由
    /// - 後: 標準の入出力か、その写しなら口、他は `None` @test(files_match_linux)
    ///
    /// 篩型で絞らない: 記述子はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&Self, u32) -> Result<Option<Port>, sake_files::Failure>)]
    pub(crate) fn port(&self, fd: u32) -> Answer<Option<Port>> {
        Ok(self.files.beyond(fd.cast_signed())?.map(|outside| match outside {
            INPUT => Port::Input,
            OUTPUT => Port::Output(Stream::Out),
            // (`new` の付けた三つの番号の残り)
            _ => Port::Output(Stream::Err),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_starts_in_an_empty_directory() {
        let disk = home(Identity { user: 7, group: 8, process: 2, parent: 1 }, WallClock::FIXED).unwrap();
        let shown = disk.files.stat_current().unwrap();
        // (tmpfs の空のディレクトリの大きさは 40 バイト: `.` と `..` で 20 ずつ)
        assert_eq!((shown.mode, shown.links, shown.size, shown.owner), (0o755, 2, 40, sake_files::Identity { user: 7, group: 8 }));
        assert_eq!(disk.files.open_between(0, i32::MAX), [0, 1, 2]);
    }

    #[test]
    fn files_keep_the_time_of_the_last_tick() {
        let at = |nanos: u64| {
            let time = stamp(WallClock { utc: WallClock::EPOCH_1970 + nanos / WALL_UNIT, bias: -540 });
            (time.seconds, time.nanos)
        };
        assert_eq!([0, TICK - WALL_UNIT, TICK, 1_000_000_000 + 2 * TICK + WALL_UNIT].map(at), [(0, 0), (0, 0), (0, 4_000_000), (1, 8_000_000)]);
    }
}
