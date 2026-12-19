//! kernel32 のグローバルのアトム (GlobalAddAtomA・GlobalFindAtomA・GlobalGetAtomNameA・GlobalDeleteAtom)。
//!
//! Windows 実機 (guest/atoms.golden、1252 の CI) で測った規則:
//! - 名前のアトムは 0xC000 から番号を振り、続けて足すと 1 ずつ増える。消した番号は後に消したものから先に使い直す。
//! - 名前は大文字と小文字を区別せずに比べ、最初に足したときの綴りを覚える。同じ名前を足すと参照の数が増え、
//!   GlobalDeleteAtom は参照の数を減らして 0 で消す (どちらも 0 を返し、最後のエラーは変えない)。消えた番号の
//!   GlobalDeleteAtom・GlobalGetAtomNameA は ERROR_INVALID_HANDLE で 0。
//! - "#10 進" の名前と MAKEINTATOM(n) は整数のアトム: 1 から 0xBFFF はその数 (表に足さない)、0 と 0xC000 以上は
//!   ERROR_INVALID_PARAMETER で 0。MAKEINTATOM(0) (NULL) は最後のエラーを変えずに 0。数字でない文字のある "#12a" と
//!   "#" は名前のアトム。整数のアトムの GlobalDeleteAtom は 0 を返して何もしない。
//! - 空の名前は ERROR_INVALID_NAME、256 バイトの名前は ERROR_INVALID_PARAMETER で 0。
//! - GlobalGetAtomNameA は大きさが名前の長さより大きければ名前と NUL を書いて長さを返す。大きさが 1 から長さまでなら
//!   大きさ - 1 バイトと NUL を、0 なら何も書かず、ERROR_MORE_DATA で 0。整数のアトムの名前は "#10 進"。
//! - 見つからない名前の GlobalFindAtomA は ERROR_FILE_NOT_FOUND で 0。

use crate::win::cases::Kernel32Case;
use kome::ProcessId;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, At, api, unsupported};
use crate::win::error::WinError;
use crate::win::{Env, Reply};
use crate::end::End;
use crate::guest::Va;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// グローバルのアトム。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "GlobalAddAtomA", global_add_atom_a),
    api!(Kernel32, "GlobalFindAtomA", global_find_atom_a),
    api!(Kernel32, "GlobalGetAtomNameA", global_get_atom_name_a),
    api!(Kernel32, "GlobalDeleteAtom", global_delete_atom),
];

/// 最初の名前のアトム (MAXINTATOM)。
pub const FIRST_STRING_ATOM: u16 = 0xC000;
/// 名前の最も長いバイト数。
const NAME_MAX: usize = 255;
/// 測った最も長い名前の引数 (これより長い名前は測っていない)。
const NAME_MEASURED: usize = 256;
/// 整数のアトムの "#" の後ろの、測った最も多い桁の数 ("#65536")。
const DIGITS_MEASURED: usize = 5;

/// 名前のアトムの表の一つの項目。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    /// 最初に足したときの綴り。
    name: Vec<u8>,
    /// 参照の数 (1 以上)。
    refs: u32,
}

/// 名前のアトムの表。番号 `FIRST_STRING_ATOM + i` が `entries[i]`。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Atoms {
    entries: Vec<Option<Entry>>,
    /// 消した番号の位置 (最後が次に使い直す位置)。
    free: Vec<usize>,
}

/// アトムの名前の引数の読み方。
#[derive(Debug)]
pub enum Named {
    /// MAKEINTATOM(0) (NULL)。
    Null,
    /// 整数のアトム (1 から 0xBFFF)。
    Integer(u16),
    /// 名前 (ASCII、1 から 255 バイト)。
    Text(Vec<u8>),
    /// 名前の誤りの最後のエラー。
    Fail(WinError),
    /// 名前を読めなかったときの access violation の答え。
    Raise(Reply),
}

impl Atoms {
    /// 名前 `name` のアトム (大文字と小文字を区別しない)。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: 大文字と小文字を区別せずに同じ名前の生きているアトム @test(the_atoms_scenario_translated_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&Self, &[u8]) -> Option<u16>)]
    pub fn find(&self, name: &[u8]) -> Option<u16> {
        for (index, entry) in self.entries.iter().enumerate() {
            if let Some(entry) = entry
                && entry.name.eq_ignore_ascii_case(name)
            {
                return atom_of(index);
            }
        }
        None
    }

