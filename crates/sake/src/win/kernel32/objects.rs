//! 名前つきのカーネルオブジェクトの名前空間と、イベントと mutex のハンドルの数。
//!
//! Windows ではイベントと mutex が一つの名前空間を共有する。ある種類の名前で別の種類を作ると、関数は
//! NULL を返して最後のエラーは ERROR_INVALID_HANDLE になり、別の種類の名前を開くのも同じ
//! (guest/namedmutex.golden の `kind.*`)。名前は大文字と小文字を区別する。
//!
//! 名前の表とハンドルの数はここだけが持ち、最後のハンドルが閉じると名前が消える規則もここで一度だけ書く。
//! 名前のバイトは [`ObjectName`] の中にあって外からは取り出せないので、種類ごとに名前の表を作り直すことは
//! できない (規則 kernel-names も見る)。

use crate::win::cases::Kernel32Case;
use std::collections::BTreeMap;

use crate::win::abi::{self, Guest};

use crate::win::api::unsupported;
use crate::win::kernel32::mutex::MutexKey;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::codepage::wide;
use crate::win::kernel32::path::MAX_PATH_CHARS;
use crate::win::state;
use crate::end::End;
use crate::guest::Va;

/// 名前空間に入る、種類のあるカーネルオブジェクト。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::win) enum Shared {
    /// イベント (kome の合図)。
    Event(kome::ObjectId),
    /// mutex。
    Mutex(MutexKey),
    /// セマフォ (kome の合図)。
    Semaphore(kome::ObjectId),
    /// 写像 (CreateFileMappingA)。
    Section(crate::win::kernel32::mapping::SectionKey),
}

/// 名前空間の名前 (UTF-16 の単位、終わりの 0 を含めない、空でない)。A 版の名前は既定の ANSI コードページで
/// UTF-16 にしてから鍵にするので、A 版と W 版の同じ名前は同じオブジェクトを指す (guest/mutexw.golden の ansi)。
/// 単位はこのモジュールの外から読めない。
#[derive(Debug)]
pub(in crate::win) struct ObjectName(Vec<u16>);

/// 名前の引数。
#[derive(Debug)]
pub(in crate::win) enum Name {
    /// NULL。
    Null,
    /// 空の文字列。
    Empty,
    /// 名前。
    Text(ObjectName),
    /// 無いディレクトリの下の名前 (`sake\x` など、[`missing_directory`])。
    MissingDirectory,
}

impl Name {
    /// NULL と空の名前を名前の無いものとして、名前を返す。
    ///
    /// # 契約
    /// - 拒む: 無いディレクトリの下の名前は `api` の `Unsupported` (CreateEvent の他は測っていない)
    /// - 後: `Text` ならその名前、NULL と空の名前は None
    /// - 変える: なし
    /// - 失敗: 何も変えない
    pub(in crate::win) fn given(self, api: &'static str) -> Result<Option<ObjectName>, End> {
        match self {
            Name::Null | Name::Empty => Ok(None),
            Name::Text(name) => Ok(Some(name)),
            Name::MissingDirectory => Err(unsupported(api, Kernel32Case::NameWithBackslash)),
        }
    }
}

/// `api` の ANSI の名前の引数 `name` を読み、既定の ANSI コードページで UTF-16 にする。
///
/// # 契約
/// - 拒む: 読めない名前、MAX_PATH を超える名前、既定の ANSI コードページで UTF-16 にできない名前、[`namespaced`] の拒む名前は `api` の `Unsupported`。kome の失敗は `End`
/// - 後: NULL・空・名前 (名前空間の印は [`namespaced`] の鍵にする) @test(sake::guests namedmutex::the_default_host_matches_windows) @test(sake::guests trialmisc::the_default_host_matches_windows) @test(sake::guests mutexw::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<Name, End>)]
pub(in crate::win) fn read_name(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32) -> Result<Name, End> {
    if name == 0 {
        return Ok(Name::Null);
    }
    let code_page = ctx.core().code_page;
    let text = abi::read_name(ctx.process(), ctx.env(), Va::new(name), MAX_PATH_CHARS, unsupported(api, Kernel32Case::NameOverMaxPath)).or_unsupported(api, Kernel32Case::UnreadableName)?;
    let units = wide(&text, code_page).ok_or(unsupported(api, Kernel32Case::UndecodableObjectName))?;
    named(api, units)
}

