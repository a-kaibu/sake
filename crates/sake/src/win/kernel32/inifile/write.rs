//! 初期化ファイルへ書く関数: WritePrivateProfileStringA。
//!
//! Windows 実機 (CI の Windows、guest/profwrite.golden) で測った規則:
//! - 答えは 1 で、最後のエラーは変えない。ファイルが無ければ作る (消すだけでも空のファイルができる)。三つとも NULL
//!   (書き出しの求め) はファイルに触れず、0 と ERROR_FILE_NOT_FOUND を返す。
//! - 書いたファイルは、どの行も CR LF で終わる (終わりの無かった最後の行にも付く)。
//! - 節と鍵の名前は前後の空白とタブを除き、ASCII の大文字と小文字を区別せず、重なれば最初の一つを扱う。値はそのまま書く。
//! - 鍵の値を替えると、`=` までと値の後の空白とタブは残り、`=` の後の空白と前の値が新しい値になる。
//! - 節の終わりは、次の節があれば、その前の最後の中身の行 (空行と `;` の行でない行) の後、無ければファイルの終わり。
//!   無い鍵は節の終わりに `鍵=値` を足し、無い節はファイルの終わりに `[節]` と足す。
//! - 値が NULL なら鍵の行だけを消し、鍵が NULL なら節の行から節の終わりまでを消す。無いものは消さない。

use sake_num::{Absent, OrAbsent as _};
use crate::win::kernel32::look::obstacle_at;
use sake_save::Save;

use crate::end::End;
use crate::guest::Va;
use crate::host::{Create, HostPath, OpenHow, StorageError};
use crate::win::Outgoing;
use crate::svc::files::{Access, FileKey, Opening, Share};
use crate::svc::stamps::{Entry, Pinned};
use crate::svc::watches::Kinds;
use crate::win::api::unsupported;
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::codepage::{ansi, wide};
use crate::win::kernel32::file::{Started, Unstarted, Writers, issue, read_whole, writing};
use crate::win::kernel32::mapping::held;
use crate::win::kernel32::notify;
use crate::win::kernel32::stat::file_time;
use crate::win::{Pending, Reply, Whole, state};
use crate::win::leaf::called;

use super::{Ask, Query, parse, read_label, read_text, same_name, trim};

/// 関数の名前。
const API: &str = "WritePrivateProfileStringA";

/// 読んだ後の続き (kome の要求から引く)。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 読み終えて作った中身を書く。
    #[save(1)]
    Write {
        /// 書くファイル。
        #[save(1)]
        path: HostPath,
        /// 新しい中身。
        #[save(2)]
        data: Vec<u8>,
    },
    /// 書き終えた (答えは 1 で、最後のエラーは変えない)。
    #[save(2)]
    Done,
}

/// 書く中身。
#[derive(Clone, Copy, Debug)]
pub struct Change<'a> {
    /// 節の名前 (前後の空白とタブを除いたもの)。
    pub section: &'a [u16],
    /// 鍵 (`None` なら節を消す)。
    pub key: Option<&'a [u16]>,
    /// 値 (`None` なら鍵を消す)。
    pub value: Option<&'a [u16]>,
}

/// `[` で始まる行か (節の行)。
fn header(line: &[u16]) -> bool {
    line.first() == Some(&0x5B)
}

/// 中身の行 (空行でも `;` の行でもない)。
fn content(line: &[u16]) -> bool {
    !matches!(trim(line).first(), None | Some(0x3B))
}