    /// 名前 `name` を足す。あれば参照の数を増やす。
    ///
    /// # 契約
    /// - 拒む: 番号が尽きるか参照の数があふれれば `None`
    /// - 後: 同じ名前があればその参照の数を 1 増やし、無ければ最後に消した番号 (無ければ次の番号) に参照の数 1 で置き、その番号を返す @test(the_atoms_scenario_translated_matches_windows) @test(sake::atoms atoms::freed_numbers_come_back_last_in_first_out)
    /// - 変える: self
    /// - 失敗: 何も変えない @test(sake::atoms atoms::freed_numbers_come_back_last_in_first_out)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Option<u16>)]
    pub fn add(&mut self, name: &[u8]) -> Option<u16> {
        if let Some(atom) = self.find(name) {
            let entry = self.entry_mut(atom)?;
            entry.refs = entry.refs.checked_add(1)?;
            return Some(atom);
        }
        let entry = Entry { name: name.to_vec(), refs: 1 };
        if let Some(&index) = self.free.last() {
            let atom = atom_of(index)?;
            *self.entries.get_mut(index)? = Some(entry);
            self.free.pop();
            return Some(atom);
        }
        let atom = atom_of(self.entries.len())?;
        self.entries.push(Some(entry));
        Some(atom)
    }

    /// 番号 `atom` の参照の数を減らし、0 になれば消す。
    ///
    /// # 契約
    /// - 拒む: 生きている名前のアトムでなければ `false`
    /// - 後: 参照の数を 1 減らし、0 なら消してその位置を使い直す番号の最後に積み、`true` @test(the_atoms_scenario_translated_matches_windows) @test(sake::atoms atoms::freed_numbers_come_back_last_in_first_out)
    /// - 変える: self
    /// - 失敗: 何も変えない @test(sake::atoms atoms::freed_numbers_come_back_last_in_first_out)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u16) -> bool)]
    pub fn delete(&mut self, atom: u16) -> bool {
        let Some(index) = index_of(atom) else { return false };
        let refs = match self.entries.get(index) {
            Some(Some(entry)) => entry.refs,
            Some(None) | None => return false,
        };
        let left = refs.saturating_sub(1);
        if left > 0 {
            if let Some(entry) = self.entry_mut(atom) {
                entry.refs = left;
            }
            return true;
        }
        if let Some(slot) = self.entries.get_mut(index) {
            *slot = None;
        }
        self.free.push(index);
        true
    }

    /// 番号 `atom` の名前 (最初に足した綴り)。
    ///
    /// # 契約
    /// - 拒む: 生きている名前のアトムでなければ `None`
    /// - 後: その名前 @test(the_atoms_scenario_translated_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u16) -> Option<&[u8]>)]
    pub fn name(&self, atom: u16) -> Option<&[u8]> {
        let entry = self.entries.get(index_of(atom)?)?.as_ref()?;
        Some(&entry.name)
    }

    /// # 契約
    /// - 拒む: 生きている名前のアトムでなければ `None`
    /// - 後: その項目
    /// - 変える: self.entries
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u16) -> Option<&mut Entry>)]
    fn entry_mut(&mut self, atom: u16) -> Option<&mut Entry> {
        self.entries.get_mut(index_of(atom)?)?.as_mut()
    }
}

/// # 契約
/// - 拒む: 0xFFFF を超える番号なら `None`
/// - 後: 位置 `index` の番号
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(usize) -> Option<u16>)]
fn atom_of(index: usize) -> Option<u16> {
    FIRST_STRING_ATOM.checked_add(u16::try_from(index).ok()?)
}

/// # 契約
/// - 拒む: 名前のアトムでなければ `None`
/// - 後: 番号 `atom` の位置
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u16) -> Option<usize>)]
fn index_of(atom: u16) -> Option<usize> {
    atom.checked_sub(FIRST_STRING_ATOM).map(usize::from)
}

