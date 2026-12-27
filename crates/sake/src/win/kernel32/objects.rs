//! 名前つきのカーネルオブジェクトの名前空間と、そのハンドルの数。
//!
//! Windows ではイベント・セマフォ・mutex・待機可能タイマ・写像が一つの名前空間を共有する。ある種類の名前で別の種類を作ると、関数は
//! NULL を返して最後のエラーは ERROR_INVALID_HANDLE になり、別の種類の名前を開くのも同じ
//! (guest/namedmutex.golden の `kind.*`)。名前は大文字と小文字を区別する。
//!
//! 名前の表とハンドルの数はここだけが持ち、最後のハンドルが閉じると名前が消える規則もここで一度だけ書く。
//! 名前のバイトは [`ObjectName`] の中にあって外からは取り出せないので、種類ごとに名前の表を作り直すことは
//! できない。

use sake_save::Save;
use sake_ordered::BTreeMap;


use crate::win::kernel32::mutex::MutexKey;
use crate::win::state;
use crate::end::End;

/// 名前空間に入る、種類のあるカーネルオブジェクト。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum Shared {
    /// イベント (kome の合図)。
    #[save(1)]
    Event(#[save(1)] kome::ObjectId),
    /// mutex。
    #[save(2)]
    Mutex(#[save(1)] MutexKey),
    /// セマフォ (kome の合図)。
    #[save(3)]
    Semaphore(#[save(1)] kome::ObjectId),
    /// 待機可能タイマ (待つ kome の合図)。
    #[save(4)]
    Timer(#[save(1)] kome::ObjectId),
    /// 写像 (CreateFileMappingA)。
    #[save(5)]
    Section(#[save(1)] crate::win::kernel32::mapping::SectionKey),
}

/// 名前空間の名前 (UTF-16 の単位、終わりの 0 を含めない、空でない)。A 版の名前は既定の ANSI コードページで
/// UTF-16 にしてから鍵にするので、A 版と W 版の同じ名前は同じオブジェクトを指す (guest/mutexw.golden の ansi)。
/// 単位はこのモジュールの外から読めない。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub struct ObjectName {
    /// 全体の名前空間 (`Global\\`) の名前か。偽ならセッションの名前空間。
    #[save(1)]
    pub global: bool,
    /// 印を外した名前。
    #[save(2)]
    pub text: Vec<u16>,
}

/// 一つのオブジェクトの名前とハンドルの数。
#[derive(Debug, Save)]
pub struct Entry {
    /// 名前 (名前の無いオブジェクトは None)。
    #[save(1)]
    name: Option<ObjectName>,
    /// 開いているハンドルの数。
    #[save(2)]
    handles: u32,
}

/// ハンドルを閉じた結果。
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Closed {
    /// まだ他のハンドルが開いている。
    Open,
    /// 最後のハンドルだった (名前も消えた)。
    Last,
}

/// 名前空間とハンドルの数。
#[derive(Debug, Default, Save)]
pub struct Objects {
    /// オブジェクトから名前とハンドルの数へ。
    #[save(1)]
    entries: BTreeMap<Shared, Entry>,
    /// 名前からオブジェクトへ。
    #[save(2)]
    names: BTreeMap<ObjectName, Shared>,
}

impl Objects {
    /// 名前 `name` のオブジェクト。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 名前の表にあればそのオブジェクト (種類つき)、無ければ None @test(sake::guests namedmutex::the_default_host_matches_windows)
    /// - 変える: なし
    /// - 失敗: 何も変えない
    #[must_use]
    pub fn find(&self, name: &ObjectName) -> Option<Shared> {
        self.names.get(name).copied()
    }

    /// 新しいオブジェクトを最初のハンドルとともに登録する。
    ///
    /// # 契約
    /// - 前: `object` の最初のハンドルは表に入れた、`name` は名前の表に無い @caller
    /// - 拒む: `object` か `name` が既にあれば `state` の失敗
    /// - 後: ハンドルの数は 1 で、名前があれば名前から `object` を引ける @test(sake::guests namedmutex::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub fn insert(&mut self, object: Shared, name: Option<ObjectName>) -> Result<(), End> {
        if self.entries.contains_key(&object) {
            return Err(state("登録するオブジェクトが既にある"));
        }
        if let Some(name) = &name {
            if self.names.contains_key(name) {
                return Err(state("登録する名前が既にある"));
            }
            self.names.insert(name.clone(), object);
        }
        self.entries.insert(object, Entry { name, handles: 1 });
        Ok(())
    }

    /// `object` のハンドルを一つ増やしたことを数える。
    ///
    /// # 契約
    /// - 前: `object` の新しいハンドルを表に入れた @caller
    /// - 拒む: 登録が無いか、ハンドルの数が溢れれば `state` の失敗
    /// - 後: ハンドルの数が一つ増える @test(sake::guests namedmutex::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub fn opened(&mut self, object: Shared) -> Result<(), End> {
        let entry = self.entries.get_mut(&object).ok_or(state("開いたオブジェクトの登録が無い"))?;
        entry.handles = entry.handles.checked_add(1).ok_or(state("オブジェクトのハンドルの数"))?;
        Ok(())
    }

    /// ハンドルを一つ閉じたことを数え、最後なら登録と名前を消す。オブジェクトそのものは caller が放す。
    ///
    /// # 契約
    /// - 前: `object` のハンドルは表から外した @caller
    /// - 拒む: 登録が無いか、数が 0 なら `state` の失敗
    /// - 後: ハンドルの数が一つ減る。0 になれば登録と名前が無くなって `Last`、他は `Open` @test(sake::guests namedmutex::the_default_host_matches_windows) @test(sake::guests mutex::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub(in crate::win) fn closed(&mut self, object: Shared) -> Result<Closed, End> {
        let entry = self.entries.get_mut(&object).ok_or(state("閉じるオブジェクトの登録が無い"))?;
        let handles = entry.handles.checked_sub(1).ok_or(state("オブジェクトのハンドルの数"))?;
        if handles != 0 {
            entry.handles = handles;
            return Ok(Closed::Open);
        }
        if let Some(Entry { name: Some(name), .. }) = self.entries.remove(&object) {
            self.names.remove(&name);
        }
        Ok(Closed::Last)
    }
}

