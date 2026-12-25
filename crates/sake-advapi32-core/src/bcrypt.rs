//! CNG の乱数の提供者: `BCryptOpenAlgorithmProvider`・`BCryptGenRandom`・`BCryptCloseAlgorithmProvider` の引数の確かめと
//! ハンドルの表。
//!
//! 全て Windows 実機 (guest/bcryptrng.golden) で測った。どの関数も最後のエラーは変えない。
//! - 開く: 名前か出力先が NULL、名前が空、旗が 0 でないのは STATUS_INVALID_PARAMETER。"RNG" は開け、大文字と小文字だけが違う
//!   名前は STATUS_NOT_SUPPORTED。提供者は NULL・空・"Microsoft Primitive Provider" (大文字と小文字を区別しない)。
//! - 乱数: ハンドルが NULL なら BCRYPT_USE_SYSTEM_PREFERRED_RNG (2) が要り、無ければ STATUS_INVALID_HANDLE。開いたハンドルとは
//!   組めない。他に使える旗は BCRYPT_RNG_USE_ENTROPY_IN_BUFFER (1) だけ。入れ物が NULL なら大きさが 0 でも STATUS_INVALID_PARAMETER。
//! - 閉じる: 旗はどれでも受ける。NULL と閉じたハンドルは STATUS_INVALID_HANDLE。

use sake_ordered::BTreeSet;
use sake_save::Save;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// STATUS_SUCCESS。
pub const SUCCESS: u32 = 0;
/// STATUS_INVALID_HANDLE。
pub const INVALID_HANDLE: u32 = 0xC000_0008;
/// STATUS_INVALID_PARAMETER。
pub const INVALID_PARAMETER: u32 = 0xC000_000D;
/// STATUS_NOT_SUPPORTED。
pub const NOT_SUPPORTED: u32 = 0xC000_00BB;
/// BCRYPT_RNG_USE_ENTROPY_IN_BUFFER。
const USE_ENTROPY: u32 = 1;
/// BCRYPT_USE_SYSTEM_PREFERRED_RNG。
const SYSTEM_PREFERRED: u32 = 2;
/// 最初に渡すハンドル。
const FIRST_HANDLE: u32 = 0x00BC_0000;
/// ハンドルの間隔。
const HANDLE_STEP: u32 = 0x10;

/// `"RNG"`。
const RNG: [u16; 3] = [0x52, 0x4E, 0x47];

/// ASCII の大文字にする。
const fn upper(unit: u16) -> u16 {
    if unit >= 0x61 && unit <= 0x7A { unit.wrapping_sub(0x20) } else { unit }
}

/// 大文字と小文字を区別せずに、ASCII の `text` と同じか。
fn same_ignoring_case(units: &[u16], text: &str) -> bool {
    units.len() == text.len() && units.iter().zip(text.bytes()).all(|(unit, byte)| upper(*unit) == upper(u16::from(byte)))
}

/// `BCryptOpenAlgorithmProvider` の答え。
///
/// # 契約
/// - 拒む: 測っていない名前 ("RNG" の大文字と小文字だけの違いでない名前) と提供者は `None`
/// - 後: 冒頭の「開く」の条件 @test(sake::guests bcryptrng::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの値はどれでも (比べるだけ)
#[must_use]
pub fn open_status(algorithm: Option<&[u16]>, provider: Option<&[u16]>, flags: u32, has_out: bool) -> Option<u32> {
    let Some(algorithm) = algorithm.filter(|name| has_out && !name.is_empty() && flags == 0) else {
        return Some(INVALID_PARAMETER);
    };
    if algorithm != RNG {
        return same_ignoring_case(algorithm, "RNG").then_some(NOT_SUPPORTED);
    }
    provider.is_none_or(|name| name.is_empty() || same_ignoring_case(name, "Microsoft Primitive Provider")).then_some(SUCCESS)
}

/// ゲストのハンドルが何か。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Kind {
    /// NULL。
    Null,
    /// 開いている。
    Live,
    /// 閉じた。
    Closed,
    /// 渡していない値。
    Unknown,
}

/// `BCryptGenRandom` の答え。
///
/// # 契約
/// - 拒む: 渡していないハンドルと、BCRYPT_USE_SYSTEM_PREFERRED_RNG と組んだ閉じたハンドルは `None`
/// - 後: 冒頭の「乱数」の条件 @kani(bcrypt_random) @test(sake::guests bcryptrng::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの値はどれでも (比べるだけ)
#[must_use]
pub const fn random_status(kind: Kind, flags: u32, has_buffer: bool) -> Option<u32> {
    let preferred = flags & SYSTEM_PREFERRED != 0;
    let allowed = match kind {
        Kind::Unknown => return None,
        Kind::Closed if preferred => return None,
        Kind::Closed => return Some(INVALID_HANDLE),
        Kind::Null if !preferred => return Some(INVALID_HANDLE),
        Kind::Null => USE_ENTROPY | SYSTEM_PREFERRED,
        Kind::Live => USE_ENTROPY,
    };
    Some(if flags & !allowed != 0 || !has_buffer { INVALID_PARAMETER } else { SUCCESS })
}

/// 開いた提供者の表。
#[derive(Debug, Default, Save)]
pub struct Providers {
    /// 渡したハンドルの数。
    #[save(1)]
    opened: u32,
    /// 開いているハンドル。
    #[save(2)]
    live: BTreeSet<u32>,
}

impl Providers {
    /// 新しいハンドルを開く。
    ///
    /// # 契約
    /// - 後: 前に渡していない、NULL でないハンドル。渡し尽くしたら `None` @test(table_matches_the_model)
    /// - 変える: self
    pub fn open(&mut self) -> Option<u32> {
        let handle = self.opened.checked_mul(HANDLE_STEP)?.checked_add(FIRST_HANDLE)?;
        self.opened = self.opened.checked_add(1)?;
        self.live.insert(handle);
        Some(handle)
    }

    /// ハンドル `handle` が何か。
    ///
    /// # 契約
    /// - 後: 0 は NULL、開いていれば開いている、渡した値なら閉じた、他は知らない値 @test(table_matches_the_model)
    #[must_use]
    pub fn kind(&self, handle: u32) -> Kind {
        if handle == 0 {
            return Kind::Null;
        }
        if self.live.contains(&handle) {
            return Kind::Live;
        }
        let issued = handle.checked_sub(FIRST_HANDLE).is_some_and(|offset| offset.checked_rem(HANDLE_STEP) == Some(0) && offset.checked_div(HANDLE_STEP).is_some_and(|number| number < self.opened));
        if issued { Kind::Closed } else { Kind::Unknown }
    }

    /// `BCryptCloseAlgorithmProvider` の答え。
    ///
    /// # 契約
    /// - 拒む: 渡していないハンドルは `None`
    /// - 後: 開いていれば閉じて STATUS_SUCCESS、他は STATUS_INVALID_HANDLE @test(table_matches_the_model)
    /// - 変える: self
    pub fn close(&mut self, handle: u32) -> Option<u32> {
        match self.kind(handle) {
            Kind::Unknown => None,
            Kind::Null | Kind::Closed => Some(INVALID_HANDLE),
            Kind::Live => {
                self.live.remove(&handle);
                Some(SUCCESS)
            }
        }
    }
}
