//! イベントログへ書く側 (`RegisterEventSource`・`ReportEvent`・`DeregisterEventSource`)。書いたものを読む関数は無いので、呼び手に
//! 見えるのは引数の確かめ、ハンドル、最後のエラー。
//!
//! Windows 実機 (guest/eventsrc.golden・x64eventsrc.golden) で測った規則:
//! - 登録は NULL か空のサーバーと空でない名前を受ける。名前が NULL か空なら NULL と ERROR_INVALID_PARAMETER。プロセスで最初に成った
//!   登録は最後のエラーを 0 にし、他は変えない。
//! - 報告の確かめの順は、NULL の文字列の配列と要素 (ERROR_INVALID_PARAMETER)、ハンドル (ERROR_INVALID_HANDLE)、大きさのある NULL の
//!   データ (受け渡せないデータの 1783)、256 を超える数・61440 を超えるデータ・ちょうど 32767 字の W の文字列 (RPC_S_INVALID_BOUND)、
//!   大きさの合計 (ERROR_INVALID_PARAMETER)、種類 (ERROR_CRC)。成ると最後のエラーは ERROR_ENVVAR_NOT_FOUND。
//! - 大きさの合計は、文字列ごとの終わりを足した UTF-16 のバイトとデータのバイトの和で、65464 まで。名前の長さには依らない。
//! - 登録を解くと最後のエラーは変えない。開いていないハンドルは ERROR_INVALID_HANDLE。

pub mod calls;
#[cfg(test)]
mod tests;

use sake_ordered::BTreeSet;
use sake_num::len64;
use sake_save::Save;
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::step::Answer;

/// 初めのハンドル。
const FIRST: u32 = 0x00E0_0008;
/// ハンドルの間隔。
const STEP: u32 = 8;
/// 一つの報告の文字列の数の上限。
const MOST_STRINGS: u32 = 256;
/// 一つの報告のデータのバイト数の上限。
const MOST_DATA: u32 = 61440;
/// 一つの報告の、文字列 (終わりを含む UTF-16) とデータのバイトの合計の上限。
const MOST_RECORD: u64 = 65464;
/// RPC の大きさの欄があふれる W の文字列の字数。
const OVERFLOWING: usize = 32767;

/// 開いた登録。
#[derive(Debug, Default, Save)]
pub struct Sources {
    /// 解いていないハンドル。
    open: BTreeSet<u32>,
    /// これまでに成った登録の数。
    made: u32,
}

impl Sources {
    /// 新しい登録のハンドルと、それが最初の登録か。数が尽きれば `None`。
    ///
    /// # 契約
    /// - 後: ハンドルは 0 でなく、開いている他のハンドルと違う @test(prop_handles_are_distinct_until_closed)
    pub fn register(&mut self) -> Option<(u32, bool)> {
        let handle = self.made.checked_mul(STEP)?.checked_add(FIRST)?;
        self.made = self.made.checked_add(1)?;
        self.open.insert(handle);
        Some((handle, self.made == 1))
    }

    /// `handle` が開いた登録か。
    #[must_use]
    pub fn is_open(&self, handle: u32) -> bool {
        self.open.contains(&handle)
    }

    /// `handle` の登録を解いた答え。
    ///
    /// # 契約
    /// - 後: 開いた登録なら解いて TRUE (最後のエラーは変えない)、他は FALSE と ERROR_INVALID_HANDLE @test(prop_handles_are_distinct_until_closed)
    pub fn close(&mut self, handle: u32) -> Answer {
        if self.open.remove(&handle) { Answer::new(1) } else { Answer::fail(WinError::INVALID_HANDLE, 0) }
    }
}

/// 報告の文字列の大きさ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Texts {
    /// 終わりの 0 を含む字数の合計 (A 版はバイト)。
    units: u64,
    /// ちょうど [`OVERFLOWING`] 字の W の文字列があるか。
    overflowing: bool,
    /// ASCII の外のバイトのある A の文字列があるか。
    beyond_ascii: bool,
}

impl Texts {
    /// 終わりの前が `length` 字の文字列を足した大きさ。`None` は読む長さを超える文字列で、合計は上限を超える。
    ///
    /// # 契約
    /// - 後: 字数の合計は `length + 1` (`None` は [`MOST_RECORD`]) 増える @test(the_recorded_longest_strings_fit)
    #[must_use]
    pub fn with(self, length: Option<usize>, encoding: Encoding, ascii: bool) -> Texts {
        let units = match length {
            Some(length) => len64(length).saturating_add(1),
            None => MOST_RECORD,
        };
        Texts {
            units: self.units.saturating_add(units),
            overflowing: self.overflowing || (encoding == Encoding::Wide && length == Some(OVERFLOWING)),
            beyond_ascii: self.beyond_ascii || (encoding == Encoding::Ansi && !ascii),
        }
    }

    /// RPC の大きさの欄があふれる文字列があるか。
    #[must_use]
    pub const fn overflowing(self) -> bool {
        self.overflowing
    }

    /// `size` バイトのデータと合わせた大きさが上限を超えるか。A の ASCII の外の字は UTF-16 にした字数を測っていないので、
    /// バイトの数では超える大きさは `None`。
    ///
    /// # 契約
    /// - 後: 字数の 2 倍とデータの和が [`MOST_RECORD`] を超えれば真 @test(the_recorded_longest_strings_fit)
    #[must_use]
    pub fn too_large(self, size: u32) -> Option<bool> {
        let large = self.units.saturating_mul(2).saturating_add(u64::from(size)) > MOST_RECORD;
        (!large || !self.beyond_ascii).then_some(large)
    }
}

/// 文字列の後に確かめる報告の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Report {
    /// ハンドルが開いた登録か。
    pub open: bool,
    /// 大きさがあるのにデータが NULL か。
    pub missing_data: bool,
    /// 文字列の数。
    pub strings: u32,
    /// データのバイト数。
    pub size: u32,
    /// 種類。
    pub kind: u16,
    /// RPC の大きさの欄があふれる文字列があるか。
    pub overflowing: bool,
    /// 大きさの合計が上限を超えるか。
    pub too_large: bool,
}

impl Report {
    /// この報告を断る最後のエラー。成る報告は `None`。
    ///
    /// # 契約
    /// - 後: 開いていなければ ERROR_INVALID_HANDLE、次に NULL のデータ、上限、大きさの合計、種類の順 @kani(report_checks_in_order)
    #[must_use]
    pub const fn refusal(self) -> Option<WinError> {
        if !self.open {
            Some(WinError::INVALID_HANDLE)
        } else if self.missing_data {
            Some(WinError::BAD_STUB_DATA)
        } else if self.strings > MOST_STRINGS || self.size > MOST_DATA || self.overflowing {
            Some(WinError::INVALID_BOUND)
        } else if self.too_large {
            Some(WinError::INVALID_PARAMETER)
        } else if !matches!(self.kind, 0 | 1 | 2 | 4 | 8 | 16) {
            Some(WinError::CRC)
        } else {
            None
        }
    }
}

#[cfg(kani)]
mod proofs;
