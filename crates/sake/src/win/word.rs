//! プログラムの番地の幅。kernel32 の状態のうち、ゲストのメモリに欄を持つもの (クリティカルセクション・TLS) と、ヒープの揃えが、これで決まる。

use sake_cpu::exec::MemFault;

use super::Windows;
use super::env::abi::Batch;
use crate::guest::Va;

/// 番地の幅の語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(in crate::win) enum Word {
    /// 4 バイト (32 ビットのプログラム)。
    Narrow,
    /// 8 バイト (x64 のプログラム)。
    Wide,
}

impl Word {
    /// バイト数。
    ///
    /// # 契約
    /// - 後: 4 か 8 @test(sake::guests x64locks::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> u32{len: len == 4 || len == 8})]
    pub(in crate::win) const fn len(self) -> u32 {
        match self {
            Self::Narrow => 4,
            Self::Wide => 8,
        }
    }

    /// 全てのビットが 1 の値。
    ///
    /// # 契約
    /// - 後: 幅いっぱいの -1 @test(sake::guests x64locks::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 二つの値のどちらか
    #[flux_rs::spec(fn(Self) -> u64)]
    pub(in crate::win) const fn ones(self) -> u64 {
        match self {
            Self::Narrow => 0xFFFF_FFFF,
            Self::Wide => u64::MAX,
        }
    }

    /// `at` の語を読む。
    ///
    /// # 契約
    /// - 拒む: 触れられなければその `MemFault`
    /// - 後: 0 を上に広げた値 @test(sake::guests x64locks::the_default_host_matches_windows)
    /// - 変える: memory
    /// - 失敗: 変えうる memory — 理由を覚える
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(Self, &mut Batch, Va) -> Result<u64, MemFault>)]
    pub(in crate::win) fn read(self, memory: &mut Batch<'_, '_>, at: Va) -> Result<u64, MemFault> {
        match self {
            Self::Narrow => memory.read_u32(at).map(u64::from),
            Self::Wide => {
                let mut bytes = [0; 8];
                memory.read(at, &mut bytes)?;
                Ok(u64::from_le_bytes(bytes))
            }
        }
    }

    /// `at` に番地か 0 から始まる数 `value` を書く。
    ///
    /// # 契約
    /// - 拒む: 触れられなければその `MemFault`
    /// - 後: 語は `value` (広い語の上は 0) @test(sake::guests x64locks::the_default_host_matches_windows)
    /// - 変える: memory
    /// - 失敗: 変えうる memory — 一部を書いた後で触れられない所に当たる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(Self, &mut Batch, Va, u32) -> Result<(), MemFault>)]
    pub(in crate::win) fn write(self, memory: &mut Batch<'_, '_>, at: Va, value: u32) -> Result<(), MemFault> {
        match self {
            Self::Narrow => memory.write_u32(at, value),
            Self::Wide => memory.write(at, &u64::from(value).to_le_bytes()),
        }
    }
}

impl Windows {
    /// 動いているプログラムの番地の幅。
    ///
    /// # 契約
    /// - 後: PE32+ のプロセスなら広い語 @test(sake::guests x64locks::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> Word)]
    pub(in crate::win) const fn word(&self) -> Word {
        if self.is_wide() { Word::Wide } else { Word::Narrow }
    }
}