/// `api` の UTF-16 の名前の引数 `name` を読む。
///
/// # 契約
/// - 拒む: 読めない名前、MAX_PATH を超える名前、[`namespaced`] の拒む名前は `api` の `Unsupported`。kome の失敗は `End`
/// - 後: NULL・空・名前 (名前空間の印は [`namespaced`] の鍵にする) @test(sake::guests mutexw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<Name, End>)]
pub(in crate::win) fn read_name_wide(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32) -> Result<Name, End> {
    if name == 0 {
        return Ok(Name::Null);
    }
    let units = abi::read_wide(ctx.process(), ctx.env(), Va::new(name), MAX_PATH_CHARS.saturating_add(1)).or_unsupported(api, Kernel32Case::UnreadableName)?;
    named(api, units.ok_or(unsupported(api, Kernel32Case::NameOverMaxPath))?.into_units())
}

/// UTF-16 の名前 `units` の引数の種類。
///
/// # 契約
/// - 拒む: [`namespaced`] の拒む名前は `api` の `Unsupported`
/// - 後: 空なら `Empty`、[`missing_directory`] なら `MissingDirectory`、他は [`namespaced`] の鍵の `Text` @test(sake::guests namedmutex::the_default_host_matches_windows) @test(sake::guests syncw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 単位はゲストの値で、u16 の全ての値をとる
#[flux_rs::sig(fn(&str, Vec<u16>) -> Result<Name, End>)]
fn named(api: &'static str, units: Vec<u16>) -> Result<Name, End> {
    Ok(match units.as_slice() {
        [] => Name::Empty,
        name if missing_directory(name) => Name::MissingDirectory,
        _ => Name::Text(ObjectName(namespaced(api, units)?)),
    })
}

/// 名前空間の中の決まったディレクトリの名前 (`Local`・`Global`・`Session`) の長さ。これより短い名前と違う長さの名前は決まった名前でない。
const DIRECTORY_LENGTHS: [usize; 3] = [5, 6, 7];

/// 名前 `text` が、無いと分かるディレクトリの下の名前か。印 (`Local\` など、大文字と小文字の違うものも) と同じ長さの部分は、
/// 決まった名前でないかを確かめないので偽にする。
///
/// # 契約
/// - 後: 一つだけのバックスラッシュの前後が空でなく、前の長さが決まった名前の長さでなければ真 (guest/syncw.golden の event.slash) @test(sake::guests syncw::the_default_host_matches_windows) @kani(object_name_directories)
///
/// 篩型で絞らない: 名前はゲストの単位で、u16 の全ての値をとる
#[flux_rs::sig(fn(&[u16]) -> bool)]
fn missing_directory(text: &[u16]) -> bool {
    let Some(at) = text.iter().position(|&unit| unit == BACKSLASH) else { return false };
    let after = text.get(at.saturating_add(1)..).unwrap_or_default();
    at != 0 && !after.is_empty() && !after.contains(&BACKSLASH) && !DIRECTORY_LENGTHS.contains(&at)
}

/// セッションの名前空間の印 (名前の無い印と同じ所、UTF-16 の単位)。
const LOCAL: &[u16] = &[0x4C, 0x6F, 0x63, 0x61, 0x6C, 0x5C];
/// 全体の名前空間の印 (UTF-16 の単位)。
const GLOBAL: &[u16] = &[0x47, 0x6C, 0x6F, 0x62, 0x61, 0x6C, 0x5C];
/// バックスラッシュの UTF-16 の単位。
const BACKSLASH: u16 = 0x5C;