/// アトムの名前の引数 `addr` を読む。HIWORD が 0 なら MAKEINTATOM。
///
/// # 契約
/// - 拒む: 256 バイトより長い名前、ASCII でない名前、"#" の無い数字だけの名前、"#" の後ろが 0 で始まる 2 桁以上か
///   6 桁以上の数字なら `api` の `Unsupported`。kome の失敗は `End`
/// - 後: 測った規則の読み方 (モジュールの説明)。読めなければ呼び出し元のスレッドの access violation の `Raise` @test(the_atoms_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 名前を読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(ProcessId, &mut Env, At, &str, u32) -> Result<Named, End>)]
pub(crate) fn read_atom_name(process: ProcessId, env: &mut Env<'_>, at: At, api: &'static str, addr: u32) -> Result<Named, End> {
    if let Ok(value) = u16::try_from(addr) {
        return Ok(integer(u32::from(value)));
    }
    let text = match abi::read_name(process, env, Va::new(addr), NAME_MEASURED, unsupported(api, Kernel32Case::AtomNameOver256Bytes)).or_raise(at)? {
        Ok(text) => text,
        Err(reply) => return Ok(Named::Raise(reply)),
    };
    classify(api, text)
}

/// ATOM (WORD) の引数の下の 16 ビット。
///
/// # 契約
/// - 後: `value` の下の 16 ビット
///
/// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
#[flux_rs::spec(fn(u32) -> u16)]
fn low_word(value: u32) -> u16 {
    u16::try_from(value & 0xFFFF).unwrap_or(0)
}

/// # 契約
/// - 拒む: なし
/// - 後: 0 は `Null`、1 から 0xBFFF は `Integer`、他は ERROR_INVALID_PARAMETER の `Fail`
///
/// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
#[flux_rs::spec(fn(u32) -> Named)]
fn integer(value: u32) -> Named {
    match u16::try_from(value) {
        Ok(0) => Named::Null,
        Ok(atom) if atom < FIRST_STRING_ATOM => Named::Integer(atom),
        Ok(_) | Err(_) => Named::Fail(WinError::INVALID_PARAMETER),
    }
}

/// 読んだ名前を整数のアトムか名前に分ける。
///
/// # 契約
/// - 拒む: ASCII でない名前、"#" の無い数字だけの名前、"#" の後ろが 0 で始まる 2 桁以上か 6 桁以上の数字なら `api` の `Unsupported`
/// - 後: 空は ERROR_INVALID_NAME、255 バイトより長ければ ERROR_INVALID_PARAMETER の `Fail`。"#" と数字だけは [`integer`] (ただし "#0" は ERROR_INVALID_PARAMETER の `Fail`)、他は `Text` @test(the_atoms_scenario_translated_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&str, Vec<u8>) -> Result<Named, End>)]
fn classify(api: &'static str, text: Vec<u8>) -> Result<Named, End> {
    if text.is_empty() {
        return Ok(Named::Fail(WinError::INVALID_NAME));
    }
    if text.len() > NAME_MAX {
        return Ok(Named::Fail(WinError::INVALID_PARAMETER));
    }
    if !text.is_ascii() {
        return Err(unsupported(api, Kernel32Case::NonAsciiAtomName));
    }
    if text.iter().all(u8::is_ascii_digit) {
        return Err(unsupported(api, Kernel32Case::NumericAtomNameWithoutHash));
    }
    let Some((b'#', digits)) = text.split_first() else { return Ok(Named::Text(text)) };
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return Ok(Named::Text(text));
    }
    if digits.len() > DIGITS_MEASURED || (digits.len() > 1 && digits.first() == Some(&b'0')) {
        return Err(unsupported(api, Kernel32Case::UnmeasuredIntAtomName));
    }
    let value = digits.iter().fold(0u32, |value, digit| value.wrapping_mul(10).wrapping_add(u32::from(digit.wrapping_sub(b'0'))));
    match integer(value) {
        Named::Null => Ok(Named::Fail(WinError::INVALID_PARAMETER)),
        named @ (Named::Integer(_) | Named::Text(_) | Named::Fail(_) | Named::Raise(_)) => Ok(named),
    }
}

/// GlobalAddAtomA。
///
/// # 契約
/// - 拒む: [`read_atom_name`] の拒む名前、番号が尽きるか参照の数があふれれば `End`
/// - 後: 名前の誤りはそのエラーで 0。NULL は 0、整数のアトムはその数 (最後のエラーは変えない)。名前は [`Atoms::add`] の番号 @test(the_atoms_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn global_add_atom_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "GlobalAddAtomA";
    match read_atom_name(ctx.process(), ctx.env(), at, API, name)? {
        Named::Null => Ok(Reply::Return(0)),
        Named::Integer(atom) => Ok(Reply::Return(u32::from(atom))),
        Named::Text(text) => match ctx.dll_mut().atoms.add(&text) {
            Some(atom) => Ok(Reply::Return(u32::from(atom))),
            None => Err(unsupported(API, Kernel32Case::AtomsExhausted)),
        },
        Named::Fail(error) => ctx.fail(error, 0),
        Named::Raise(reply) => Ok(reply),
    }
}

