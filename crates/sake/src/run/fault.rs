//! 止まった理由を、OS の例外と報告にする。

use sake_kernel32_core::exception::trap::{self, Untold};

use super::*;
use crate::end::{Exception, Unsupported};

/// 終えた実行: 結果と、渡していない出力と、ホスト。
#[derive(Debug)]
pub(crate) struct Stopped<H> {
    pub(crate) outcome: Outcome,
    pub(crate) outputs: Vec<Output>,
    pub(crate) host: H,
}

/// 互換層を作る前に `end` で終えた結果 (命令 0、ホストの今の時刻)。
pub(super) fn early<H: Host>(mut host: H, end: End) -> Stopped<H> {
    let outcome = Outcome { end, steps: 0, time: host.now(), peak_guest_bytes: 0 };
    Stopped { outcome, outputs: Vec::new(), host }
}

/// 実行器の停止の、ゲストの中の例外 ([`trap::Stopped::exception`])。
///
/// # 契約
/// - 拒む: Windows の例外にしない停止 (割り込みと長すぎる命令) は `Unsupported`
/// - 後: [`trap::Stopped::exception`] の例外 @test(sake::guests seh::the_default_host_matches_windows)
pub(crate) fn exception(stopped: trap::Stopped) -> Result<Exception, End> {
    stopped.exception().map_err(|untold| {
        End::Unsupported(match untold {
            Untold::Interrupt(vector) => Unsupported::Interrupt(vector),
            Untold::TooLong => Unsupported::Instruction { eip: stopped.eip, bytes: Vec::new() },
        })
    })
}
