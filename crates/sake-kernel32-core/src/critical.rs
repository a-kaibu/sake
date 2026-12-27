//! クリティカルセクションの回る回数・待つスレッドの数・記録の置き場の計算。Windows 実機 (guest/spincount・critsecex・spinzero・numaspin の golden) で測った。

/// 回る回数の欄 (既定の初期化が置く、回る回数を動的に決める印と回数)。
pub const DEFAULT_SPIN: u32 = 0x0200_07D0;
/// SpinCount の、回る回数を動的に決める印。
pub const DYNAMIC_SPIN: u32 = 0x0200_0000;
/// SpinCount の回る回数の部分。
pub const SPIN_MASK: u32 = 0x00FF_FFFF;
/// 待たせても減らさない回る回数 (guest/spinzero.golden)。
const SPIN_FLOOR: u32 = 100;

/// 回る回数を渡す初期化が SpinCount に置く値。
///
/// # 契約
/// - 後: `spin` の下位 24 ビット ([`SPIN_MASK`]。上位の 8 ビットは印の場所で、渡した値からは落とす。guest/spincount.golden)。それが 0 なら既定の印と回数 (どちらも 0 でない) @test(sake::guests spincount::the_default_host_matches_windows) @kani(given_spin_bits)
#[flux_rs::sig(fn(u32) -> u32{v: v != 0})]
#[must_use]
pub const fn given_spin(spin: u32) -> u32 {
    let given = spin & SPIN_MASK;
    if given == 0 { DEFAULT_SPIN } else { given }
}

/// InitializeCriticalSectionEx の旗 (CRITICAL_SECTION_NO_DEBUG_INFO と RTL_CRITICAL_SECTION_FLAG_*)。
/// DebugInfo の記録を作らない印 (InitializeCriticalSectionEx の旗で、SpinCount の欄にも置く)。
pub const NO_DEBUG_INFO_FLAG: u32 = 0x0100_0000;
const STATIC_INIT: u32 = 0x0400_0000;
const RESOURCE_TYPE: u32 = 0x0800_0000;
const FORCE_DEBUG_INFO: u32 = 0x1000_0000;
/// 断る旗のビットと、断る回数のビット (guest/critsecex.golden)。
const REFUSED_FLAGS: u32 = 0xE000_0000;
const REFUSED_SPIN: u32 = 0xFF00_0000;

/// InitializeCriticalSectionEx の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExInit {
    /// FALSE と ERROR_INVALID_PARAMETER (構造に書かない)。
    Invalid,
    /// 構造に書かずに TRUE。
    Static,
    /// DebugInfo に ntdll の記録を置く (測っていない置き場所)。
    ForcedDebugInfo,
    /// この SpinCount で他の欄を InitializeCriticalSection と同じく書いて TRUE。
    Fields(u32),
}

/// InitializeCriticalSectionEx に渡す値。
#[derive(Clone, Copy, Debug)]
pub struct Request {
    /// 回る回数。
    pub spin: u32,
    /// 旗。
    pub flags: u32,
}

/// 回る回数 `spin` と旗 `flags` の InitializeCriticalSectionEx の答え。
///
/// # 契約
/// - 後: 回る回数の上の 8 ビットか旗のビット 29-31 が立つか、NO_DEBUG_INFO と FORCE_DEBUG_INFO の組なら `Invalid`。他で STATIC_INIT なら `Static`、FORCE_DEBUG_INFO なら `ForcedDebugInfo`。他は DYNAMIC_SPIN か回る回数 0 なら既定の印と回数、そうでなければ回る回数に、NO_DEBUG_INFO と RESOURCE_TYPE の旗のビットを足した `Fields`。旗の下の 24 ビットは使わない (guest/critsecex.golden) @test(sake::guests critsecex::the_default_host_matches_windows) @kani(critical_section_ex_rules)
///
/// 篩型で絞らない: 回る回数と旗はゲストの値で、u32 の全ての値をとる
#[must_use]
pub const fn ex_request(Request { spin, flags }: Request) -> ExInit {
    let both_debug = NO_DEBUG_INFO_FLAG | FORCE_DEBUG_INFO;
    if spin & REFUSED_SPIN != 0 || flags & REFUSED_FLAGS != 0 || flags & both_debug == both_debug {
        return ExInit::Invalid;
    }
    if flags & STATIC_INIT != 0 {
        return ExInit::Static;
    }
    if flags & FORCE_DEBUG_INFO != 0 {
        return ExInit::ForcedDebugInfo;
    }
    let count = if flags & DYNAMIC_SPIN != 0 || spin == 0 { DEFAULT_SPIN } else { spin };
    ExInit::Fields(count | (flags & (NO_DEBUG_INFO_FLAG | RESOURCE_TYPE)))
}

/// スレッドが待つときの SpinCount。
///
/// 回る回数を動的に決める印があり、回る回数が [`SPIN_FLOOR`] より多ければ、回る回数を
/// 一つ減らす (Windows 実測: 0x020007d0 は一度待つと 0x020007cf、2000 回待つと 0x02000064 で止まる。guest/spinzero.golden)。印の無い回る回数は変えない (guest/secmany.golden の contend.*)。
///
/// # 契約
/// - 後: 印があり回る回数が 100 より多ければ一つ減らした SpinCount、他は `spin` のまま @kani(section_wait_and_wake) @test(sake::guests secmany::the_default_host_matches_windows) @test(sake::guests spinzero::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの SpinCount の値でも呼べる (ゲストの欄を読んだ値)
#[must_use]
pub const fn contended_spin(spin: u32) -> u32 {
    if spin & DYNAMIC_SPIN != 0 && spin & SPIN_MASK > SPIN_FLOOR { spin.saturating_sub(1) } else { spin }
}