/// 名前の表の鍵。`Local\` の名前は印の無い名前と同じオブジェクトを指し、`Global\` の名前は別の (全体の)
/// 名前空間のオブジェクトを指す (guest/trialmisc.golden の mutex.*)。全体の名前は印を付けたまま鍵にする
/// (印の無い名前はバックスラッシュを含まないので重ならない)。
///
/// # 契約
/// - 拒む: [`dropped_prefix`] が None なら `api` の `Unsupported`
/// - 後: 名前から [`dropped_prefix`] の単位を外した鍵 @test(sake::guests trialmisc::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はゲストの単位で、u16 の全ての値をとる
#[flux_rs::sig(fn(&str, Vec<u16>) -> Result<Vec<u16>, End>)]
fn namespaced(api: &'static str, mut text: Vec<u16>) -> Result<Vec<u16>, End> {
    let Some(dropped) = dropped_prefix(&text) else { return Err(unsupported(api, Kernel32Case::NameWithBackslash)) };
    text.drain(..dropped);
    Ok(text)
}

/// 名前の鍵にするとき先頭から外す単位の数。
///
/// # 契約
/// - 拒む: `Local\`・`Global\` 以外のバックスラッシュ (他の名前空間)、印の後のバックスラッシュは None
/// - 後: `Local\` で始まれば 6、他 (`Global\` で始まるか、バックスラッシュの無い名前) は 0 @kani(object_name_namespaces)
///
/// 篩型で絞らない: 名前はゲストの単位で、u16 の全ての値をとる
#[flux_rs::sig(fn(&[u16]) -> Option<usize>)]
fn dropped_prefix(text: &[u16]) -> Option<usize> {
    let (dropped, rest) = if let Some(rest) = text.strip_prefix(LOCAL) {
        (LOCAL.len(), rest)
    } else if let Some(rest) = text.strip_prefix(GLOBAL) {
        (0, rest)
    } else {
        (0, text)
    };
    if rest.contains(&BACKSLASH) { None } else { Some(dropped) }
}

/// 一つのオブジェクトの名前とハンドルの数。
#[derive(Debug)]
struct Entry {
    /// 名前 (名前の無いオブジェクトは None)。
    name: Option<Vec<u16>>,
    /// 開いているハンドルの数。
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

/// プロセスのイベントと mutex の名前空間とハンドルの数。
#[derive(Debug, Default)]
pub(in crate::win) struct Objects {
    /// オブジェクトから名前とハンドルの数へ。
    entries: BTreeMap<Shared, Entry>,
    /// 名前からオブジェクトへ。
    names: BTreeMap<Vec<u16>, Shared>,
}

impl Objects {
    /// 名前 `name` のオブジェクト。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 名前の表にあればそのオブジェクト (種類つき)、無ければ None @test(sake::guests namedmutex::the_default_host_matches_windows)
    /// - 変える: なし
    /// - 失敗: 何も変えない
    pub(in crate::win) fn find(&self, name: &ObjectName) -> Option<Shared> {
        self.names.get(&name.0).copied()
    }

    /// 新しいオブジェクトを最初のハンドルとともに登録する。
    ///
    /// # 契約
    /// - 前: `object` の最初のハンドルは表に入れた、`name` は名前の表に無い @caller
    /// - 拒む: `object` か `name` が既にあれば `state` の失敗
    /// - 後: ハンドルの数は 1 で、名前があれば名前から `object` を引ける @test(sake::guests namedmutex::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub(in crate::win) fn insert(&mut self, object: Shared, name: Option<ObjectName>) -> Result<(), End> {
        if self.entries.contains_key(&object) {
            return Err(state("登録するオブジェクトが既にある"));
        }
        let name = name.map(|ObjectName(name)| name);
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
    pub(in crate::win) fn opened(&mut self, object: Shared) -> Result<(), End> {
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

#[cfg(kani)]
mod proofs;