/// ファイルの中身 `text` (UTF-16) に `change` をした中身。
///
/// # 契約
/// - 拒む: [`parse`] の拒む中身と、[`same_name`] の拒む名前の組は `Unsupported` の種類
/// - 後: モジュールの説明の規則の中身 @test(profile_writes_follow_the_measured_rules) @test(sake::guests profwrite::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
pub fn rewrite(text: &[u16], change: Change<'_>) -> Result<Vec<u16>, Kernel32Case> {
    parse(text)?;
    // CR は行の終わりにしか無い (parse が他を拒んだ)。
    let mut lines = vec![Vec::new()];
    for &unit in text {
        match unit {
            0x0A => lines.push(Vec::new()),
            // CR は行の終わりにしか無い (parse が他を拒んだ)。
            0x0D => {}
            _ => {
                if let Some(line) = lines.last_mut() {
                    line.push(unit);
                }
            }
        }
    }
    if lines.last().is_some_and(Vec::is_empty) {
        lines.pop();
    }
    let mut start = None;
    for (at, line) in lines.iter().enumerate() {
        if header(line) && same_name(trim(line.get(1..line.len().saturating_sub(1)).absent_default(Absent::PastEnd)), change.section)? {
            start = Some(at);
            break;
        }
    }
    match start {
        Some(start) => edit_section(&mut lines, start, change)?,
        None => {
            if let (Some(key), Some(value)) = (change.key, change.value) {
                lines.push(bracketed(change.section));
                lines.push(pair(key, value));
            }
        }
    }
    Ok(lines.into_iter().flat_map(|mut line| {
        line.extend_from_slice(&[0x0D, 0x0A]);
        line
    }).collect())
}

/// `start` の行から始まる節を替える。
fn edit_section(lines: &mut Vec<Vec<u16>>, start: usize, change: Change<'_>) -> Result<(), Kernel32Case> {
    let first = start.saturating_add(1);
    let next = lines.iter().enumerate().skip(first).find(|(_, line)| header(line)).map(|(at, _)| at);
    let end = next.map(|next| lines.iter().enumerate().take(next).skip(first).rev().find(|(_, line)| content(line)).map(|(at, _)| at.saturating_add(1)).absent(Absent::NotFound, first)).absent(Absent::Omitted, lines.len());
    let Some(key) = change.key else {
        lines.drain(start..end);
        return Ok(());
    };
    let mut found = None;
    for (at, line) in lines.iter().enumerate().take(next.absent(Absent::Omitted, lines.len())).skip(first) {
        if content(line)
            && let Some(equals) = line.iter().position(|unit| *unit == 0x3D)
            && same_name(trim(line.get(..equals).absent_default(Absent::PastEnd)), key)?
        {
            found = Some((at, equals));
            break;
        }
    }
    match (found, change.value) {
        (Some((at, equals)), Some(value)) => {
            if let Some(line) = lines.get_mut(at) {
                let rest = line.split_off(equals.saturating_add(1));
                let kept = rest.iter().rposition(|unit| !matches!(*unit, 0x20 | 0x09)).map(|last| last.saturating_add(1)).absent(Absent::NotFound, 0);
                line.extend_from_slice(value);
                line.extend_from_slice(rest.get(kept..).absent_default(Absent::PastEnd));
            }
        }
        (Some((at, _)), None) => {
            lines.remove(at);
        }
        (None, Some(value)) => lines.insert(end, pair(key, value)),
        (None, None) => {}
    }
    Ok(())
}

/// `[name]` の行。
fn bracketed(name: &[u16]) -> Vec<u16> {
    let mut line = vec![0x5B];
    line.extend_from_slice(name);
    line.push(0x5D);
    line
}

/// `key=value` の行。
fn pair(key: &[u16], value: &[u16]) -> Vec<u16> {
    let mut line = key.to_vec();
    line.push(0x3D);
    line.extend_from_slice(value);
    line
}

