//! 前からある `GetLogicalProcessorInformation` の項目の表。
//!
//! Windows 実機 (808) で測った規則 (guest/machinfo.golden): 一つの項目は 24 バイトで、最初の項目はコア。コア・節・キャッシュ・
//! パッケージだけを並べる。使わない欄は 0。

use super::MASK;

#[cfg(kani)]
mod proofs;

/// 全ての項目の並び。
///
/// # 契約
/// - 後: [`entry`] の順の項目を [`laid`] で並べた [`BYTES`] バイト @test(super::tests::the_old_table_covers_the_processors)
#[must_use]
pub fn table() -> Vec<u8> {
    let mut bytes = Vec::with_capacity(ENTRIES * ENTRY);
    for at in 0..ENTRIES {
        bytes.extend_from_slice(&laid(entry(at)));
    }
    bytes
}

/// コアごとの項目の数 (コア・L1 のデータ・L1 の命令・L2)。
const PER_CORE: usize = 4;
/// 項目の数 (コアごとの項目と、L3・パッケージ・節)。
const ENTRIES: usize = 4 * PER_CORE + 3;
/// 項目のバイト数。
const ENTRY: usize = 24;
/// 全ての項目のバイト数。
pub const BYTES: u32 = 456;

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
const fn entry(at: usize) -> (u32, Relation) {
    let core = match at / PER_CORE {
        0 => 1,
        1 => 2,
        2 => 4,
        3 => 8,
        _ => {
            return match at % PER_CORE {
                0 => (MASK, Relation::Cache { level: 3, ways: 16, size: 0x80_0000, holds: Holds::Both }),
                1 => (MASK, Relation::Package),
                _ => (MASK, Relation::Node),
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
