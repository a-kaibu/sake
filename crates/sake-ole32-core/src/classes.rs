//! プロセスの中で登録されたクラスのオブジェクトの表 (`CoRegisterClassObject`)。
//!
//! 全て Windows 実機 (guest/cocls.golden) で測った。
//! - 登録できる文脈は 0・1・4・5・8・0x10・0x11 で、2・3・0x100・0x80000001 は E_INVALIDARG。旗は 0 から 6 で、8・0x20・0x100 は
//!   E_INVALIDARG、0x10 (REGCLS_AGILE) は IAgileObject と IMarshal を尋ねてから E_INVALIDARG。
//! - 進程内の要求に見えるのは、止まっていない (REGCLS_SUSPENDED でない) 登録のうち、文脈が CLSCTX_INPROC_SERVER を含むか、旗が
//!   REGCLS_MULTIPLEUSE を含むもの。一度きりの登録 (REGCLS_SINGLEUSE) は、最初に取り出したときに (QueryInterface が断っても) 使い切る。
//! - 同じクラスは、新しい登録から見つかる。取り消すと古い登録が戻る。CoUninitialize は残る登録を新しいものから取り消す。

use sake_save::Save;
use sake_ordered::{BTreeMap, BTreeSet};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 16 バイトのクラスの識別子。
pub type Clsid = [u8; 16];

/// CLSCTX_INPROC_SERVER。
const INPROC: u32 = 1;
/// CLSCTX_LOCAL_SERVER。
const LOCAL: u32 = 4;
/// REGCLS_MULTIPLEUSE。
const MULTIPLE_USE: u32 = 1;
/// REGCLS_MULTI_SEPARATE。
const MULTI_SEPARATE: u32 = 2;
/// REGCLS_SUSPENDED。
const SUSPENDED: u32 = 4;
/// REGCLS_AGILE。
const AGILE: u32 = 0x10;

/// 登録の文脈と旗への、登録する前の答え。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    /// 登録する。
    Accept,
    /// E_INVALIDARG。
    Refuse,
    /// REGCLS_AGILE: オブジェクトに IAgileObject と IMarshal を尋ねてから答える。
    Agile,
    /// 測っていない値。
    Unmeasured,
}

/// 文脈 `context` と旗 `flags` の登録への答え。
///
/// # 契約
/// - 後: 測った断る値があれば `Refuse`、次に測った通る値の組は `Accept`、通る文脈の 0x10 の旗は `Agile`、他は `Unmeasured` @kani(class_check) @test(the_checks_follow_windows)
///
/// 篩型で絞らない: ゲストの引数はどの値でも (表を引くだけ)
#[must_use]
pub const fn check(context: u32, flags: u32) -> Check {
    let context_valid = matches!(context, 0 | 1 | 4 | 5 | 8 | 0x10 | 0x11);
    if matches!(context, 2 | 3 | 0x100 | 0x8000_0001) || matches!(flags, 8 | 0x20 | 0x100) {
        Check::Refuse
    } else if !context_valid {
        Check::Unmeasured
    } else if flags <= SUSPENDED | MULTI_SEPARATE {
        Check::Accept
    } else if flags == AGILE {
        Check::Agile
    } else {
        Check::Unmeasured
    }
}

/// 一つの登録。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
struct Entry {
    /// クラス。
    #[save(1)]
    class: Clsid,
    /// ゲストのクラスのオブジェクト。
    #[save(2)]
    object: u32,
    /// 進程内の要求に見える。
    #[save(3)]
    inproc: bool,
    /// ほかのプロセスへの登録 (CLSCTX_LOCAL_SERVER) を含む。
    #[save(4)]
    local: bool,
    /// 一度きりの登録。
    #[save(5)]
    single: bool,
}

