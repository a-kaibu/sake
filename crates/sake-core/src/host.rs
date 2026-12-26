//! ホストの口のうち、OS に依らないもの: 時計、コンソール、実行の継続、記憶域の失敗。

use sake_save::Save;
use kome::{HostError, Instant, InstanceId};

/// 記憶域の失敗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageError {
    /// ファイルが無い (置かれるはずのディレクトリはある)。
    NotFound,
    /// 途中のディレクトリが無い。
    PathNotFound,
    /// 権限が無い。
    AccessDenied,
    /// ディレクトリをファイルとして開こうとした。
    IsDirectory,
    /// 新しく作るはずのファイルが既にある。
    AlreadyExists,
    /// 消すディレクトリが空でない。
    NotEmpty,
    /// ディレクトリとして消す先がファイル。
    NotDirectory,
    /// それ以外の失敗。互換層はゲストの結果へ対応づけず、実行を止める。
    Failed,
}

impl StorageError {
    /// 全ての失敗。
    pub const ALL: [StorageError; 8] = [
        StorageError::NotFound,
        StorageError::PathNotFound,
        StorageError::AccessDenied,
        StorageError::IsDirectory,
        StorageError::AlreadyExists,
        StorageError::NotEmpty,
        StorageError::NotDirectory,
        StorageError::Failed,
    ];

    /// kome を通すときの番号。
    ///
    /// # 契約
    /// - 後: kome を通すときの、失敗ごとに違う 1 から 8 の番号 @test(storage_errors_round_trip_their_codes)
    #[must_use]
    pub const fn code(self) -> HostError {
        HostError::new(match self {
            StorageError::NotFound => 1,
            StorageError::PathNotFound => 2,
            StorageError::AccessDenied => 3,
            StorageError::IsDirectory => 4,
            StorageError::AlreadyExists => 5,
            StorageError::Failed => 6,
            StorageError::NotEmpty => 7,
            StorageError::NotDirectory => 8,
        })
    }

    /// 番号から戻す。この境界が出していない番号なら `None`。
    ///
    /// # 契約
    /// - 拒む: この境界が出していない番号なら `None` @test(unknown_codes_do_not_come_back)
    /// - 後: `code` がその番号を返す失敗 @test(storage_errors_round_trip_their_codes)
    #[must_use]
    pub fn from_code(code: HostError) -> Option<StorageError> {
        StorageError::ALL.into_iter().find(|error| error.code() == code)
    }
}

/// 壁時計の読み (ゲストの `GetSystemTimeAsFileTime`・`GetTimeZoneInformation` と C のランタイムの `time` が使う)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WallClock {
    /// 1601 年 1 月 1 日 0 時 (UTC) からの 100 ナノ秒の数 (Windows の FILETIME)。
    pub utc: u64,
    /// UTC から地方時を引いた分 (Windows の TIME_ZONE_INFORMATION の Bias と同じ向き。日本の標準時は -540)。
    pub bias: i32,
}

impl WallClock {
    /// 1970 年 1 月 1 日 0 時 (UTC) の FILETIME。
    pub const EPOCH_1970: u64 = 116_444_736_000_000_000;
    /// 決まった壁時計 (偽のホストと仮想の時計の実ホストの時刻 0): 2026 年 1 月 1 日 0 時 (UTC)、日本の標準時。
    pub const FIXED: WallClock = WallClock { utc: WallClock::EPOCH_1970 + 1_767_225_600 * 10_000_000, bias: -540 };
}

/// 前に知らせた後にした仕事 ([`Clock::ran`])。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Work {
    /// 実行したゲストの命令の数。
    pub steps: u64,
    /// 互換層がゲストの代わりに写した画素の数。
    pub pixels: u64,
}

impl Work {
    /// 命令だけの仕事。
    ///
    /// # 契約
    /// - 後: 命令 `steps` 個と画素 0 個 @test(drawn_pixels_are_reported_once)
    ///
    /// 篩型で絞らない: 数はどの値でも (持つだけ)
    #[must_use]
    pub const fn steps(steps: u64) -> Work {
        Work { steps, pixels: 0 }
    }
}

/// 単調時刻と壁時計。
pub trait Clock {
    /// 現在の時刻。
    fn now(&mut self) -> Instant;
    /// 現在の壁時計。単調時刻と違い、戻ることも飛ぶこともある。
    fn wall(&mut self) -> WallClock;
    /// `at` まで待つ。
    fn sleep_until(&mut self, at: Instant);
    /// ゲストの命令を実行したことと、その前に互換層がゲストの代わりに画素を写したことを知らせる。
    fn ran(&mut self, work: Work);
}

