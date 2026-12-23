//! 名前つきのカーネルオブジェクトの名前空間と、そのハンドルの数。
//!
//! Windows ではイベント・セマフォ・mutex・待機可能タイマ・写像が一つの名前空間を共有する。ある種類の名前で別の種類を作ると、関数は
//! NULL を返して最後のエラーは ERROR_INVALID_HANDLE になり、別の種類の名前を開くのも同じ
//! (guest/namedmutex.golden の `kind.*`)。名前は大文字と小文字を区別する。
//!
//! 名前の表とハンドルの数はここだけが持ち、最後のハンドルが閉じると名前が消える規則もここで一度だけ書く。
//! 名前のバイトは [`ObjectName`] の中にあって外からは取り出せないので、種類ごとに名前の表を作り直すことは
//! できない。

use crate::win::cases::Kernel32Case;
use std::collections::BTreeMap;

use crate::win::abi::{self, Guest};

use crate::win::api::unsupported;
use crate::win::kernel32::mutex::MutexKey;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::codepage::wide;
use crate::win::kernel32::folders::Chars;
use crate::win::error::WinError;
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
    /// 待機可能タイマ (待つ kome の合図)。
    Timer(kome::ObjectId),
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
    /// 作ることも開くこともできない名前と、その最後のエラー ([`place`])。
    Refused(WinError),
}

impl Name {
    /// 作るオブジェクトの名前 (NULL と空の名前は、名前の無いもの)。
    ///
    /// # 契約
    /// - 拒む: 作れない名前は、その最後のエラー
    /// - 後: `Text` ならその名前、NULL と空の名前は None @test(sake::guests syncex::the_default_host_matches_windows)
    pub(in crate::win) fn into_creation(self) -> Result<Option<ObjectName>, WinError> {
        match self {
            Name::Null | Name::Empty => Ok(None),
            Name::Text(name) => Ok(Some(name)),
            Name::Refused(error) => Err(error),
        }
    }

    /// 開くオブジェクトの名前。
    ///
    /// # 契約
    /// - 拒む: NULL は ERROR_INVALID_PARAMETER、空の名前は ERROR_INVALID_HANDLE、作れない名前はその最後のエラー
    /// - 後: `Text` ならその名前 @test(sake::guests syncex::the_default_host_matches_windows)
    pub(in crate::win) fn into_opening(self) -> Result<ObjectName, WinError> {
        match self {
            Name::Null => Err(WinError::INVALID_PARAMETER),
            Name::Empty => Err(WinError::INVALID_HANDLE),
            Name::Text(name) => Ok(name),
            Name::Refused(error) => Err(error),
        }
    }
}

/// `chars` の文字の名前の引数 `name` を読む。
///
/// # 契約
/// - 拒む: [`read_name`] と [`read_name_wide`] の拒むもの
/// - 後: 文字の種類の読み方の答え @test(sake::guests syncex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, (u32, Chars)) -> Result<Name, End>)]
pub(super) fn read(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, (name, chars): (u32, Chars)) -> Result<Name, End> {
    match chars {
        Chars::Ansi => read_name(ctx, api, name),
        Chars::Wide => read_name_wide(ctx, api, name),
    }
}

/// `api` の ANSI の名前の引数 `name` を読み、既定の ANSI コードページで UTF-16 にする。
///
/// # 契約
/// - 拒む: 読めない名前、既定の ANSI コードページで UTF-16 にできない名前は `api` の `Unsupported`。kome の失敗は `End`
/// - 後: NULL・空・名前 ([`named`])。UTF-16 で [`ANSI_MOST`] 単位を超える名前は ERROR_FILENAME_EXCED_RANGE の `Refused` @test(sake::guests namedmutex::the_default_host_matches_windows) @test(sake::guests trialmisc::the_default_host_matches_windows) @test(sake::guests mutexw::the_default_host_matches_windows)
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
    let text = abi::read_name(ctx.process(), ctx.env(), Va::new(name), WIDE_MOST, unsupported(api, Kernel32Case::ObjectNameTooLong)).or_unsupported(api, Kernel32Case::UnreadableName)?;
    let units = wide(&text, code_page).ok_or(unsupported(api, Kernel32Case::UndecodableObjectName))?;
    if units.len() > ANSI_MOST { Ok(Name::Refused(WinError::FILENAME_EXCED_RANGE)) } else { Ok(named(units)) }
}