impl Entry {
    /// クラス `class` のオブジェクト `object` を、通る文脈と旗で登録したもの。
    ///
    /// # 契約
    /// - 後: 見え方は冒頭の規則 @kani(class_entry) @test(the_table_agrees_with_a_list)
    ///
    /// 篩型で絞らない: 文脈と旗はどの値でも (ビットを読むだけ)
    const fn new(class: Clsid, object: u32, context: u32, flags: u32) -> Entry {
        let shown = flags & SUSPENDED == 0 && (context & INPROC != 0 || flags & MULTIPLE_USE != 0);
        Entry { class, object, inproc: shown, local: context & LOCAL != 0, single: flags & (MULTIPLE_USE | MULTI_SEPARATE) == 0 }
    }
}

/// 登録の表。
#[derive(Debug, Default, Save)]
pub struct Table {
    /// クッキーごとの登録。クッキーは増えるだけなので、大きいものほど新しい。
    #[save(1)]
    live: BTreeMap<u32, Entry>,
    /// 最後に渡したクッキー。
    #[save(2)]
    issued: u32,
    /// このプロセスが登録したことのあるクラス。
    #[save(3)]
    known: BTreeSet<Clsid>,
}

impl Table {
    /// クラス `class` のオブジェクト `object` を登録し、クッキーを返す。
    ///
    /// # 契約
    /// - 拒む: クッキーが尽きれば `None`
    /// - 後: 0 でない、まだ渡していないクッキー @test(the_table_agrees_with_a_list)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地・文脈・旗はどの値でも (覚えるだけ)
    pub fn register(&mut self, class: Clsid, object: u32, context: u32, flags: u32) -> Option<u32> {
        let cookie = self.issued.checked_add(1)?;
        self.issued = cookie;
        self.live.insert(cookie, Entry::new(class, object, context, flags));
        self.known.insert(class);
        Some(cookie)
    }

    /// 進程内の要求に見える、クラス `class` の一番新しい登録のオブジェクト。一度きりの登録はここで使い切る。
    ///
    /// # 契約
    /// - 拒む: 見える登録が無ければ `None`
    /// - 後: 一番新しい見える登録のオブジェクト。一度きりなら次は見えない @test(the_table_agrees_with_a_list)
    /// - 変える: self
    ///
    /// 篩型で絞らない: クラスはどのバイト列でも
    pub fn take(&mut self, class: &Clsid) -> Option<u32> {
        let entry = self.live.values_mut().rev().find(|entry| entry.inproc && entry.class == *class)?;
        entry.inproc = !entry.single;
        Some(entry.object)
    }

    /// クッキー `cookie` の登録を取り消し、そのオブジェクトを返す。
    ///
    /// # 契約
    /// - 拒む: 無いクッキーは `None`
    /// - 後: 登録は無い @test(the_table_agrees_with_a_list)
    /// - 変える: self
    ///
    /// 篩型で絞らない: クッキーはどの値でも
    pub fn revoke(&mut self, cookie: u32) -> Option<u32> {
        self.live.remove(&cookie).map(|entry| entry.object)
    }

    /// 残る登録を全て取り消し、そのオブジェクトを取り消す順 (新しいものから) で返す。
    ///
    /// # 契約
    /// - 後: 表に登録は無い。クラスを登録したことは覚えたまま @test(the_table_agrees_with_a_list)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも
    pub fn drain(&mut self) -> Vec<u32> {
        core::mem::take(&mut self.live).into_values().rev().map(|entry| entry.object).collect()
    }

    /// 登録が無いか。
    ///
    /// # 契約
    /// - 後: 取り消していない登録が無ければ真 @test(the_table_agrees_with_a_list)
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.live.is_empty()
    }

    /// クラス `class` に、ほかのプロセスへの登録があるか。
    ///
    /// # 契約
    /// - 後: CLSCTX_LOCAL_SERVER を含む取り消していない登録があれば真 @test(the_table_agrees_with_a_list)
    #[must_use]
    pub fn serves_locally(&self, class: &Clsid) -> bool {
        self.live.values().any(|entry| entry.local && entry.class == *class)
    }

    /// このプロセスがクラス `class` を登録したことがあるか。
    ///
    /// # 契約
    /// - 後: 一度でも登録していれば真 @test(the_table_agrees_with_a_list)
    #[must_use]
    pub fn knows(&self, class: &Clsid) -> bool {
        self.known.contains(class)
    }
}
