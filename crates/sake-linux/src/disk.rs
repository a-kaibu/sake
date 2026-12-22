//! プロセスから見えるファイル。意味は [`sake_files`] が持ち、ここは Linux の規則と標準の入出力を決める。

use sake::host::{Stream, WallClock};
use sake_cpu::alu::low32;
use sake_files::store::Store;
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

/// ファイルに残す、壁時計の時刻。
///
/// # 契約
/// - 後: 1970 年 1 月 1 日 0 時 (UTC) からの時刻。それより前なら 0 @test(times_match_linux)
pub(crate) const fn stamp(wall: WallClock) -> Time {
    let ticks = wall.utc.saturating_sub(WallClock::EPOCH_1970);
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
