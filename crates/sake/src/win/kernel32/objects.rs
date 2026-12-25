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
use crate::win::cases::Kernel32Case;
use std::collections::BTreeMap;

use crate::win::abi::{self, Guest};

use crate::win::api::unsupported;
use crate::win::kernel32::mutex::MutexKey;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::codepage::wide;
use crate::win::args::{Ansi, TextIn, Wide};
use crate::win::error::WinError;
use crate::win::state;
use crate::end::End;
use crate::guest::Va;

/// 名前空間に入る、種類のあるカーネルオブジェクト。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub(in crate::win) enum Shared {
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
pub(in crate::win) struct ObjectName {
    /// 全体の名前空間 (`Global\\`) の名前か。偽ならセッションの名前空間。
    #[save(1)]
    global: bool,
    /// 印を外した名前。
    #[save(2)]
    text: Vec<u16>,
}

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
    /// 名前を渡したか (作れない名前も含む。NULL と空の名前は渡していない)。
    ///
    /// # 契約
    /// - 後: NULL と空の名前だけが偽 @test(sake::guests syncex::the_default_host_matches_windows)
    pub(super) const fn given(&self) -> bool {
        match self {
            Name::Null | Name::Empty => false,
            Name::Text(_) | Name::Refused(_) => true,
        }
    }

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

/// 名前の引数の番地と、その文字の種類。A 版の番地を W 版の文字として読むことはできない。
#[derive(Clone, Copy, Debug)]
pub(super) enum NameIn {
    /// 既定の ANSI コードページの文字列。
    Ansi(TextIn<Ansi>),
    /// UTF-16 の文字列。
    Wide(TextIn<Wide>),
}

impl From<TextIn<Ansi>> for NameIn {
    fn from(name: TextIn<Ansi>) -> Self {
        NameIn::Ansi(name)
    }
}

impl From<TextIn<Wide>> for NameIn {
    fn from(name: TextIn<Wide>) -> Self {
        NameIn::Wide(name)
    }
}

/// 名前の引数 `name` を読む。
///
/// # 契約
/// - 拒む: [`read_name`] と [`read_name_wide`] の拒むもの
/// - 後: 文字の種類の読み方の答え @test(sake::guests syncex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, NameIn) -> Result<Name, End>)]
pub(super) fn read(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: NameIn) -> Result<Name, End> {
    match name {
        NameIn::Ansi(name) => read_name(ctx, api, name.va().get()),
        NameIn::Wide(name) => read_name_wide(ctx, api, name.va().get()),
    }
}

/// `api` の ANSI の名前の引数 `name` を読み、既定の ANSI コードページで UTF-16 にする。
///
/// # 契約
/// - 拒む: 読めない名前、[`WIDE_MOST`] 単位を超える名前、既定の ANSI コードページで UTF-16 にできない名前は `api` の `Unsupported`。kome の失敗は `End`
/// - 後: NULL・空・名前 ([`named`]) @test(sake::guests namedmutex::the_default_host_matches_windows) @test(sake::guests trialmisc::the_default_host_matches_windows) @test(sake::guests mutexw::the_default_host_matches_windows)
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
    Ok(named(units))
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

/// 名前の単位の数の上限 (UNICODE_STRING の大きさ)。
const WIDE_MOST: usize = 32766;

/// UTF-16 の名前 `units` の引数の種類。
///
/// # 契約
/// - 後: 空なら `Empty`、[`place`] の拒む名前は `Refused`、他は印を外した名前と、全体の名前空間かどうかの `Text` (`Local\` の名前は印の無い名前と同じオブジェクトを指し、`Global\` の名前は別のものを指す) @test(sake::guests namedmutex::the_default_host_matches_windows) @test(sake::guests syncex::the_default_host_matches_windows) @test(sake::guests trialmisc::the_default_host_matches_windows)
///
/// 篩型で絞らない: 単位はゲストの値で、u16 の全ての値をとる
fn named(mut units: Vec<u16>) -> Name {
    if units.is_empty() {
        return Name::Empty;
    }
    match place(&units) {
        Ok(Place { global, dropped }) => {
            units.drain(..dropped);
            Name::Text(ObjectName { global, text: units })
        }
        Err(error) => Name::Refused(error),
    }
}

