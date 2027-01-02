//! 書ける長さの上限と、超えたときに送るシグナル。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_files::{Refusal, Status};
use sake_guestmem::region::Region;
use sake_linux_core::signal::Signal;
use sake_mem::guest::{host_len, len64};
use sake_num::{Absent, OrAbsent as _};

use super::SMALL_END;
use crate::calls::Service;
use crate::calls::files::{LARGE, failure};
use crate::end::state;
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;
use crate::signals::{Cause, Queue, Sent};

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 読む側の無いパイプへ書いたことの答え (SIGPIPE を送る)。
    ///
    /// # 契約
    /// - 後: シグナルが既定のままなら SIGPIPE で終わる。他は送って EPIPE @test(handlers_run_like_linux) @test(files_match_linux) @test(writing_without_a_reader_matches_linux)
    pub(in crate::calls) fn unread(&mut self) -> Failure {
        self.refused_with(Signal::PIPE, Errno::NoReader)
    }

    /// ファイルの大きさの上限を超える操作の答え (SIGXFSZ を送る)。
    ///
    /// # 契約
    /// - 後: シグナルが既定のままなら SIGXFSZ で終わる。他は送って EFBIG @test(sake-linux::native processes_behave_like_linux)
    fn oversize(&mut self) -> Failure {
        self.refused_with(Signal::FILE_SIZE, Errno::TooLarge)
    }

    fn refused_with(&mut self, signal: Signal, errno: Errno) -> Failure {
        let identity = self.identity();
        match self.signals.send(&mut self.process.handlers, signal, Cause::Sent { process: self.pids.view(self.number).shown(identity.process), user: identity.user }, Queue::Thread) {
            Sent::Ends => Failure::Killed(signal),
            Sent::Passed | Sent::Full => errno.into(),
        }
    }

    /// 長さを変える操作の答え。上限を超えて断られたのなら、SIGXFSZ を送る。
    pub(in crate::calls) fn sized(&mut self, answer: sake_files::Answer<()>) -> Result<u64, Failure> {
        match answer {
            Err(sake_files::Failure::Refused(Refusal::OverFileSizeLimit)) => Err(self.oversize()),
            other => other.map(|()| 0).map_err(failure),
        }
    }

    /// `count` バイトを書くうち、記述子の届く位置に収まる長さ。`at` は書き始める位置で、無ければ今の位置。
    ///
    /// # 契約
    /// - 拒む: 一バイトも収まらなければ EFBIG。プロセスの上限に当たったのなら SIGXFSZ を送る
    /// - 後: `count` 以下の長さ。位置の無いものと普通のファイルでないものは `count` @test(files_match_linux) @test(sake-linux::native processes_behave_like_linux)
    pub(in crate::calls) fn room(&mut self, fd: i32, at: Option<i64>, count: u64) -> Result<u64, Failure> {
        if count == 0 {
            return Ok(0);
        }
        // (位置の無いもの、つまりパイプに上限は無い)
        let Ok(now) = self.disk.files.position(fd) else { return Ok(count) };
        let opened = self.disk.files.opened(fd).map_err(failure)?;
        let from = if opened.status.has(Status::APPEND) {
            let sake_files::Shown::Node(stat) = self.disk.files.stat_open(fd).map_err(failure)? else { return Ok(count) };
            i64::try_from(stat.size).map_err(|_| state("ファイルの大きさ"))?
        } else {
            at.absent(Absent::Omitted, now)
        };
        let mut most = count;
        // (プロセスの上限を、大きなファイルの印より先に見る)
        if self.disk.files.file(fd).map_err(failure)?.is_some() {
            let left = self.disk.files.file_size_limit().saturating_sub(u64::try_from(from).map_err(|_| state("書き始める位置"))?);
            if left == 0 {
                return Err(self.oversize());
            }
            most = most.min(left);
        }
        if opened.kept & LARGE == 0 {
            let left = SMALL_END.saturating_sub(from).max(0).cast_unsigned();
            if left == 0 {
                return Err(Errno::TooLarge.into());
            }
            most = most.min(left);
        }
        Ok(most)
    }

    /// 記述子の届く位置に収まる分の `data`。`at` は書き始める位置で、無ければ今の位置。
    pub(in crate::calls) fn fitting<'d>(&mut self, fd: i32, at: Option<i64>, data: &'d [u8]) -> Result<&'d [u8], Failure> {
        let room = self.room(fd, at, len64(data.len()))?;
        let room = host_len(u32::try_from(room.min(u64::from(u32::MAX))).map_err(|_| state("書ける長さ"))?);
        Ok(data.get(..room).absent(Absent::PastEnd, data))
    }
}
