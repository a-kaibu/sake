//! CPU の並び (`GetLogicalProcessorInformation`・`GetLogicalProcessorInformationEx`)。
//!
//! sake の機械は [`CORES`] 個のコアを持ち、コアは二つのスレッドを持たない。コアごとにモジュールと L1 のデータと命令・L2 の
//! キャッシュ、全てのコアに L3・一つのパッケージ・ダイ・NUMA の節・グループがある。
//!
//! `GetLogicalProcessorInformationEx` の項目の形と断り方は Windows 実機の 32 ビットと 64 ビットで測った
//! (guest/lpix.golden・guest/lpixwide.golden):
//! - 項目は種類の番号と長さで始まる可変長。一覧はパッケージ、コアごとにコア・モジュール・L1 のデータ・L1 の命令・L2
//!   (最初のコアは L3 も)、節、グループの順。ダイは一覧に入らない。節の拡張の問い合わせは節の項目を返す。
//! - 入れ物が足りなければ要る長さを返して ERROR_INSUFFICIENT_BUFFER。32 ビット (WOW64) は入る項目を丸ごと書き、
//!   64 ビットは何も書かない。
//! - 32 ビットは、コア・パッケージ・ダイ・モジュールの項目の GROUP_AFFINITY の予約の 6 バイトを書かない。

pub mod calls;
mod features;
pub mod legacy;
pub mod xstate;

/// CPUID の番号 1 の EAX から、SYSTEM_INFO の wProcessorLevel (表示の系列) と wProcessorRevision
/// (表示のモデル << 8 | ステッピング)。系列 6 と 15 はモデルに拡張のモデルを足し、15 は系列に拡張の系列を足す。
///
/// # 契約
/// - 後: (系列, モデル << 8 | ステッピング) を 16 ビットに収めた組 @test(sake::guests sysmisc::the_default_host_matches_windows) @kani(processor_level_revision)
#[must_use]
pub const fn level_and_revision(signature: u32) -> (u16, u16) {
    // EAX の並び: ステッピング 0..4、モデル 4..8、系列 8..12、拡張のモデル 16..20、拡張の系列 20..28。
    let [low, family_byte, high, top] = signature.to_le_bytes();
    let base_family = family_byte & 0xF;
    let extended = if base_family == 0xF { ((top & 0xF) << 4) | (high >> 4) } else { 0 };
    let high_model = if base_family == 6 || base_family == 0xF { (high & 0xF) << 4 } else { 0 };
    let model = (low >> 4) | high_model;
    // 系列は 0xF + 0xFF まで、リビジョンは (モデル, ステッピング) の 2 バイトで、どちらも 16 ビットに収まる。
    (u16::from_le_bytes([base_family, 0]).saturating_add(u16::from_le_bytes([extended, 0])), u16::from_le_bytes([low & 0xF, model]))
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// CPU の数。
pub const CORES: u32 = 4;
/// 全ての CPU のマスク。
pub const MASK: u32 = 0xF;

const _: () = assert!(CORES == 4 && MASK.count_ones() == CORES);

/// 呼び出し元の語の幅。
use sake_winapi::word::Word;

/// 尋ねる種類 (LOGICAL_PROCESSOR_RELATIONSHIP)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// コア。
    Cores,
    /// NUMA の節。
    Nodes,
    /// キャッシュ。
    Caches,
    /// パッケージ。
    Packages,
    /// グループ。
    Groups,
    /// ダイ。
    Dies,
    /// NUMA の節 (拡張)。
    NodesEx,
    /// モジュール。
    Modules,
    /// 全て。
    All,
}

/// 種類の番号 `relationship` の意味。
///
/// # 契約
/// - 拒む: 知らない番号は `None`
/// - 後: 0..=7 と 0xFFFF の意味 @test(only_the_listed_relationships_are_known)
#[must_use]
pub const fn asked(relationship: u32) -> Option<Asked> {
    Some(match relationship {
        0 => Asked::Cores,
        1 => Asked::Nodes,
        2 => Asked::Caches,
        3 => Asked::Packages,
        4 => Asked::Groups,
        5 => Asked::Dies,
        6 => Asked::NodesEx,
        7 => Asked::Modules,
        0xFFFF => Asked::All,
        _ => return None,
    })
}

/// キャッシュ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cache {
    level: u8,
    ways: u8,
    size: u32,
    /// PROCESSOR_CACHE_TYPE (0 は共用、1 は命令、2 はデータ)。
    holds: u32,
}

const L1_DATA: Cache = Cache { level: 1, ways: 8, size: 0x8000, holds: 2 };
const L1_CODE: Cache = Cache { level: 1, ways: 8, size: 0x8000, holds: 1 };
const L2: Cache = Cache { level: 2, ways: 4, size: 0x4_0000, holds: 0 };
const L3: Cache = Cache { level: 3, ways: 16, size: 0x80_0000, holds: 0 };
/// キャッシュの行のバイト数。
const LINE: u16 = 64;

/// 項目の表すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item {
    Core(u32),
    Package,
    Die,
    Module(u32),
    Node,
    Cache(u32, Cache),
    Group,
}

