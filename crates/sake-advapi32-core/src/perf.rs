//! 性能カウンター (perflib V2) の提供側と利用側 (Windows 実機 guest/perfctr.golden・x64perfctr.golden)。
//!
//! 提供側はカウンターの組を登録し、インスタンスの塊 (PERF_COUNTERSET_INSTANCE と、カウンターごとの 8 バイトの値の枠と、名前) を
//! ヒープに作って値を書く。利用側から提供側の組は見えないので、足そうとしたカウンターは ERROR_WMI_GUID_NOT_FOUND になり、
//! 読み出しは見出しだけを返す。

pub mod instance;
pub mod provider;
pub mod query;
#[cfg(test)]
mod tests;

use sake_ordered::{BTreeMap, BTreeSet};
use sake_save::Save;
use sake_winapi::step::Halt;

use crate::cases::PerfCase;

/// カウンターの組の GUID。
pub type SetId = [u8; 16];

/// 値の枠の大きさ。
const SLOT: u32 = 8;
/// PERF_COUNTERSET_INSTANCE の大きさ。
const HEADER: u32 = 32;
/// 参照で値を持つカウンターの印 (PERF_ATTRIB_BY_REFERENCE)。
const BY_REFERENCE: u64 = 1;
/// カウンターの型の 8 バイトの値の指定 (PERF_SIZE_LARGE のビット)。
const LARGE: u32 = 0x100;

/// 値の枠に書けるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Kind {
    /// 番地 (参照で持つカウンター)。
    Reference,
    /// 4 バイトの値。
    Long,
    /// 8 バイトの値。
    LongLong,
}

/// PERF_COUNTER_INFO の型 `ty` と属性 `attributes` のカウンターに書けるもの。Size の欄は見ない (guest/perfctr.golden の
/// mixed set)。
///
/// # 契約
/// - 後: 参照の印があれば番地、無ければ型の 0x100 のビットがあれば 8 バイト、無ければ 4 バイト @test(a_counter_takes_one_form)
#[must_use]
pub const fn kind_of(ty: u32, attributes: u64) -> Kind {
    if attributes & BY_REFERENCE != 0 {
        Kind::Reference
    } else if ty & LARGE != 0 {
        Kind::LongLong
    } else {
        Kind::Long
    }
}

/// 登録した一つのカウンター。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Counter {
    /// 番号。
    pub id: u32,
    /// 書けるもの。
    pub kind: Kind,
}

/// 一つのインスタンス。
#[derive(Debug, Save)]
pub struct Instance {
    /// 作った提供側のハンドル。
    owner: u32,
    /// 組。
    set: SetId,
    /// 名前の UTF-16 の単位。
    name: Vec<u16>,
    /// 番号。
    id: u32,
}

/// 一つの提供側。
#[derive(Debug, Default, Save)]
pub struct Provider {
    /// 登録した組のカウンター (登録した順)。
    sets: BTreeMap<SetId, Vec<Counter>>,
}

/// 性能カウンターの状態。
#[derive(Debug, Default, Save)]
pub struct Perf {
    /// 提供側のハンドルごとの中身。
    providers: BTreeMap<u32, Provider>,
    /// 塊の番地ごとのインスタンス。値を書くのと消すのは、どの提供側のハンドルからもできる。
    instances: BTreeMap<u32, Instance>,
    /// 開いた問い合わせのハンドル。
    queries: BTreeSet<u32>,
    /// これまでに作ったハンドルの数。
    made: u32,
}

/// 作るハンドルの初め。
const FIRST: u32 = 0x0E90_0000;

impl Perf {
    /// 使っていないハンドルを一つ作る。尽きれば `None`。
    fn handle(&mut self) -> Option<u32> {
        let handle = self.made.checked_mul(8)?.checked_add(FIRST)?;
        self.made = self.made.checked_add(1)?;
        Some(handle)
    }
}

/// インスタンスの塊に入るもの。
#[derive(Clone, Copy, Debug)]
pub struct Contents {
    /// カウンターの数。
    pub counters: usize,
    /// 名前の単位の数 (終わりの 0 を除く)。
    pub units: usize,
}

/// `contents` を入れるインスタンスの塊の大きさ。収まらなければ `None`。
///
/// # 契約
/// - 後: 見出しと値の枠と名前と終わりの 0 を 8 の倍数に切り上げた大きさ @test(an_instance_holds_its_slots_and_name)
#[must_use]
pub fn instance_size(contents: Contents) -> Option<u32> {
    let slots = u32::try_from(contents.counters).ok()?.checked_mul(SLOT)?;
    let name = u32::try_from(contents.units).ok()?.checked_add(1)?.checked_mul(2)?;
    HEADER.checked_add(slots)?.checked_add(name)?.checked_next_multiple_of(8)
}

/// 扱わない使い方 `case` で止まる。
fn refusal(case: PerfCase) -> Halt {
    Halt::Refused(case.into())
}
