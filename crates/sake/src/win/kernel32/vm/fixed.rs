//! 確保の記録に入らない、いつも決まった所にある範囲への VirtualQuery の答え: 互換層の関数の入口、スレッドとプロセスの
//! 環境 (TEB・PEB)、カーネルと共有するページ。Windows 実機の答え (guest/vwalk.golden) と同じ種類の領域として見せる。
//!
//! - 関数の入口は OS の DLL のコードで、MEM_IMAGE の実行できるページ (kernel32.function)。
//! - TEB と PEB は一つの予約の中の、確定した読み書きできる私有のページ (teb・peb)。空いた所は予約だけ。
//! - 共有のページは 0x7FFE0000 の 1 ページだけの、読むだけの私有の確保 (shared)。

use kome::MapSource;

use super::{BasicInfo, MEM_COMMIT, MEM_IMAGE, MEM_PRIVATE, MEM_RESERVE, PAGE_EXECUTE_WRITECOPY, PageProtect, USER_LIMIT};
use crate::end::End;
use crate::guest::Va;
use crate::win::{Env, GATE_FIRST, GATE_LAST, SHARED_FIRST, SHARED_LAST, SYSTEM_FIRST, SYSTEM_LAST, Windows, state};

/// 決まった所にある範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fixed {
    /// 互換層の関数の入口。
    Entries,
    /// スレッドとプロセスの環境。
    Environment,
    /// カーネルと共有するページ。
    Shared,
}

impl Fixed {
    /// `addr` を含む範囲。
    ///
    /// # 契約
    /// - 拒む: どの範囲にも入らなければ `None`
    /// - 後: 先頭から最後までに `addr` を含む範囲 @kani(fixed_areas_partition)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(u32) -> Option<Fixed>)]
    pub(super) const fn at(addr: u32) -> Option<Fixed> {
        match addr {
            GATE_FIRST..=GATE_LAST => Some(Fixed::Entries),
            SYSTEM_FIRST..=SYSTEM_LAST => Some(Fixed::Environment),
            SHARED_FIRST..=SHARED_LAST => Some(Fixed::Shared),
            _ => None,
        }
    }

    /// 範囲の先頭。
    ///
    /// # 契約
    /// - 後: 範囲の先頭のアドレス @kani(fixed_areas_partition)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(super) const fn first(self) -> u32 {
        match self {
            Fixed::Entries => GATE_FIRST,
            Fixed::Environment => SYSTEM_FIRST,
            Fixed::Shared => SHARED_FIRST,
        }
    }

    /// 範囲の最後。
    ///
    /// # 契約
    /// - 後: 範囲の最後のアドレス @kani(fixed_areas_partition)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(super) const fn last(self) -> u32 {
        match self {
            Fixed::Entries => GATE_LAST,
            Fixed::Environment => SYSTEM_LAST,
            Fixed::Shared => SHARED_LAST,
        }
    }

    /// 範囲の中の、同じ状態の `size` バイトの並びの答え (`page` から。`committed` でなければ予約だけ)。
    ///
    /// # 契約
    /// - 前: `page` はこの範囲の中のページの境 @caller
    /// - 後: 入口は PAGE_EXECUTE_WRITECOPY で置いた実行できる MEM_IMAGE、環境は読み書きできる MEM_PRIVATE、共有のページは読むだけの MEM_PRIVATE。予約だけなら権限は 0 @test(sake::guests vwalk::the_default_host_matches_windows) @kani(fixed_areas_partition)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(Self, u32, u32, bool) -> BasicInfo)]
    pub(super) const fn info(self, page: u32, size: u32, committed: bool) -> BasicInfo {
        let (allocation_protect, protect, kind) = match self {
            Fixed::Entries => (PAGE_EXECUTE_WRITECOPY, PageProtect::ExecuteRead, MEM_IMAGE),
            Fixed::Environment => (PageProtect::ReadWrite.value(), PageProtect::ReadWrite, MEM_PRIVATE),
            Fixed::Shared => (PageProtect::ReadOnly.value(), PageProtect::ReadOnly, MEM_PRIVATE),
        };
        let (state, protect) = if committed { (MEM_COMMIT, protect.value()) } else { (MEM_RESERVE, 0) };
        BasicInfo { base: page, allocation: self.first(), allocation_protect, size, state, protect, kind }
    }
}

/// `page` より上の最初の決まった範囲の先頭。無ければ利用者の範囲の終わりの次。
///
/// # 契約
/// - 前: `page` は決まった範囲の外で、利用者の範囲の終わりまで @caller
/// - 後: `page` より大きく、`page` からそこまでにどの決まった範囲も入らない @kani(fixed_areas_partition)
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(u32) -> u32)]
pub(super) const fn next_fixed(page: u32) -> u32 {
    if page < GATE_FIRST {
        GATE_FIRST
    } else if page < SYSTEM_FIRST {
        SYSTEM_FIRST
    } else if page < SHARED_FIRST {
        SHARED_FIRST
    } else {
        USER_LIMIT.wrapping_add(1)
    }
}

impl Windows {
    /// 決まった範囲 `area` の中のページ `page` からの、同じ状態の並びの答え。
    ///
    /// # 契約
    /// - 前: `page` は `area` の中のページの境 @caller
    /// - 拒む: kome の失敗か、32 ビットに収まらないマッピングなら `End`
    /// - 後: 入口と共有のページは範囲の終わりまでの一つの並び。環境は、置いたページなら確定、空いた所なら予約だけの並び @test(sake::guests apistub::the_default_host_matches_windows) @test(sake::guests vwalk::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &Env, u32, Fixed) -> Result<BasicInfo, End>)]
    pub(super) fn fixed_query(&self, env: &Env<'_>, page: u32, area: Fixed) -> Result<BasicInfo, End> {
        let end = area.last().wrapping_add(1);
        match area {
            Fixed::Entries | Fixed::Shared => Ok(area.info(page, end.wrapping_sub(page), true)),
            Fixed::Environment => {
                let (committed, mut at) = self.placed_run(env, page, end)?;
                while at < end {
                    let (next, until) = self.placed_run(env, at, end)?;
                    if next != committed {
                        break;
                    }
                    at = until;
                }
                Ok(area.info(page, at.wrapping_sub(page), committed))
            }
        }
    }

    /// `at` から、一つのマッピングか一つの空きの続く所まで (`end` で切る) と、ページを置いてあるか。
    ///
    /// # 契約
    /// - 前: `at < end` @caller
    /// - 拒む: kome の失敗か、32 ビットに収まらないマッピングなら `End`
    /// - 後: 置いてあるかと、`at` より大きく `end` 以下の、その並びの終わり @test(sake::guests vwalk::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &Env, u32, u32) -> Result<(bool, u32), End>)]
    fn placed_run(&self, env: &Env<'_>, at: u32, end: u32) -> Result<(bool, u32), End> {
        let Some(mapping) = env.kernel.next_mapping(self.core.process, Va::new(at).kome())? else { return Ok((false, end)) };
        let wide = |_| state("32 ビットに収まらないマッピング");
        let start = u32::try_from(mapping.range().start().get()).map_err(wide)?;
        if start > at {
            return Ok((false, start.min(end)));
        }
        let last = u32::try_from(mapping.range().last().get()).map_err(wide)?;
        Ok((matches!(mapping.source(), MapSource::Backing { .. }), last.saturating_add(1).min(end)))
    }
}