/// セッションの名前空間の印 (名前の無い印と同じ所、UTF-16 の単位)。
const LOCAL: [u16; 6] = [0x4C, 0x6F, 0x63, 0x61, 0x6C, 0x5C];
/// 全体の名前空間の印 (UTF-16 の単位)。
const GLOBAL: [u16; 7] = [0x47, 0x6C, 0x6F, 0x62, 0x61, 0x6C, 0x5C];
/// バックスラッシュの UTF-16 の単位。
const BACKSLASH: u16 = 0x5C;

/// 印で始まる名前 `text` の、印の後。
///
/// # 契約
/// - 拒む: 印で始まらなければ None
/// - 後: `Local\` か `Global\` で始まれば、それを外した残り @kani(object_name_namespaces) @kani(object_name_marks_nest)
///
/// 篩型で絞らない: 名前はゲストの単位で、u16 の全ての値をとる
fn below(text: &[u16]) -> Option<&[u16]> {
    // 並びの長さの決まった比べ方にして、証明が比べる繰り返しを広げずに済むようにする。
    if text.first_chunk() == Some(&LOCAL) {
        text.get(LOCAL.len()..)
    } else if text.first_chunk() == Some(&GLOBAL) {
        text.get(GLOBAL.len()..)
    } else {
        None
    }
}

/// 名前 `text` の先頭に並ぶ印を全て辿った、全体の名前空間へ移ったかと、印の後。
///
/// # 契約
/// - 後: 残りは印で始まらず、外した印に `Global\` があれば真 @kani(object_name_marks_nest) @kani(object_name_namespaces)
///
/// 篩型で絞らない: 名前はゲストの単位で、u16 の全ての値をとる
fn follow(text: &[u16]) -> (bool, &[u16]) {
    let mut global = false;
    let mut rest = text;
    while let Some(inner) = below(rest) {
        global |= rest.first_chunk() == Some(&GLOBAL);
        rest = inner;
    }
    (global, rest)
}

/// 名前の指す所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    /// 全体の名前空間か。
    global: bool,
    /// 先頭の印の単位の数。
    dropped: usize,
}

/// 名前 `text` の指す所。印 (大文字と小文字を区別する) は、名前空間のディレクトリの中の同じ名前の繋がりなので、いくつ重ねてもよく、
/// 全体の名前空間へ一度移ればその中の `Local\` も全体を指す。印の他のバックスラッシュは、無いディレクトリを指す (guest/syncex.golden の
/// name・nested)。
///
/// # 契約
/// - 拒む: バックスラッシュで始まる名前は ERROR_BAD_PATHNAME、印の後が空かバックスラッシュで始まれば ERROR_INVALID_NAME、他のバックスラッシュは ERROR_PATH_NOT_FOUND
/// - 後: 先頭に並ぶ印を外した名前の始まりと、印に `Global\` があるか @kani(object_name_namespaces) @kani(object_name_directories) @kani(object_name_marks_nest) @test(sake::guests syncex::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はゲストの単位で、u16 の全ての値をとる
fn place(text: &[u16]) -> Result<Place, WinError> {
    if text.first() == Some(&BACKSLASH) {
        return Err(WinError::BAD_PATHNAME);
    }
    let (global, rest) = follow(text);
    let dropped = text.len().saturating_sub(rest.len());
    if dropped != 0 && (rest.is_empty() || rest.first() == Some(&BACKSLASH)) {
        return Err(WinError::INVALID_NAME);
    }
    if rest.contains(&BACKSLASH) { Err(WinError::PATH_NOT_FOUND) } else { Ok(Place { global, dropped }) }
}

/// 一つのオブジェクトの名前とハンドルの数。
#[derive(Debug, Save)]
struct Entry {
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
pub(in crate::win) struct Objects {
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
    pub(in crate::win) fn find(&self, name: &ObjectName) -> Option<Shared> {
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
    pub(in crate::win) fn insert(&mut self, object: Shared, name: Option<ObjectName>) -> Result<(), End> {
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