/// コンソールの出力先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stream {
    /// 標準出力。
    #[save(1)]
    Out,
    /// 標準エラー出力。
    #[save(2)]
    Err,
}

/// コンソールへ書いた結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use = "読み手の閉じた出力は、ゲストの結果 (SIGPIPE や ERROR_NO_DATA) にする"]
pub enum Written {
    /// 全部書いた。
    All,
    /// 出力の読み手が閉じていて、書けなかった。
    Unread,
}

/// コンソール。
pub trait Console {
    /// `bytes` を全部書く。出力の読み手が閉じていれば、失敗ではなく [`Written::Unread`]。
    #[flux_rs::spec(fn(&mut Self, Stream, &[u8]) -> Result<Written, StorageError>)]
    fn write(&mut self, stream: Stream, bytes: &[u8]) -> Result<Written, StorageError>;
}

/// 実行の継続。
pub trait Control {
    /// 新しく始める実行の識別。同じホストが前に返した識別とは違う値を返す。実行統括は、この
    /// 識別で kome の資源と I/O 要求を発行するので、前の実行が出した要求の (取消の後に遅れて
    /// 届いた) 終端を、新しい実行の要求と取り違えない。
    fn begin(&mut self) -> InstanceId;
    /// ホストがこれ以上の実行を受け付けない (再生が記録と食い違った、など)。実行統括は
    /// 次の判断の前に確かめ、`End::Halted` で止める。
    fn halted(&mut self) -> bool;
}

/// 実行の識別を 1 から順に返す数え手。ホストが一つ持ち、[`Control::begin`] に使う。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Runs {
    last: u64,
}

/// 保存した実行の続きを動かせるホスト。
pub trait Resume: Control {
    /// 保存した実行を時刻 `at` から続ける。時計 ([`Clock::now`]) は `at` から進む。返すのは、この実行の識別で、保存した側の識別 `after` より大きい
    /// (保存した側か、その祖先が発行した番号と、これから発行する番号を取り違えないため)。
    fn resume(&mut self, after: InstanceId, at: Instant) -> InstanceId;
}

impl Runs {
    /// 識別 `after` の実行の続きの識別。
    ///
    /// # 契約
    /// - 後: `after` より大きく、これまでに返したどの識別よりも大きい識別 (u64 の上限で止まる) @test(a_resumed_run_has_a_later_identity)
    /// - 変える: self
    pub const fn after(&mut self, after: InstanceId) -> InstanceId {
        if self.last < after.get() {
            self.last = after.get();
        }
        self.next()
    }

    /// 次の識別。
    ///
    /// # 契約
    /// - 後: 前より一つ大きい識別 (1 から順、u64 の上限で止まる) @test(runs_never_repeat)
    /// - 変える: self.last
    pub const fn next(&mut self) -> InstanceId {
        self.last = self.last.saturating_add(1);
        InstanceId::new(self.last)
    }
}

impl<T: Clock + ?Sized> Clock for &mut T {
    fn now(&mut self) -> Instant {
        (**self).now()
    }

    fn wall(&mut self) -> WallClock {
        (**self).wall()
    }

    fn sleep_until(&mut self, at: Instant) {
        (**self).sleep_until(at);
    }

    fn ran(&mut self, work: Work) {
        (**self).ran(work);
    }
}

impl<T: Console + ?Sized> Console for &mut T {
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
    #[flux_rs::spec(fn(&mut Self, Stream, &[u8]) -> Result<Written, StorageError>)]
    fn write(&mut self, stream: Stream, bytes: &[u8]) -> Result<Written, StorageError> {
        (**self).write(stream, bytes)
    }
}

impl<T: Resume + ?Sized> Resume for &mut T {
    fn resume(&mut self, after: InstanceId, at: Instant) -> InstanceId {
        (**self).resume(after, at)
    }
}

impl<T: Control + ?Sized> Control for &mut T {
    fn begin(&mut self) -> InstanceId {
        (**self).begin()
    }

    fn halted(&mut self) -> bool {
        (**self).halted()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_resumed_run_has_a_later_identity() {
        let mut runs = Runs::default();
        assert_eq!(runs.next(), InstanceId::new(1));
        assert_eq!(runs.after(InstanceId::new(1)), InstanceId::new(2));
        assert_eq!(runs.after(InstanceId::new(7)), InstanceId::new(8));
        assert_eq!(runs.after(InstanceId::new(3)), InstanceId::new(9));
    }
}
