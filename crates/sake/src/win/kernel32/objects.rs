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
use crate::win::kernel32::path::MAX_PATH_CHARS;
use crate::win::{Env, state};
use crate::end::End;
use crate::guest::Va;

/// 名前空間に入る、種類のあるカーネルオブジェクト。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::win) enum Shared {
    /// イベント (kome の合図)。
    Event(kome::ObjectId),
    /// mutex。
    Mutex(MutexKey),
}

/// 名前空間の名前 (終わりの 0 を含めない、空でない)。バイトはこのモジュールの外から読めない。
#[derive(Debug)]
pub(in crate::win) struct ObjectName(Vec<u8>);

/// 名前の引数。
#[derive(Debug)]
pub(in crate::win) enum Name {
    /// NULL。
    Null,
    /// 空の文字列。
    Empty,
    /// 名前。
    Text(ObjectName),
}

impl Name {
    /// NULL と空の名前を名前の無いものとして、名前を返す。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: `Text` ならその名前、他は None
    /// - 変える: なし
    /// - 失敗: 何も変えない
    pub(in crate::win) fn given(self) -> Option<ObjectName> {
        match self {
            Name::Null | Name::Empty => None,
            Name::Text(name) => Some(name),
        }
    }
}

/// `api` の名前の引数 `name` を読む。
///
/// # 契約
/// - 拒む: 読めない名前、MAX_PATH を超える名前、[`namespaced`] の拒む名前は `api` の `Unsupported`。kome の失敗は `End`
/// - 後: NULL・空・名前 (名前空間の印は [`namespaced`] の鍵にする) @test(sake::guests namedmutex::the_default_host_matches_windows) @test(sake::guests trialmisc::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(kome::ProcessId, &mut Env, &str, u32) -> Result<Name, End>)]
pub(in crate::win) fn read_name(process: kome::ProcessId, env: &mut Env<'_>, api: &'static str, name: u32) -> Result<Name, End> {
    if name == 0 {
        return Ok(Name::Null);
    }
    let text = abi::read_name(process, env, Va::new(name), MAX_PATH_CHARS, unsupported(api, Kernel32Case::NameOverMaxPath)).or_unsupported(api, Kernel32Case::UnreadableName)?;
    Ok(if text.is_empty() { Name::Empty } else { Name::Text(ObjectName(namespaced(api, text)?)) })
}

/// セッションの名前空間の印 (名前の無い印と同じ所)。
const LOCAL: &[u8] = b"Local\\";
///全体の名前空間の印。
const GLOBAL: &[u8] = b"Global\\";

/// 名前の表の鍵。`Local\` の名前は印の無い名前と同じオブジェクトを指し、`Global\` の名前は別の (全体の)
/// 名前空間のオブジェクトを指す (guest/trialmisc.golden の mutex.*)。全体の名前は印を付けたまま鍵にする
/// (印の無い名前はバックスラッシュを含まないので重ならない)。
///
/// # 契約
/// - 拒む: [`dropped_prefix`] が None なら `api` の `Unsupported`
/// - 後: 名前から [`dropped_prefix`] のバイトを外した鍵 @test(sake::guests trialmisc::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はゲストのバイトで、u8 の全ての値をとる
#[flux_rs::sig(fn(&str, Vec<u8>) -> Result<Vec<u8>, End>)]
fn namespaced(api: &'static str, mut text: Vec<u8>) -> Result<Vec<u8>, End> {
    let Some(dropped) = dropped_prefix(&text) else { return Err(unsupported(api, Kernel32Case::NameWithBackslash)) };
    text.drain(..dropped);
    Ok(text)
}

/// 名前の鍵にするとき先頭から外すバイトの数。
///
/// # 契約
/// - 拒む: `Local\`・`Global\` 以外のバックスラッシュ (他の名前空間)、印の後のバックスラッシュは None
/// - 後: `Local\` で始まれば 6、他 (`Global\` で始まるか、バックスラッシュの無い名前) は 0 @kani(object_name_namespaces)
///
/// 篩型で絞らない: 名前はゲストのバイトで、u8 の全ての値をとる
#[flux_rs::sig(fn(&[u8]) -> Option<usize>)]
fn dropped_prefix(text: &[u8]) -> Option<usize> {
    let (dropped, rest) = if let Some(rest) = text.strip_prefix(LOCAL) {
        (LOCAL.len(), rest)
    } else if let Some(rest) = text.strip_prefix(GLOBAL) {
        (0, rest)
    } else {
        (0, text)
    };
    if rest.contains(&b'\\') { None } else { Some(dropped) }
}

/// 一つのオブジェクトの名前とハンドルの数。
#[derive(Debug)]
struct Entry {
    /// 名前 (名前の無いオブジェクトは None)。
    name: Option<Vec<u8>>,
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
    names: BTreeMap<Vec<u8>, Shared>,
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