/// WritePrivateProfileStringA。
///
/// # 契約
/// - 拒む: 節が NULL で鍵か値がある呼び出し、書けば読み直せなくなる名前や値、読めないか開けないファイルは `Unsupported`。kome の失敗は `End`
/// - 後: 測った規則の答え。ファイルが在って空でなければ読んでから書く @test(sake::guests profwrite::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを開く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn write_private_profile_string_a(ctx: &mut Ctx<'_, '_, Kernel32>, (section, key, value, file): (Va, Va, Va, Va)) -> Result<Reply, End> {
    if section.get() == 0 && key.get() == 0 && value.get() == 0 {
        ctx.set_last_error(WinError::FILE_NOT_FOUND)?;
        return Ok(Reply::Return(0));
    }
    let Some(section) = read_label(ctx, API, section.get())? else { return Err(unsupported(API, Kernel32Case::ProfileNullSection)) };
    let key = read_label(ctx, API, key.get())?;
    let value = read_text(ctx, API, value.get())?;
    if section.contains(&0x5D) || key.as_ref().is_some_and(|key| key.contains(&0x3D) || matches!(key.first(), Some(0x3B | 0x5B))) || [Some(&section), key.as_ref(), value.as_ref()].into_iter().flatten().any(|text| text.iter().any(|unit| matches!(*unit, 0x0A | 0x0D))) {
        return Err(unsupported(API, Kernel32Case::ProfileUnwritableText));
    }
    let path = super::file_path(ctx, API, file.get())?;
    let query = Query { api: called(crate::win::kernel32::TABLES, API)?, ask: Ask::Write { section, key, value }, out: Va::new(0), code_page: ctx.core().code_page };
    let data: &[u8] = match read_whole(ctx, &path, Writers::Allowed)? {
        Ok(Started::Reading(io, file)) => {
            ctx.dll_mut().profile_reads.insert(io, query);
            ctx.dll_mut().profile_writes.insert(io, Stage::Write { path, data: Vec::new() });
            return Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Profile, answer: None }));
        }
        Ok(Started::Missing | Started::Empty) => &[],
        Err(Unstarted::NoDirectory | Unstarted::Unopenable) => return Err(unsupported(API, Kernel32Case::ProfileFileUnopenable)),
        Err(Unstarted::Shared) => return Err(unsupported(API, Kernel32Case::ProfileFileShared)),
        Err(Unstarted::TooLarge) => return Err(unsupported(API, Kernel32Case::ProfileFileTooLarge)),
        Err(Unstarted::NoResources) => return Err(unsupported(API, Kernel32Case::ProfileNoSystemResources)),
    };
    let data = contents(&query, data)?;
    put(ctx, &path, data)
}

/// 読んだ中身 `data` に問い合わせの変更をしたバイト。
pub(super) fn contents(query: &Query, data: &[u8]) -> Result<Vec<u8>, End> {
    let Ask::Write { section, key, value } = &query.ask else { return Err(state("書く問い合わせでない初期化ファイル")) };
    let refused = |case| unsupported(API, case);
    if data.starts_with(&[0xFF, 0xFE]) || data.starts_with(&[0xFE, 0xFF]) || data.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Err(refused(Kernel32Case::ProfileUnicodeFile));
    }
    let text = wide(data, query.code_page).ok_or_else(|| refused(Kernel32Case::ProfileFileUnreadable))?;
    if ansi(&text, query.code_page).as_deref() != Some(data) {
        return Err(refused(Kernel32Case::ProfileFileUnreadable));
    }
    let text = rewrite(&text, Change { section, key: key.as_deref(), value: value.as_deref() }).map_err(refused)?;
    ansi(&text, query.code_page).ok_or_else(|| refused(Kernel32Case::CharNotIn1252))
}

