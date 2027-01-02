//! 例外の記録 (EXCEPTION_RECORD) と、そのフラグと番号。

use sake_win64::context::Record;
use sake_winapi::error::{STATUS_ACCESS_VIOLATION, STATUS_BREAKPOINT, STATUS_FLOAT_DENORMAL_OPERAND, STATUS_FLOAT_MULTIPLE_FAULTS, STATUS_FLOAT_MULTIPLE_TRAPS, STATUS_FLOAT_UNDERFLOW};
use sake_winapi::exception::{Detail, Exception, Touch, Violation};

use crate::ticks::return_words_64;

/// 例外の記録のバイト数。
pub(super) const RECORD_BYTES: u32 = 80;
/// 例外の記録の引数の数の上限 (EXCEPTION_MAXIMUM_PARAMETERS)。
pub(super) const MAX_PARAMS: u32 = 15;

/// 例外の記録のフラグ。
pub(super) const EXCEPTION_NONCONTINUABLE: u32 = 0x01;
pub(super) const EXCEPTION_UNWINDING: u32 = 0x02;
pub(super) const EXCEPTION_EXIT_UNWIND: u32 = 0x04;
pub(super) const EXCEPTION_STACK_INVALID: u32 = 0x08;
pub(super) const EXCEPTION_NESTED_CALL: u32 = 0x10;
/// 巻き戻しのどちらかのフラグ。
pub(super) const EXCEPTION_UNWIND: u32 = EXCEPTION_UNWINDING | EXCEPTION_EXIT_UNWIND;

/// 配送が上げる例外の番号。
pub(super) const STATUS_NONCONTINUABLE_EXCEPTION: u32 = 0xC000_0025;
pub(super) const STATUS_INVALID_DISPOSITION: u32 = 0xC000_0026;
pub(super) const STATUS_UNWIND: u32 = 0xC000_0027;
pub(super) const STATUS_BAD_STACK: u32 = 0xC000_0028;
pub(super) const STATUS_INVALID_UNWIND_TARGET: u32 = 0xC000_0029;

/// 例外の記録 (EXCEPTION_RECORD)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExceptionRecord {
    pub(super) code: u32,
    pub(super) flags: u32,
    /// 前の例外の記録のアドレス (無ければ 0)。
    pub(super) record: u32,
    pub(super) address: u32,
    pub(super) params: u32,
    pub(super) info: [u32; 15],
}

impl ExceptionRecord {
    /// 引数の無い記録。
    pub(super) const fn plain(code: u32, flags: u32, record: u32, address: u32) -> ExceptionRecord {
        ExceptionRecord { code, flags, record, address, params: 0, info: [0; 15] }
    }

