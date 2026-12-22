//! 同期の読み書きの結果をゲストへ伝える形。ReadFile・WriteFile は転送量を番地へ書いて真偽を返し、SetEndOfFile は真偽だけを
//! 返し、`_lread`・`_lwrite` は転送量そのものを返す (失敗は HFILE_ERROR)。

use crate::guest::Va;
use crate::win::api::{FALSE, TRUE};

/// `_lread` などの失敗の値 (HFILE_ERROR)。
pub(in crate::win) const HFILE_ERROR: u32 = 0xFFFF_FFFF;

/// 結果の伝え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Report {
    /// 真偽を返す (SetEndOfFile)。
    Flag,
    /// 転送量を番地へ書いて真偽を返す (ReadFile・WriteFile)。
    Counted(Va),
    /// 転送量を返す (`_lread`・`_hread`・`_lwrite`・`_hwrite`)。
    Returned,
}

impl Report {
    /// `done` バイトの転送が済んだときに返す値。
    ///
    /// # 契約
    /// - 後: 転送量を返す形は `done`、他は TRUE @kani(report_values) @test(sake::guests lfile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 転送量はどの値でも (写すだけ)
    #[flux_rs::spec(fn(Self, u32) -> u32)]
    pub(in crate::win) const fn finished(self, done: u32) -> u32 {
        match self {
            Self::Flag | Self::Counted(_) => TRUE,
            Self::Returned => done,
        }
    }

    /// 転送が失敗したときに返す値。
    ///
    /// # 契約
    /// - 後: 転送量を返す形は HFILE_ERROR、他は FALSE @kani(report_values) @test(sake::guests lfile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(in crate::win) const fn failed(self) -> u32 {
        match self {
            Self::Flag | Self::Counted(_) => FALSE,
            Self::Returned => HFILE_ERROR,
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::{HFILE_ERROR, Report};
    use crate::guest::Va;

    /// 真偽の形は転送量に依らず 1 と 0、転送量の形は転送量と -1 で、済んだ転送は 4 GiB - 1 バイトでない限り失敗と見分けられる。
    #[kani::proof]
    #[kani::unwind(1)]
    fn report_values() {
        let done: u32 = kani::any();
        for_flag(Report::Flag, done);
        for_flag(Report::Counted(Va::new(kani::any())), done);
        assert_eq!(Report::Returned.finished(done), done);
        assert_eq!(Report::Returned.failed(), HFILE_ERROR);
        assert_eq!(Report::Returned.finished(done) == Report::Returned.failed(), done == u32::MAX);
    }

    /// 真偽を返す形 `report` の値。
    ///
    /// # 契約
    /// - 後: 済めば 1、失敗は 0
    fn for_flag(report: Report, done: u32) {
        assert_eq!(report.finished(done), 1);
        assert_eq!(report.failed(), 0);
    }
}