/// 一つの項目。`bytes` は書くバイトで、`size` は項目の長さ (後ろの書かないバイトを含む)。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Record {
    bytes: Vec<u8>,
    size: u32,
}

impl Item {
    fn record(self, width: Word) -> Record {
        let word = sake_num::host_len(width.size());
        let (relation, body, mask): (u32, Vec<u8>, Option<u32>) = match self {
            Item::Core(mask) => (0, vec![0; 24], Some(mask)),
            Item::Package => (3, vec![0; 24], Some(MASK)),
            Item::Die => (5, vec![0; 24], Some(MASK)),
            Item::Module(mask) => (7, vec![0; 24], Some(mask)),
            Item::Node => (1, vec![0; 24], Some(MASK)),
            Item::Cache(mask, cache) => {
                let mut body = vec![cache.level, cache.ways];
                body.extend_from_slice(&LINE.to_le_bytes());
                body.extend_from_slice(&cache.size.to_le_bytes());
                body.extend_from_slice(&cache.holds.to_le_bytes());
                body.resize(32, 0);
                (2, body, Some(mask))
            }
            Item::Group => {
                // 最大と有効のグループは一つ、その下に最大と有効の CPU の数とマスク。
                let mut body = vec![1, 0, 1, 0];
                body.resize(24, 0);
                let [count, ..] = CORES.to_le_bytes();
                body.extend_from_slice(&[count, count]);
                body.resize(64, 0);
                body.extend_from_slice(&MASK.to_le_bytes());
                body.resize(64_usize.saturating_add(word), 0);
                (4, body, None)
            }
        };
        let mut body = body;
        if let Some(mask) = mask {
            // 項目の欄の後は、グループの数 (2 バイト) と GROUP_AFFINITY (マスク・グループ 0・予約 6 バイト)。
            let at = body.len().saturating_sub(2);
            if let Some(count) = body.get_mut(at) {
                *count = 1;
            }
            body.extend_from_slice(&mask.to_le_bytes());
            body.resize(body.len().saturating_add(word.saturating_sub(4)).saturating_add(8), 0);
        }
        let size = sake_num::Clamped::clamped(body.len().saturating_add(8));
        let mut bytes = relation.to_le_bytes().to_vec();
        bytes.extend_from_slice(&u32::to_le_bytes(size));
        bytes.extend(body);
        // WOW64 は、この形の項目の予約の 6 バイトを書かない。
        if width == Word::Narrow && matches!(self, Item::Core(_) | Item::Package | Item::Die | Item::Module(_)) {
            bytes.truncate(bytes.len().saturating_sub(6));
        }
        Record { bytes, size }
    }
}

/// `asked` の項目の順。
fn items(asked: Asked) -> Vec<Item> {
    let cores = (0..CORES).map(|core| 1_u32.wrapping_shl(core));
    let caches = |core: u32| {
        let mut own = vec![Item::Cache(core, L1_DATA), Item::Cache(core, L1_CODE), Item::Cache(core, L2)];
        if core == 1 {
            own.push(Item::Cache(MASK, L3));
        }
        own
    };
    match asked {
        Asked::Cores => cores.map(Item::Core).collect(),
        Asked::Nodes | Asked::NodesEx => vec![Item::Node],
        Asked::Caches => cores.flat_map(caches).collect(),
        Asked::Packages => vec![Item::Package],
        Asked::Groups => vec![Item::Group],
        Asked::Dies => vec![Item::Die],
        Asked::Modules => cores.map(Item::Module).collect(),
        Asked::All => {
            let mut all = vec![Item::Package];
            for core in cores {
                all.extend([Item::Core(core), Item::Module(core)]);
                all.extend(caches(core));
            }
            all.extend([Item::Node, Item::Group]);
            all
        }
    }
}

/// 尋ね方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Query {
    /// 種類。
    pub asked: Asked,
    /// 呼び出し元の語の幅。
    pub width: Word,
    /// 入れ物の大きさ。
    pub capacity: u32,
}

/// 答え方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    /// 要る長さ。
    pub need: u32,
    /// 入れ物に全て入るか。
    pub fits: bool,
    /// 入れ物の初めからの位置と、書くバイト列。
    pub writes: Vec<(u32, Vec<u8>)>,
}

/// `query` への答え。
///
/// # 契約
/// - 後: 要る長さは項目の長さの和。全て入れば全ての項目を、足りなければ 32 ビットは入る項目だけを、64 ビットは何も書かない
///   @test(records_fill_the_needed_length) @test(sake::guests lpix::the_default_host_matches_windows)
#[must_use]
pub fn answer(Query { asked, width, capacity }: Query) -> Answer {
    let mut need = 0_u32;
    let mut writes = Vec::new();
    for item in items(asked) {
        let record = item.record(width);
        let at = need;
        need = need.saturating_add(record.size);
        if need <= capacity {
            writes.push((at, record.bytes));
        }
    }
    let fits = need <= capacity;
    if !fits && width == Word::Wide {
        writes.clear();
    }
    Answer { need, fits, writes }
}