    /// CPU が起こした例外の記録。アクセス違反は触れ方 (読み 0、書き 1、実行 8) とアドレスの二つの引数を
    /// 持つ。SSE の例外は 0 と MXCSR の二つの引数を持つ (guest/sse.golden)。ブレークポイントと x87 の例外は
    /// 0 の引数を一つ持つ (guest/seh.golden の break と wait)。
    ///
    /// # 契約
    /// - 後: 例外の番号とアドレス、アクセス違反なら触れ方とアドレスの二つの引数、SSE の例外なら 0 と MXCSR の二つの引数、ブレークポイントと x87 の例外なら 0 の引数一つ、他は引数なし @test(sake::guests seh::the_default_host_matches_windows)
    pub(super) fn of(exception: Exception) -> ExceptionRecord {
        let mut record = ExceptionRecord::plain(exception.code, 0, 0, exception.eip);
        if exception.code == STATUS_BREAKPOINT || (STATUS_FLOAT_DENORMAL_OPERAND..=STATUS_FLOAT_UNDERFLOW).contains(&exception.code) {
            record.params = 1;
        }
        let pair = match exception.detail {
            Detail::Plain => None,
            Detail::Access(violation) => Some((
                match violation.access {
                    Touch::Read => 0,
                    Touch::Write => 1,
                    Touch::Execute => 8,
                },
                violation.addr,
            )),
            Detail::Simd { mxcsr } => Some((0, mxcsr)),
        };
        if let Some((first, second)) = pair {
            record.params = 2;
            record.info = [first, second, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        }
        record
    }

    /// 実行の終わり方に残す例外 (アクセス違反なら、引数の触れ方とアドレス)。
    pub(super) const fn exception(&self) -> Exception {
        let [first, second, ..] = self.info;
        let detail = if self.params < 2 {
            Detail::Plain
        } else if self.code == STATUS_ACCESS_VIOLATION {
            Detail::Access(Violation {
                addr: second,
                access: match first {
                    1 => Touch::Write,
                    8 => Touch::Execute,
                    _ => Touch::Read,
                },
            })
        } else if self.code == STATUS_FLOAT_MULTIPLE_TRAPS || self.code == STATUS_FLOAT_MULTIPLE_FAULTS {
            Detail::Simd { mxcsr: second }
        } else {
            Detail::Plain
        };
        Exception { code: self.code, eip: self.address, detail }
    }

    /// ゲストのメモリの形。
    ///
    /// # 契約
    /// - 後: 番号、フラグ、前の記録、アドレス、引数の数、15 の引数の順の 80 バイト @test(a_record_and_a_block_round_trip_through_their_bytes)
    pub(super) fn bytes(&self) -> [u8; 80] {
        let head = [self.code, self.flags, self.record, self.address, self.params];
        words_bytes(head.iter().chain(self.info.iter()))
    }

    /// ゲストのメモリの形から読む。
    ///
    /// # 契約
    /// - 後: [`ExceptionRecord::bytes`] の逆 @test(a_record_and_a_block_round_trip_through_their_bytes)
    pub(super) fn from_bytes(bytes: &[u8; 80]) -> ExceptionRecord {
        // 残りの切れ端の型紙 (`[.., info @ ..]`) は Flux が扱えないので、引数は 5 語目から読む。
        let [code, flags, record, address, params]: [u32; 5] = bytes_words(bytes);
        let mut info = [0u32; 15];
        for (word, chunk) in info.iter_mut().zip(bytes.as_chunks::<4>().0.iter().skip(5)) {
            *word = u32::from_le_bytes(*chunk);
        }
        ExceptionRecord { code, flags, record, address, params, info }
    }
}

/// 例外 `exception` の、x64 の EXCEPTION_RECORD。
///
/// # 契約
/// - 後: [`ExceptionRecord::of`] の記録の、番地と引数を 8 バイトに広げた形 @test(sake::guests x64vectored::the_default_host_matches_windows)
#[must_use]
pub fn wide_record(exception: Exception) -> [u8; 152] {
    let record = ExceptionRecord::of(exception);
    let information = record.info.map(u64::from);
    Record { code: record.code, flags: record.flags, address: u64::from(record.address), count: record.params, information }.bytes()
}

/// x64 の記録 `record` の例外。
///
/// # 契約
/// - 後: 番号と番地の下の 32 ビット。アクセス違反の二つの引数は触れ方とアドレス @kani(wide_records_read_back)
#[must_use]
pub const fn recorded(record: &Record) -> Exception {
    let [access, addr, ..] = record.information;
    let touch = match access {
        0 => Some(Touch::Read),
        1 => Some(Touch::Write),
        8 => Some(Touch::Execute),
        _ => None,
    };
    let detail = match touch {
        Some(access) if record.code == STATUS_ACCESS_VIOLATION && record.count >= 2 => Detail::Access(Violation { addr: return_words_64(addr).0, access }),
        _ => Detail::Plain,
    };
    Exception { code: record.code, eip: return_words_64(record.address).0, detail }
}

/// 32 ビットの語を順に並べたバイト列。
pub(super) fn words_bytes<'a, const N: usize, I: Iterator<Item = &'a u32>>(words: I) -> [u8; N] {
    let mut out = [0u8; N];
    for (chunk, word) in out.as_chunks_mut::<4>().0.iter_mut().zip(words) {
        *chunk = word.to_le_bytes();
    }
    out
}

/// バイト列を 32 ビットの語に読む。
pub(super) fn bytes_words<const N: usize, const M: usize>(bytes: &[u8; N]) -> [u32; M] {
    let mut out = [0u32; M];
    for (word, chunk) in out.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *word = u32::from_le_bytes(*chunk);
    }
    out
}
