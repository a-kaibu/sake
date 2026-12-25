//! シグナルの設定の、ゲストのメモリの並び。判断は [`sake_linux_core::signals`] にある。

use kome::AddrWidth;
use sake_cpu::alu::low32;

pub use sake_linux_core::signals::*;

use crate::abi::Abi;

/// ゲストのメモリに置く形を持つ設定。
pub trait Record: Sized {
    /// メモリの並びのバイト数。
    fn record(abi: Abi) -> usize;

    /// メモリの並びから読む。長さが [`Record::record`] でなければ `None`。
    fn read(abi: Abi, bytes: &[u8]) -> Option<Self>;

    /// メモリの並び。[`Record::read`] が同じ値を読む。
    fn bytes(self, abi: Abi) -> Vec<u8>;
}

impl Record for Action {
    /// メモリの並びのバイト数。
    ///
    /// # 契約
    /// - 後: 三つの `long` と、64 個のシグナルのビット @test(signal_calls_match_linux)
    #[flux_rs::spec(fn(Abi) -> usize{v: 12 <= v && v <= 32})]
    fn record(abi: Abi) -> usize {
        match abi.width() {
            AddrWidth::Bits32 => 20,
            AddrWidth::Bits64 => 32,
        }
    }

    /// メモリの並びから読む。
    ///
    /// # 契約
    /// - 拒む: 長さが [`Action::record`] でなければ `None`
    /// - 後: 関数・旗・戻る関数・止めるシグナルの、小さい順の並び @test(signal_calls_match_linux)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (違う長さは拒む)
    fn read(abi: Abi, bytes: &[u8]) -> Option<Action> {
        let (words, mask) = bytes.split_last_chunk::<8>()?;
        let [handler, flags, restorer] = *abi.decode(words).as_array()?;
        Some(Action { handler, flags, restorer, mask: u64::from_le_bytes(*mask) })
    }

    /// メモリの並び。
    ///
    /// # 契約
    /// - 後: [`Action::read`] が同じ動作を読む並び @test(signal_calls_match_linux)
    ///
    /// 篩型で絞らない: 長さは [`Self::record`] で、並びの長さは型の上では見えない
    fn bytes(self, abi: Abi) -> Vec<u8> {
        let mut bytes = abi.encode(&[self.handler, self.flags, self.restorer]);
        bytes.extend(self.mask.to_le_bytes());
        bytes
    }
}

impl Record for AltStack {
    /// メモリの並びのバイト数。
    ///
    /// # 契約
    /// - 後: 三つの `long` (旗の後ろは、`long` の境までの隙間) @test(signal_calls_match_linux)
    #[flux_rs::spec(fn(Abi) -> usize{v: 12 <= v && v <= 32})]
    fn record(abi: Abi) -> usize {
        match abi.width() {
            AddrWidth::Bits32 => 12,
            AddrWidth::Bits64 => 24,
        }
    }

    /// メモリの並びから読む。
    ///
    /// # 契約
    /// - 拒む: 長さが [`AltStack::record`] でなければ `None`
    /// - 後: 先頭・旗・バイト数の、小さい順の並び。旗の後ろの隙間は見ない @test(signal_calls_match_linux)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (違う長さは拒む)
    fn read(abi: Abi, bytes: &[u8]) -> Option<AltStack> {
        let [start, flags, size] = *abi.decode(bytes).as_array()?;
        Some(AltStack { start, flags: low32(flags), size })
    }

    /// メモリの並び。
    ///
    /// # 契約
    /// - 後: [`AltStack::read`] が同じスタックを読む並び。旗の後ろの隙間は 0 @test(signal_calls_match_linux)
    ///
    /// 篩型で絞らない: 長さは [`Self::record`] で、並びの長さは型の上では見えない
    fn bytes(self, abi: Abi) -> Vec<u8> {
        abi.encode(&[self.start, u64::from(self.flags), self.size])
    }
}
