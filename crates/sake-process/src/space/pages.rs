//! ページの境の計算と、ページに許すアクセス。

use kome::{Access, Prot};
use sake_mem::guest::{PAGE, Va};
use sake_num::Clamped as _;

/// `at` から `len` バイトのうち、同じページに入る先頭の長さ。
///
/// # 契約
/// - 後: `at` のページの終わりまでと `len` の短い方 @test(pages_round_as_the_quotient_does)
///
#[flux_rs::spec(fn(u64, usize[@n]) -> usize{v: v <= n})]
#[must_use]
pub fn within_page(at: u64, len: usize) -> usize {
    usize::clamped(PAGE_BYTES.saturating_sub(at % PAGE_BYTES)).min(len)
}

/// ページに許すアクセス。
#[derive(Clone, Copy, Debug)]
pub struct Allowed {
    /// 読める。
    pub read: bool,
    /// 書ける。
    pub write: bool,
    /// 実行できる。
    pub execute: bool,
}

/// 許すアクセスの権限。どの CPU のページも、書けるか実行できれば読める。
///
/// # 契約
/// - 後: 書けるのと実行できるのは引数の通りで、読めるのはどれかを許すとき @kani(process_page_protection)
#[must_use]
pub const fn granting(Allowed { read, write, execute }: Allowed) -> Prot {
    Prot::NONE.with_if(Access::Read, read || write || execute).with_if(Access::Write, write).with_if(Access::Execute, execute)
}

/// 権限 `prot` のページに触れられるか。
///
/// # 契約
/// - 後: 読みか書きか実行ができれば真 @test(pages_round_as_the_quotient_does)
#[must_use]
pub const fn is_accessible(prot: Prot) -> bool {
    prot.allows(Access::Read) || prot.allows(Access::Write) || prot.allows(Access::Execute)
}

/// 長さ `len` の、ページの倍数への切り上げ。
///
/// # 契約
/// - 後: `len` 以上で最も小さいページの倍数 @test(pages_round_as_the_quotient_does)
#[must_use]
pub const fn page_up(len: u64) -> u64 {
    page_down(len.saturating_add(PAGE_BYTES - 1))
}

/// `at` を含むページの先頭。
///
/// # 契約
/// - 後: `at` 以下で最も大きいページの倍数 @test(pages_round_as_the_quotient_does)
#[must_use]
pub const fn page_down(at: u64) -> u64 {
    at & !(PAGE_BYTES - 1)
}

/// ページのバイト数。
pub const PAGE_BYTES: u64 = Va::new(PAGE).kome().get();