/// GlobalFindAtomA。
///
/// # 契約
/// - 拒む: [`read_atom_name`] の拒む名前、MAKEINTATOM、整数のアトムにならない "#" と数字、空か長すぎる名前なら `End`
/// - 後: 整数のアトムはその数、名前は大文字と小文字を区別しない [`Atoms::find`] の番号 (最後のエラーは変えない)。無ければ ERROR_FILE_NOT_FOUND で 0 @test(the_atoms_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn global_find_atom_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "GlobalFindAtomA";
    if name >> 16 == 0 {
        return Err(unsupported(API, Kernel32Case::IntAtomName));
    }
    match read_atom_name(ctx.process(), ctx.env(), at, API, name)? {
        Named::Integer(atom) => Ok(Reply::Return(u32::from(atom))),
        Named::Text(text) => match ctx.dll().atoms.find(&text) {
            Some(atom) => Ok(Reply::Return(u32::from(atom))),
            None => ctx.fail(WinError::FILE_NOT_FOUND, 0),
        },
        Named::Null | Named::Fail(_) => Err(unsupported(API, Kernel32Case::NameNotAtom)),
        Named::Raise(reply) => Ok(reply),
    }
}

/// GlobalGetAtomNameA。
///
/// # 契約
/// - 拒む: アトム 0、負の大きさ、名前より小さい大きさの整数のアトム、書けない出力先なら `End`
/// - 後: 名前の長さより大きい大きさなら名前と NUL を書いて長さ。1 から長さまでなら大きさ - 1 バイトと NUL を、0 なら何も書かず ERROR_MORE_DATA で 0。消えた番号は ERROR_INVALID_HANDLE で 0。整数のアトムの名前は "#10 進" @test(the_atoms_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn global_get_atom_name_a(ctx: &mut Ctx<'_, '_, Kernel32>, (atom, buffer, size): (u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "GlobalGetAtomNameA";
    let atom = low_word(atom);
    let Ok(size) = usize::try_from(size.cast_signed()) else {
        return Err(unsupported(API, Kernel32Case::NegativeSize));
    };
    let name = match atom {
        0 => return Err(unsupported(API, Kernel32Case::AtomZero)),
        atom if atom < FIRST_STRING_ATOM => format!("#{atom}").into_bytes(),
        atom => match ctx.dll().atoms.name(atom) {
            Some(name) => name.to_vec(),
            None => return ctx.fail(WinError::INVALID_HANDLE, 0),
        },
    };
    let fits = size > name.len();
    if !fits && atom < FIRST_STRING_ATOM {
        return Err(unsupported(API, Kernel32Case::IntAtomSmallerThanName));
    }
    let Some(kept) = size.checked_sub(1) else {
        return ctx.fail(WinError::MORE_DATA, 0);
    };
    let mut bytes: Vec<u8> = name.iter().copied().take(kept).collect();
    bytes.push(0);
    if abi::write_bytes(ctx.process(), ctx.env(), Va::new(buffer), &bytes).or_raise(at)?.is_err() {
        return Err(unsupported(API, Kernel32Case::UnwritableOut));
    }
    if fits {
        return Ok(Reply::Return(u32::try_from(name.len()).unwrap_or(u32::MAX)));
    }
    ctx.fail(WinError::MORE_DATA, 0)
}

/// GlobalDeleteAtom。
///
/// # 契約
/// - 拒む: アトム 0 なら `End`
/// - 後: 整数のアトムは何もしない。生きている名前のアトムは [`Atoms::delete`]。どちらも 0 (最後のエラーは変えない)。消えた番号は ERROR_INVALID_HANDLE で 0 @test(the_atoms_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn global_delete_atom(ctx: &mut Ctx<'_, '_, Kernel32>, (atom,): (u32,)) -> Result<Reply, End> {
    const API: &str = "GlobalDeleteAtom";
    match low_word(atom) {
        0 => Err(unsupported(API, Kernel32Case::AtomZero)),
        atom if atom < FIRST_STRING_ATOM => Ok(Reply::Return(0)),
        atom if ctx.dll_mut().atoms.delete(atom) => Ok(Reply::Return(0)),
        _ => ctx.fail(WinError::INVALID_HANDLE, 0),
    }
}
