//! 番地に書けるかを答える kernel32 の IsBadWritePtr。
//!
//! Windows 実機 (guest/shdir.golden、808) で測った規則: 大きさ 0 は番地が何でも FALSE。NULL、番地の終わりを越える範囲、
//! 書けない (読むだけの・予約しただけの・空きの) ページを含む範囲は TRUE、全て書ければ FALSE。中身も最後のエラーも変えない。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api};
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use sake_cpu::exec::Access;

/// IsBadWritePtr。
pub static APIS: [Api; 1] = [
    api!(Kernel32, "IsBadWritePtr", is_bad_write_ptr),
];

/// 範囲を触る前に決まる答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Span {
    /// 大きさ 0 (書ける)。
    Empty,
    /// NULL か、番地の終わりを越える (書けない)。
    Bad,
    /// 触って確かめる。
    Touch,
}

/// 番地 `address` から `size` バイトの範囲の、触る前に決まる答え。
///
/// # 契約
/// - 拒む: なし
/// - 後: 大きさ 0 は `Empty`。NULL か、最後のバイトの番地が 32 ビットに収まらなければ `Bad`。他は `Touch` @test(sake::guests shdir::the_default_host_matches_windows) @kani(bad_pointer_span)
///
/// 篩型で絞らない: 番地と大きさはどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(u32, u32) -> Span)]
pub(in crate::win) const fn span(address: u32, size: u32) -> Span {
    let Some(last) = size.checked_sub(1) else { return Span::Empty };
    if address == 0 || address.checked_add(last).is_none() { Span::Bad } else { Span::Touch }
}

/// `IsBadWritePtr(番地, 大きさ)`。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 大きさ 0 か全て書ければ FALSE、他は TRUE。中身と最後のエラーは変えない @test(sake::guests shdir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確かめるためにゲストのメモリを借りた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn is_bad_write_ptr(ctx: &mut Ctx<'_, '_, Kernel32>, (address, size): (u32, u32)) -> Result<Reply, End> {
    let bad = match span(address, size) {
        Span::Empty => false,
        Span::Bad => true,
        Span::Touch => abi::probe(ctx.process(), ctx.env(), Va::new(address), crate::guest::host_len(size), Access::Write).or_fault()?.is_err(),
    };
    Ok(Reply::Return(if bad { TRUE } else { FALSE }))
}
