//! CPU の並び (kernel32 の `GetLogicalProcessorInformation`)。
//!
//! sake の機械は、割り当てのマスク ([`PROCESSORS`]) のビットごとに一つのコアを持ち、コアは二つのスレッドを持たない。コアごとに
//! L1 のデータと命令・L2 のキャッシュ、全てのコアに L3・一つのパッケージ・一つの NUMA の節がある。キャッシュの行の大きさは
//! CPUID の CLFLUSH の行 (64 バイト) と同じ。
//!
//! Windows 実機 (808) で測った規則 (guest/machinfo.golden):
//! - 一つの項目は 24 バイトで、最初の項目はコア。コア・節・キャッシュ・パッケージだけを並べる。コアのマスクの和は
//!   GetSystemInfo のマスク。使わない欄は 0。
//! - 入れ物が足りなければ (NULL と 0 も) 何も書かずに要る大きさを書き、ERROR_INSUFFICIENT_BUFFER で FALSE。
//! - 成功は最後のエラーを変えない。大きさの受け取り先が NULL なら ERROR_INVALID_PARAMETER で FALSE。

use super::super::affinity::PROCESSORS;
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, FALSE, TRUE, api};
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;

/// CPU の並びの関数。
pub static APIS: [Api; 1] = [
    api!(Kernel32, "GetLogicalProcessorInformation", get_logical_processor_information),
];

/// CPU の数。
const CORES: usize = 4;
/// コアごとの項目の数 (コア・L1 のデータ・L1 の命令・L2)。
const PER_CORE: usize = 4;
/// 項目の数 (コアごとの項目と、L3・パッケージ・節)。
const ENTRIES: usize = CORES * PER_CORE + 3;
/// 項目のバイト数。
const ENTRY: usize = 24;
/// 全ての項目のバイト数。
const BYTES: u32 = 456;

const _: () = assert!(PROCESSORS == 0xF && PROCESSORS.count_ones() == 4 && CORES == 4);
const _: () = assert!(ENTRIES * ENTRY == 456);

/// キャッシュの種類 (PROCESSOR_CACHE_TYPE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Holds {
    /// 命令とデータ (CacheUnified)。
    Both,
    /// 命令 (CacheInstruction)。
    Instructions,
    /// データ (CacheData)。
    Data,
}

/// 項目の表すもの (LOGICAL_PROCESSOR_RELATIONSHIP と、その欄)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Relation {
    /// 一つのコア (RelationProcessorCore。スレッドは一つなので印は 0)。
    Core,
    /// NUMA の節 0 (RelationNumaNode)。
    Node,
    /// キャッシュ (RelationCache)。
    Cache { level: u8, ways: u8, size: u32, holds: Holds },
    /// 一つのパッケージ (RelationProcessorPackage)。
    Package,
}

/// キャッシュの行のバイト数。
const LINE: u16 = 64;

/// `at` 番目の項目のマスクと、表すもの。
///
/// # 契約
/// - 後: コアごとに、そのコアのマスクでコア・L1 のデータ (32 KiB)・L1 の命令 (32 KiB)・L2 (256 KiB)、続けて全てのマスクで L3 (8 MiB)・パッケージ・節 @kani(logical_processor_entries)
///
/// 篩型で絞らない: 番目はどの値でも (コアの外は共有のもの)
#[flux_rs::spec(fn(usize) -> (u32, Relation))]
const fn entry(at: usize) -> (u32, Relation) {
    let core = match at / PER_CORE {
        0 => 1,
        1 => 2,
        2 => 4,
        3 => 8,
        _ => {
            return match at % PER_CORE {
                0 => (PROCESSORS, Relation::Cache { level: 3, ways: 16, size: 0x80_0000, holds: Holds::Both }),
                1 => (PROCESSORS, Relation::Package),
                _ => (PROCESSORS, Relation::Node),
            };
        }
    };
    match at % PER_CORE {
        0 => (core, Relation::Core),
        1 => (core, Relation::Cache { level: 1, ways: 8, size: 0x8000, holds: Holds::Data }),
        2 => (core, Relation::Cache { level: 1, ways: 8, size: 0x8000, holds: Holds::Instructions }),
        _ => (core, Relation::Cache { level: 2, ways: 4, size: 0x4_0000, holds: Holds::Both }),
    }
}

/// 項目の SYSTEM_LOGICAL_PROCESSOR_INFORMATION の並び。
///
/// # 契約
/// - 後: マスク、関係の番号 (コア 0・節 1・キャッシュ 2・パッケージ 3)、キャッシュなら水準・組の数・行・大きさ・種類、他の欄は 0 @kani(logical_processor_entries)
///
/// 篩型で絞らない: 欄はどの値でも (並べるだけ)
#[flux_rs::spec(fn((u32, Relation)) -> [u8; 24])]
const fn laid((mask, relation): (u32, Relation)) -> [u8; ENTRY] {
    let [m0, m1, m2, m3] = mask.to_le_bytes();
    let (number, level, ways, line, size, holds) = match relation {
        Relation::Core => (0, 0, 0, 0, 0, 0),
        Relation::Node => (1, 0, 0, 0, 0, 0),
        Relation::Cache { level, ways, size, holds } => {
            let holds = match holds {
                Holds::Both => 0,
                Holds::Instructions => 1,
                Holds::Data => 2,
            };
            (2, level, ways, LINE, size, holds)
        }
        Relation::Package => (3, 0, 0, 0, 0, 0),
    };
    let [l0, l1] = line.to_le_bytes();
    let [s0, s1, s2, s3] = size.to_le_bytes();
    [m0, m1, m2, m3, number, 0, 0, 0, level, ways, l0, l1, s0, s1, s2, s3, holds, 0, 0, 0, 0, 0, 0, 0]
}

/// `GetLogicalProcessorInformation(入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: 大きさの欄を読めないか、書けなければ呼び出し元のスレッドのアクセス違反の返事
/// - 後: 大きさの受け取り先が NULL なら ERROR_INVALID_PARAMETER で FALSE。要る大きさ (456) を `*length` に書き、入れ物が足りなければ何も書かずに ERROR_INSUFFICIENT_BUFFER で FALSE、足りれば [`entry`] の項目を並べて TRUE (最後のエラーは変えない) @test(sake::guests machinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va)) -> Result<Reply, End>)]
fn get_logical_processor_information(ctx: &mut Ctx<'_, '_, Kernel32>, (buffer, length): (Va, Va)) -> Result<Reply, End> {
    if length.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let given = match ctx.read_or_raise::<u32>(length)? {
        Ok(given) => given,
        Err(reply) => return Ok(reply),
    };
    if given >= BYTES {
        let mut bytes = Vec::with_capacity(ENTRIES * ENTRY);
        for at in 0..ENTRIES {
            bytes.extend_from_slice(&laid(entry(at)));
        }
        if let Err(reply) = ctx.write_or_raise(buffer, &bytes)? {
            return Ok(reply);
        }
    }
    if let Err(reply) = ctx.write_or_raise(length, &BYTES.to_le_bytes())? {
        return Ok(reply);
    }
    if given < BYTES { ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE) } else { Ok(Reply::Return(TRUE)) }
}

#[cfg(kani)]
mod proofs;