/// 欄と、互換層が数えた数。
#[derive(Clone, Copy, Debug)]
pub struct Waiting {
    /// 欄 LockCount の値。
    pub lock_count: u32,
    /// 待ったまま終わったスレッドの数。
    pub abandoned: u32,
}

/// LockCount の値の、待つスレッドの数。
#[must_use]
pub const fn waiters(lock_count: u32) -> u32 {
    (!lock_count) / 4
}

/// 前の合図を手放してよいか: 欄 LockCount の待つスレッドが、待ったまま終わったスレッド `abandoned` の他に無い
/// (初期化し直しと削除が使う。待つスレッドがあれば、Windows ではそのスレッドは誰にも起こされずに待ち続ける)。
#[must_use]
pub const fn unwaited(Waiting { lock_count, abandoned }: Waiting) -> bool {
    waiters(lock_count) <= abandoned
}

/// 回る回数の設定の前の欄と、渡した値。
#[derive(Clone, Copy, Debug)]
pub struct SpinChange {
    /// 欄の前の値。
    pub old: u32,
    /// 渡した回数。
    pub value: u32,
}

/// 回る回数の設定の答え。
#[derive(Clone, Copy, Debug)]
pub struct SpinSet {
    /// 欄に書く値。
    pub field: u32,
    /// 返す前の回数。
    pub returned: u32,
}

/// 回る回数の欄が `old` のセクションに `value` を設定した欄: 上の 8 ビット (印) は残し、下の 24 ビットを置き換える。
///
/// # 契約
/// - 後: 欄は (`old` の上の 8 ビット) | (`value` の下の 24 ビット)、返す前の回数は `old` の下の 24 ビット (guest/numaspin.golden の spin) @test(sake::guests numaspin::the_default_host_matches_windows) @kani(critical_section_set_spin)
///
/// 篩型で絞らない: 欄も値も u32 の全ての値
#[must_use]
pub const fn set_spin(SpinChange { old, value }: SpinChange) -> SpinSet {
    SpinSet { field: (old & !SPIN_MASK) | (value & SPIN_MASK), returned: old & SPIN_MASK }
}

/// 記録の置き場の番号の数。置き場の先頭の二つの語は記録をつなぐ列の頭 (LIST_ENTRY)、続いて記録が並ぶ。
pub const RECORDS: u32 = 1024;

/// 番地の幅ごとの置き場の形。
#[derive(Clone, Copy, Debug)]
pub struct Pool {
    /// 列の頭の長さ。
    pub links: u32,
    /// 記録の大きさ。
    pub record_len: u32,
}

/// 置き場と記録の番号。
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    /// 置き場のアドレス。
    pub pool: u32,
    /// 記録の番号。
    pub slot: u32,
}

/// 置き場と記録のアドレス。
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    /// 置き場のアドレス。
    pub pool: u32,
    /// 記録のアドレス。
    pub address: u32,
}

impl Pool {
    /// 置き場の大きさ (列の頭と記録を収めるページの倍数)。
    ///
    /// # 契約
    /// - 後: 全ての記録の終わりより短くない最も小さいページの倍数 @test(a_record_and_its_slot_name_each_other)
    ///
    /// 篩型で絞らない: 長さは幅ごとの定数
    #[must_use]
    pub const fn bytes(self) -> u32 {
        RECORDS.saturating_mul(self.record_len).saturating_add(self.links).div_ceil(0x1000).saturating_mul(0x1000)
    }

    /// 置き場の記録のアドレス。
    ///
    /// # 契約
    /// - 拒む: 番号が記録の数以上か、アドレスが 32 ビットに収まらなければ `None`
    /// - 後: 列の頭の後ろの `slot` 番目 @test(a_record_and_its_slot_name_each_other)
    ///
    /// 篩型で絞らない: 置き場のアドレスはゲストが決める (32 ビットの空間全体)
    #[must_use]
    pub const fn record_at(self, Slot { pool, slot }: Slot) -> Option<u32> {
        if slot >= RECORDS {
            return None;
        }
        match (pool.checked_add(self.links), slot.checked_mul(self.record_len)) {
            (Some(first), Some(offset)) => first.checked_add(offset),
            (None, _) | (_, None) => None,
        }
    }

    /// 置き場の記録のアドレスの番号。
    ///
    /// # 契約
    /// - 拒む: 最初の記録より前なら `None`
    /// - 後: [`Pool::record_at`] の逆 @test(a_record_and_its_slot_name_each_other)
    ///
    /// 篩型で絞らない: アドレスはどの値でも (前なら断る)
    #[must_use]
    pub const fn slot_of(self, Placed { pool, address }: Placed) -> Option<u32> {
        match address.checked_sub(pool) {
            Some(offset) => match offset.checked_sub(self.links) {
                Some(offset) => offset.checked_div(self.record_len),
                None => None,
            },
            None => None,
        }
    }
}

pub mod records;
pub mod shape;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