/// ファイル `path` の中身を `data` に置き換える。空でなければ書き込みを出してスレッドを止め、空ならすぐ答える。
fn put(ctx: &mut Ctx<'_, '_, Kernel32>, path: &HostPath, data: Vec<u8>) -> Result<Reply, End> {
    let folded = path.folded();
    let opening = Opening { access: Access { read: false, write: true, delete: false, attributes: true }, share: Share { read: true, write: false, delete: false }, vanishes: false };
    if obstacle_at(ctx, &folded, opening).is_some() {
        return Err(unsupported(API, Kernel32Case::ProfileFileShared));
    }
    if held(ctx, &folded).is_some() {
        return Err(unsupported(API, Kernel32Case::ProfileFileShared));
    }
    let length = notify::length_before(ctx, path)?;
    let opened = match ctx.env().host.open(path, OpenHow { read: false, write: true, create: Create::IfMissing, truncate: true }) {
        Ok(opened) => opened,
        Err(StorageError::NotFound | StorageError::PathNotFound | StorageError::AccessDenied | StorageError::IsDirectory | StorageError::AlreadyExists | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed) => {
            return Err(unsupported(API, Kernel32Case::ProfileFileUnopenable));
        }
    };
    let now = file_time(ctx);
    let (_, core, env) = ctx.parts();
    if !opened.existed {
        notify::created(core, env, &folded, Kinds::FILE_NAME, Kinds::NONE)?;
        core.files.born(folded.clone(), Entry::File, now);
    } else if let Some(length) = length {
        notify::changed(core, env, &folded, notify::emptied(length))?;
        core.files.wrote(&folded, now, Pinned::default());
    }
    let token = opened.file;
    let key: FileKey = core.files.insert(token, folded, opening, opened.len);
    if data.is_empty() {
        core.files.finish_reading(key, 0, env.host);
        return Ok(Reply::Return(1));
    }
    let transfer = writing(ctx, (key, token), 0, data)?;
    let Some(io) = issue(ctx, Outgoing::Storage(transfer), Some(key))? else { return Err(unsupported(API, Kernel32Case::ProfileNoSystemResources)) };
    ctx.dll_mut().profile_writes.insert(io, Stage::Done);
    Ok(Reply::Block(Pending::Whole { io, file: key, reader: Whole::Profile, answer: None }))
}

/// 読みか書きの終端の後の続き。読んだ中身から作った中身を書き、書き終えたら 1 を返す。読みの問い合わせなら `None`。
///
/// # 契約
/// - 拒む: `put` の拒むものは `Unsupported`。kome の失敗は `End`
/// - 後: 書く続きの答え @test(sake::guests profwrite::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを開く途中で止まる
///
/// 篩型で絞らない: 要求はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, kome::IoId) -> Result<Option<Reply>, End>)]
pub(in crate::win) fn resumed(ctx: &mut Ctx<'_, '_, Kernel32>, io: kome::IoId) -> Result<Option<Reply>, End> {
    match ctx.dll_mut().profile_writes.remove(&io) {
        Some(Stage::Write { path, data }) => put(ctx, &path, data).map(Some),
        Some(Stage::Done) => Ok(Some(Reply::Return(1))),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide_of(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn written(text: &str, section: &str, key: Option<&str>, value: Option<&str>) -> Vec<u16> {
        let (section, key, value) = (wide_of(section), key.map(wide_of), value.map(wide_of));
        let change = Change { section: &section, key: key.as_deref(), value: value.as_deref() };
        rewrite(&wide_of(text), change).unwrap()
    }

    #[test]
    fn profile_writes_follow_the_measured_rules() {
        assert_eq!(written("", "Ski", Some("sSL"), Some("1")), wide_of("[Ski]\r\nsSL=1\r\n"));
        assert_eq!(written("[Main]\r\na=1\r\n\r\n; c\r\n[B]\r\n", "main", Some("d"), Some("4")), wide_of("[Main]\r\na=1\r\nd=4\r\n\r\n; c\r\n[B]\r\n"));
        assert_eq!(written("[Main]\r\n  a  =  1  ", "Main", Some("A"), Some("10")), wide_of("[Main]\r\n  a  =10  \r\n"));
        assert_eq!(written("[Main]\r\na=1\r\n\r\n[B]\r\nc=3\r\n", "Main", None, None), wide_of("\r\n[B]\r\nc=3\r\n"));
        assert_eq!(written("[Main]\r\na=1", "Main", Some("zz"), None), wide_of("[Main]\r\na=1\r\n"));
        assert_eq!(written("", "Main", Some("a"), None), wide_of(""));
    }
}
