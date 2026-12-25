//! 同期の読み書きの結果をゲストへ伝える形。ReadFile・WriteFile は転送量を番地へ書いて真偽を返し、SetEndOfFile は真偽だけを
//! 返し、`_lread`・`_lwrite` は転送量そのものを返す (失敗は HFILE_ERROR)。

use sake_save::Save;
use crate::guest::Va;
use crate::win::api::{FALSE, TRUE};

/// `_lread` などの失敗の値 (HFILE_ERROR)。
pub(in crate::win) const HFILE_ERROR: u32 = 0xFFFF_FFFF;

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
}

impl Report {
    /// `done` バイトの転送が済んだときに返す値。
    ///
    /// # 契約
    /// - 後: 転送量を返す形は `done`、他は TRUE @kani(report_values) @test(sake::guests lfile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 転送量はどの値でも (写すだけ)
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
    #[flux_rs::spec(fn(Self) -> u32{v: v == 0 || v == 0xFFFF_FFFF})]
    pub(in crate::win) const fn failed(self) -> u32 {
        match self {
            Self::Flag | Self::Counted(_) => FALSE,
            Self::Returned => HFILE_ERROR,
        }
    }
}

/// 同期の読み書きの進み: 転送したバイト数と、結果の伝え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Progress {
    /// 転送したバイト数。
    #[save(1)]
    pub(in crate::win) done: u32,
    /// 結果の伝え方。
    #[save(2)]
    pub(in crate::win) report: Report,
}

#[cfg(kani)]
mod proofs;