/// `api` の UTF-16 の名前の引数 `name` を読む。
///
/// # 契約
/// - 拒む: 読めない名前か、UNICODE_STRING に入らない (32767 単位以上の) 名前は `api` の `Unsupported`。kome の失敗は `End`
/// - 後: NULL・空・名前 ([`named`]) @test(sake::guests mutexw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<Name, End>)]
pub(in crate::win) fn read_name_wide(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32) -> Result<Name, End> {
    if name == 0 {
        return Ok(Name::Null);
    }
    let units = abi::read_wide(ctx.process(), ctx.env(), Va::new(name), WIDE_MOST.saturating_add(1)).or_unsupported(api, Kernel32Case::UnreadableName)?;
    Ok(named(units.ok_or(unsupported(api, Kernel32Case::ObjectNameTooLong))?.into_units()))
}

/// A 版の名前の UTF-16 の単位の数の上限 (スレッドの変換の置き場の大きさ、guest/syncex.golden の ansi long)。
const ANSI_MOST: usize = 260;
/// W 版の名前の単位の数の上限 (UNICODE_STRING の大きさ)。
const WIDE_MOST: usize = 32766;

/// UTF-16 の名前 `units` の引数の種類。
///
/// # 契約
/// - 後: 空なら `Empty`、[`place`] の拒む名前は `Refused`、他は `Local\` を外した鍵の `Text` (`Local\` の名前は印の無い名前と同じオブジェクトを指し、`Global\` の名前は印を付けたまま別の鍵になる) @test(sake::guests namedmutex::the_default_host_matches_windows) @test(sake::guests syncex::the_default_host_matches_windows) @test(sake::guests trialmisc::the_default_host_matches_windows)
///
/// 篩型で絞らない: 単位はゲストの値で、u16 の全ての値をとる
#[flux_rs::sig(fn(Vec<u16>) -> Name)]
fn named(mut units: Vec<u16>) -> Name {
    if units.is_empty() {
        return Name::Empty;
    }
    match place(&units) {
        Ok(dropped) => {
            units.drain(..dropped);
            Name::Text(ObjectName(units))
        }
        Err(error) => Name::Refused(error),
    }
}

/// セッションの名前空間の印 (名前の無い印と同じ所、UTF-16 の単位)。
const LOCAL: &[u16] = &[0x4C, 0x6F, 0x63, 0x61, 0x6C, 0x5C];
/// 全体の名前空間の印 (UTF-16 の単位)。
const GLOBAL: &[u16] = &[0x47, 0x6C, 0x6F, 0x62, 0x61, 0x6C, 0x5C];
/// バックスラッシュの UTF-16 の単位。
const BACKSLASH: u16 = 0x5C;

/// 名前 `text` を名前空間の鍵にするとき先頭から外す単位の数。印 (大文字と小文字を区別する) の他のバックスラッシュは、無いディレクトリを
/// 指す (guest/syncex.golden の name)。
///
/// # 契約
/// - 拒む: バックスラッシュで始まる名前は ERROR_BAD_PATHNAME、`Local\` か `Global\` だけの名前は ERROR_INVALID_NAME、印の後か印の無い名前の他のバックスラッシュは ERROR_PATH_NOT_FOUND
/// - 後: `Local\` で始まれば 6、他 (`Global\` で始まるか、バックスラッシュの無い名前) は 0 @kani(object_name_namespaces) @kani(object_name_directories) @test(sake::guests syncex::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はゲストの単位で、u16 の全ての値をとる
#[flux_rs::sig(fn(&[u16]) -> Result<usize, WinError>)]
fn place(text: &[u16]) -> Result<usize, WinError> {
    if text.first() == Some(&BACKSLASH) {
        return Err(WinError::BAD_PATHNAME);
    }
    let (dropped, marked, rest) = if let Some(rest) = text.strip_prefix(LOCAL) {
        (LOCAL.len(), true, rest)
    } else if let Some(rest) = text.strip_prefix(GLOBAL) {
        (0, true, rest)
    } else {
        (0, false, text)
    };
    if marked && rest.is_empty() {
        return Err(WinError::INVALID_NAME);
    }
    if rest.contains(&BACKSLASH) { Err(WinError::PATH_NOT_FOUND) } else { Ok(dropped) }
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

/// 名前空間とハンドルの数。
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
