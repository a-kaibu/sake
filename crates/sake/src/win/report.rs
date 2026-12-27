//! 同期の読み書きの結果をゲストへ伝える形。ReadFile・WriteFile は転送量を番地へ書いて真偽を返し、SetEndOfFile は真偽だけを
//! 返し、`_lread`・`_lwrite` は転送量そのものを返す (失敗は HFILE_ERROR)。

use sake_save::Save;
use crate::guest::Va;
use crate::win::error::{WinError, status};
use crate::win::kernel32::overlapped::{Outcome, words};
use crate::win::word::Word;
use crate::win::api::{FALSE, TRUE};

/// `_lread` などの失敗の値 (HFILE_ERROR)。
pub const HFILE_ERROR: u32 = 0xFFFF_FFFF;

/// 結果の伝え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Report {
    /// 真偽を返す (SetEndOfFile)。
    #[save(1)]
    Flag,
    /// 転送量を番地へ書いて真偽を返す (ReadFile・WriteFile)。
    #[save(2)]
    Counted(#[save(1)] Va),
    /// 転送量を返す (`_lread`・`_hread`・`_lwrite`・`_hwrite`)。
    #[save(3)]
    Returned,
    /// IO_STATUS_BLOCK に NTSTATUS と転送量を書き、NTSTATUS を返す (ntdll の NtReadFile・NtWriteFile)。最後のエラーは変えない。
    #[save(4)]
    Status(#[save(1)] Va, #[save(2)] Word),
}

/// 転送できないときの伝え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Refusal {
    /// 最後のエラーを置いて、この値を返す。
    LastError(u32),
    /// この NTSTATUS を返す。
    Status(u32),
}

impl Report {
    /// `done` バイトの転送が済んだときに返す値。
    ///
    /// # 契約
    /// - 後: 転送量を返す形は `done`、NTSTATUS の形は STATUS_SUCCESS、他は TRUE @kani(report_values) @test(sake::guests lfile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 転送量はどの値でも (写すだけ)
    pub(in crate::win) const fn finished(self, done: u32) -> u32 {
        match self {
            Self::Flag | Self::Counted(_) => TRUE,
            Self::Returned => done,
            Self::Status(..) => status::SUCCESS,
        }
    }

    /// 転送が済んだときに、ゲストのメモリへ書くものと番地。
    ///
    /// # 契約
    /// - 後: 転送量を番地へ書く形は NULL でなければ転送量、NTSTATUS の形は IO_STATUS_BLOCK (STATUS_SUCCESS と転送量を語の幅で)、他は無し @test(sake::guests ntio::the_default_host_matches_windows)
    #[must_use]
    pub(in crate::win) fn written(self, done: u32) -> Option<(Va, Vec<u8>)> {
        match self {
            Self::Flag | Self::Returned => None,
            Self::Counted(count) => (count.get() != 0).then(|| (count, done.to_le_bytes().to_vec())),
            Self::Status(block, word) => Some((block, words(word, Outcome { status: status::SUCCESS, count: done }))),
        }
    }

    /// 読み (`reading`) か書きがエラー `error` で失敗したときに、ゲストのメモリへ書くものと番地。
    ///
    /// # 契約
    /// - 後: 転送量を番地へ書く形は 0。NTSTATUS の形は、ファイルシステムまで届いた読みの失敗 (ファイルの終わりと他のハンドルの錠) だけ IO_STATUS_BLOCK に NTSTATUS と 0、他は無し (guest/ntio.golden) @test(sake::guests ntio::the_default_host_matches_windows) @test(sake::guests x64ntio::the_default_host_matches_windows)
    #[must_use]
    pub(in crate::win) fn written_on_failure(self, error: WinError, reading: bool) -> Option<(Va, Vec<u8>)> {
        match self {
            Self::Flag | Self::Returned => None,
            Self::Counted(_) => self.written(0),
            Self::Status(block, word) => {
                let reached = reading && (error == WinError::HANDLE_EOF || error == WinError::LOCK_VIOLATION);
                status::status_of(error).filter(|_| reached).map(|status| (block, words(word, Outcome { status, count: 0 })))
            }
        }
    }

    /// エラー `error` で転送できないときの伝え方。
    ///
    /// # 契約
    /// - 拒む: NTSTATUS の形で、対応する NTSTATUS の無いエラーは `None`
    /// - 後: 転送量を返す形は HFILE_ERROR、真偽の形は FALSE を返して最後のエラーを置く。NTSTATUS の形は NTSTATUS を返す @kani(report_values) @test(sake::guests lfile::the_default_host_matches_windows) @test(sake::guests ntio::the_default_host_matches_windows)
    #[must_use]
    pub(in crate::win) fn refusal(self, error: WinError) -> Option<Refusal> {
        match self {
            Self::Flag | Self::Counted(_) => Some(Refusal::LastError(FALSE)),
            Self::Returned => Some(Refusal::LastError(HFILE_ERROR)),
            Self::Status(..) => status::status_of(error).map(Refusal::Status),
        }
    }
}

/// 同期の読み書きの進み: 転送したバイト数と、結果の伝え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Progress {
    /// 転送したバイト数。
    #[save(1)]
    pub done: u32,
    /// 結果の伝え方。
    #[save(2)]
    pub report: Report,
}

#[cfg(kani)]
mod proofs;
