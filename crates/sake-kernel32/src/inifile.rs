//! 初期化ファイル (.ini) の関数: GetPrivateProfileStringA・GetPrivateProfileIntA (読む規則は下)、WritePrivateProfileStringA
//! (書く規則は [`write`])。
//!
//! 中身の読み方と、答えの入れ方は [`sake_kernel32_core::files::inifile`]。ファイルの名前に区切り (`\`・`/`) もドライブも無ければ
//! Windows のディレクトリから探す。`.\名前` や完全な名前は CreateFileA と同じく読む (Windows 実機 guest/profile.golden)。

pub mod write;

use sake_kernel32_core::files::inifile::{Fitted, Refusal, Section, find_section, fit_list, fit_text, parse, parse_int, trim};
use sake_num::{Absent, OrAbsent as _};
use kome::IoOutcome;
use sake::win::kernel32::inifile::write::Stage;
use sake::win::leaf::{Finished, called};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::run::CodePage;
use sake::win::{Answered, abi, state, Pending, Reply, Whole};
use sake::win::abi::Guest;
use sake::win::api::{unsupported, Api, api};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::codepage::{ansi, wide};
use sake::win::kernel32::file::{whole_bytes, Started, Unstarted, Writers, read_whole};
use sake::win::kernel32::inifile::{Ask, Query};
use sake::win::args::{DataLength, Number};
use sake::host::HostPath;
use crate::names::name_page;
use sake::win::kernel32::path::{PathError, decode, resolve};
use sake_cpu::exec::Access;

/// 関数の表。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "GetPrivateProfileStringA", get_private_profile_string_a),
    api!(Kernel32, "GetPrivateProfileIntA", get_private_profile_int_a),
    api!(Kernel32, "WritePrivateProfileStringA", crate::inifile::write::write_private_profile_string_a),
];

/// 引数の名前と既定の値の長さの上限 (これより長い文字列は測っていない)。
const NAME_MOST: usize = 32_767;

/// 区切りの無いファイルの名前を探す Windows のディレクトリ (GetWindowsDirectoryA と同じ記憶域の道筋)。
const WINDOWS_DIR: &str = "Windows";

/// 引数の文字列 (NULL は `None`) を読み、UTF-16 にする。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<Option<Vec<u16>>, End>)]
fn read_text(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, at: u32) -> Result<Option<Vec<u16>>, End> {
    if at == 0 {
        return Ok(None);
    }
    let too_long = unsupported(api, Kernel32Case::ProfileArgumentTooLong);
    let bytes = abi::read_name(ctx.process(), ctx.env(), Va::new(at), NAME_MOST, too_long).or_unsupported(api, Kernel32Case::ProfileArgumentUnreadable)?;
    wide(&bytes, ctx.core().code_page).map(Some).ok_or_else(|| unsupported(api, Kernel32Case::ProfileArgumentUnreadable))
}

/// 節や鍵の名前の引数を読み、前後の空白とタブを除く。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<Option<Vec<u16>>, End>)]
fn read_label(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, at: u32) -> Result<Option<Vec<u16>>, End> {
    let Some(text) = read_text(ctx, api, at)? else { return Ok(None) };
    let label = trim(&text);
    if label.is_empty() {
        return Err(unsupported(api, Kernel32Case::ProfileEmptyName));
    }
    Ok(Some(label.to_vec()))
}

/// 初期化ファイルの名前を記憶域の道筋にする。
///
/// # 契約
/// - 拒む: NULL や読めない名前、ドライブだけ (`C:名前`) の名前、`resolve` の拒む名前は `api` の `Unsupported`。kome の失敗は `End`
/// - 後: 区切りもドライブも無い名前は Windows のディレクトリの中、他は現在のディレクトリから `resolve` した道筋 @test(sake::guests profile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<HostPath, End>)]
fn file_path(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32) -> Result<HostPath, End> {
    if name == 0 {
        return Err(unsupported(api, Kernel32Case::NullName));
    }
    let too_long = unsupported(api, Kernel32Case::NameOverMaxPath);
    let bytes = abi::read_name(ctx.process(), ctx.env(), Va::new(name), sake::win::kernel32::path::MAX_PATH_CHARS, too_long).or_unsupported(api, Kernel32Case::ProfileArgumentUnreadable)?;
    let page = name_page(ctx);
    let refused = |error: PathError| match error {
        PathError::Guest(_) => unsupported(api, Kernel32Case::ProfileInvalidFileName),
        PathError::Unsupported(case) => unsupported(api, case),
    };
    let units = decode(&bytes, page).map_err(refused)?;
    let separated = units.iter().any(|unit| matches!(*unit, 0x5C | 0x2F));
    let drive = units.contains(&0x3A);
    let current = match (separated, drive) {
        (false, false) => HostPath::new(vec![sake::text::Wtf8::from(WINDOWS_DIR)]),
        (true, _) => ctx.dll().current_dir.clone(),
        (false, true) => return Err(unsupported(api, Kernel32Case::ProfileDriveRelativeName)),
    };
    resolve(&bytes, page, &current).map_err(refused)
}

/// 問い合わせ `ask` のファイル `name` を開き、空でなければ読み込みを出して待ち、無いか空ならすぐ答える。
///
/// # 契約
/// - 拒む: `file_path` の拒む名前、無いの他の開けない理由 (途中の無い道筋、ディレクトリ、アクセスの拒否)、共有で開けないファイル、4 GiB を超えるファイル、kome の要求か待機を作れない (測っていない)、`respond` の拒むものは `api` の `Unsupported`。kome の失敗は `End`
/// - 後: 無いファイルと空のファイルはすぐ答えを書いて戻り値と最後のエラー。他はファイルを開いたまま読み込みを出し、問い合わせを覚えてスレッドを止める @test(sake::guests profile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 開いた後で止まる (ホストのファイルはプロセスの終わりに閉じる)
/// - 順序: ファイルの表に入れてから読み込みを出す @test(sake::guests profile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Ask, Va) -> Result<Reply, End>)]
fn start(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32, ask: Ask, out: Va) -> Result<Reply, End> {
    let path = file_path(ctx, api, name)?;
    let query = Query { api: called(crate::TABLES, api)?, ask, out, code_page: ctx.core().code_page };
    let data: &[u8] = match read_whole(ctx, &path, Writers::Allowed)? {
        Ok(Started::Reading(io, file)) => {
            ctx.dll_mut().profile_reads.insert(io, query);
            return Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Profile, answer: None }));
        }
        Ok(Started::Missing) => {
            let answered = respond(ctx, &query, None)?;
            ctx.set_last_error(answered.error)?;
            return Ok(Reply::Return(answered.value));
        }
        Ok(Started::Empty) => &[],
        Err(Unstarted::NoDirectory | Unstarted::Unopenable) => return Err(unsupported(api, Kernel32Case::ProfileFileUnopenable)),
        Err(Unstarted::Shared) => return Err(unsupported(api, Kernel32Case::ProfileFileShared)),
        Err(Unstarted::TooLarge) => return Err(unsupported(api, Kernel32Case::ProfileFileTooLarge)),
        Err(Unstarted::NoResources) => return Err(unsupported(api, Kernel32Case::ProfileNoSystemResources)),
    };
    let answered = respond(ctx, &query, Some(data))?;
    ctx.set_last_error(answered.error)?;
    Ok(Reply::Return(answered.value))
}

/// 入れ物 `out` (大きさ `size`) を確かめる。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, u32) -> Result<Va, End>)]
fn buffer(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, out: u32, size: u32) -> Result<Va, End> {
    if out == 0 {
        return Err(unsupported(api, Kernel32Case::ProfileNullBuffer));
    }
    if size == 0 {
        return Err(unsupported(api, Kernel32Case::ProfileZeroSize));
    }
    let out = Va::new(out);
    abi::probe(ctx.process(), ctx.env(), out, host_len(size), Access::Write).or_unsupported(api, Kernel32Case::ProfileBufferUnwritable)?;
    Ok(out)
}

/// GetPrivateProfileStringA。
///
/// # 契約
/// - 拒む: `buffer`・`read_label`・`read_text`・`start` の拒むものは `Unsupported`。kome の失敗は `End`
/// - 後: 測った規則の答え (モジュールの説明)。ファイルが在って空でなければ読み終えてから答える @test(sake::guests profile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Va, Va, DataLength, Va)) -> Result<Reply, End>)]
fn get_private_profile_string_a(ctx: &mut Ctx<'_, '_, Kernel32>, (section, key, default, out, size, file): (Va, Va, Va, Va, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "GetPrivateProfileStringA";
    let out = buffer(ctx, API, out.get(), size.0)?;
    let section = read_label(ctx, API, section.get())?;
    let key = read_label(ctx, API, key.get())?;
    let default = read_text(ctx, API, default.get())?.absent_default(Absent::Omitted);
    // 既定の値は後ろの空白だけを除く (guest/profile.golden の missing_trail)。前の空白と後ろのタブは測っていない。
    let end = default.iter().rposition(|unit| *unit != 0x20).map(|last| last.saturating_add(1)).absent(Absent::NotFound, 0);
    let kept = default.get(..end).absent_default(Absent::PastEnd);
    if matches!(kept.first(), Some(0x20 | 0x09)) || matches!(kept.last(), Some(0x09)) {
        return Err(unsupported(API, Kernel32Case::ProfileDefaultBlankUnmeasured));
    }
    let ask = Ask::Text { section, key, default: kept.to_vec(), size: size.0 };
    start(ctx, API, file.get(), ask, out)
}

/// GetPrivateProfileIntA。
///
/// # 契約
/// - 拒む: NULL の節か鍵 (測っていない)、`read_label`・`start` の拒むものは `Unsupported`。kome の失敗は `End`
/// - 後: 測った規則の数と最後のエラー (モジュールの説明)。ファイルが在って空でなければ読み終えてから答える @test(sake::guests profile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Number, Va)) -> Result<Reply, End>)]
fn get_private_profile_int_a(ctx: &mut Ctx<'_, '_, Kernel32>, (section, key, default, file): (Va, Va, Number, Va)) -> Result<Reply, End> {
    const API: &str = "GetPrivateProfileIntA";
    let section = read_label(ctx, API, section.get())?.ok_or_else(|| unsupported(API, Kernel32Case::ProfileNullName))?;
    let key = read_label(ctx, API, key.get())?.ok_or_else(|| unsupported(API, Kernel32Case::ProfileNullName))?;
    start(ctx, API, file.get(), Ask::Number { section, key, default: default.0 }, Va::new(0))
}

/// 名前の文字を既定の ANSI コードページのバイトにする。
fn bytes_of(units: &[u16], code_page: CodePage) -> Result<Vec<u8>, Kernel32Case> {
    ansi(units, code_page).ok_or(Kernel32Case::CharNotIn1252)
}

/// 測っていない形の、扱わない場合の名前。
pub(super) const fn case_of(refusal: Refusal) -> Kernel32Case {
    match refusal {
        Refusal::NulInFile => Kernel32Case::ProfileNulInFile,
        Refusal::BareLineFeed => Kernel32Case::ProfileBareLineFeed,
        Refusal::BareCarriageReturn => Kernel32Case::ProfileBareCarriageReturn,
        Refusal::IndentedComment => Kernel32Case::ProfileIndentedComment,
        Refusal::SectionUnclosed => Kernel32Case::ProfileSectionUnclosed,
        Refusal::SectionNameUnmeasured => Kernel32Case::ProfileSectionNameUnmeasured,
        Refusal::IndentedSection => Kernel32Case::ProfileIndentedSection,
        Refusal::LineBeforeSection => Kernel32Case::ProfileLineBeforeSection,
        Refusal::EmptyKey => Kernel32Case::ProfileEmptyKey,
        Refusal::NonAsciiCase => Kernel32Case::ProfileNonAsciiCase,
        Refusal::ZeroSize => Kernel32Case::ProfileZeroSize,
        Refusal::TruncatedNonAscii => Kernel32Case::ProfileTruncatedNonAscii,
        Refusal::EmptyList => Kernel32Case::ProfileEmptyList,
        Refusal::ListBufferUnder2 => Kernel32Case::ProfileListBufferUnder2,
        Refusal::SignedHex => Kernel32Case::ProfileSignedHex,
        Refusal::IntBaseUnmeasured => Kernel32Case::ProfileIntBaseUnmeasured,
        Refusal::IntOverflow => Kernel32Case::ProfileIntOverflow,
        Refusal::HexWithoutDigits => Kernel32Case::ProfileHexWithoutDigits,
        Refusal::SignWithoutDigits => Kernel32Case::ProfileSignWithoutDigits,
    }
}

/// 入れ物へ書いた答え。切らずに入れば最後のエラーは `fits`、切れば `short`。
fn told(fitted: Fitted, fits: WinError, short: WinError) -> Answer {
    let error = if fitted.whole { fits } else { short };
    Answer { answered: Answered { value: fitted.len, error }, bytes: fitted.bytes }
}

/// 決まった答えと、入れ物へ書くバイト。
struct Answer {
    /// 戻り値と最後のエラー。
    answered: Answered,
    /// 入れ物の先頭から書くバイト (GetPrivateProfileIntA は空)。
    bytes: Vec<u8>,
}

/// 節の並び `sections` (ファイルが無ければ `None`) で問い合わせ `ask` に答える。
///
/// # 契約
/// - 後: 測った規則の戻り値・最後のエラー・入れ物のバイト (モジュールの説明) @test(sake::guests profile::the_default_host_matches_windows)
fn answer(sections: Option<&[Section]>, ask: &Ask, code_page: CodePage) -> Result<Answer, Kernel32Case> {
    let found = |section: &[u16]| -> Result<Option<&Section>, Kernel32Case> { sections.map(|all| find_section(all, section)).absent(Absent::Omitted, Ok(None)).map_err(case_of) };
    let list = |names: Vec<&[u16]>, size: u32| -> Result<Answer, Kernel32Case> {
        let names = names.into_iter().map(|name| bytes_of(name, code_page)).collect::<Result<Vec<_>, _>>()?;
        Ok(told(fit_list(&names, size).map_err(case_of)?, WinError::SUCCESS, WinError::MORE_DATA))
    };
    match ask {
        Ask::Text { section: None, key: _, default: _, size } => {
            let Some(all) = sections else { return Err(Kernel32Case::ProfileSectionsOfMissingFile) };
            list(all.iter().map(|section| section.name.as_slice()).collect(), *size)
        }
        Ask::Text { section: Some(section), key, default, size } => {
            let section = found(section)?;
            let pair = match (section, key) {
                (Some(section), None) => return list(section.pairs.iter().map(|pair| pair.key.as_slice()).collect(), *size),
                (Some(section), Some(key)) => section.pair(key).map_err(case_of)?,
                (None, _) => None,
            };
            let (text, fits, short) = match pair {
                Some(pair) => (&pair.value, WinError::SUCCESS, WinError::MORE_DATA),
                None => (default, WinError::FILE_NOT_FOUND, WinError::FILE_NOT_FOUND),
            };
            Ok(told(fit_text(&bytes_of(text, code_page)?, *size).map_err(case_of)?, fits, short))
        }
        Ask::Number { section, key, default } => {
            let pair = match found(section)? {
                Some(section) => section.pair(key).map_err(case_of)?,
                None => None,
            };
            let answered = match pair {
                None => Answered { value: *default, error: WinError::FILE_NOT_FOUND },
                Some(pair) if pair.quoted => return Err(Kernel32Case::ProfileQuotedNumber),
                Some(pair) if pair.value.is_empty() => Answered { value: *default, error: WinError::SUCCESS },
                Some(pair) => Answered { value: parse_int(&pair.value).map_err(case_of)?, error: WinError::SUCCESS },
            };
            Ok(Answer { answered, bytes: Vec::new() })
        }
        // 書く問い合わせはここへ来ない ([`settled`] が先に分ける)。
        Ask::Write { .. } => Err(Kernel32Case::ProfileUnwritableText),
    }
}

/// ファイルの中身のバイトを節に分ける。
///
/// # 契約
/// - 拒む: Unicode の印 (UTF-16 か UTF-8 の BOM) で始まる中身、コードページで読めない列、`parse` の拒むものは `Unsupported` の種類
/// - 後: 既定の ANSI コードページで UTF-16 にした中身の `parse` @test(sake::guests profile::the_default_host_matches_windows)
fn sections_of(data: &[u8], code_page: CodePage) -> Result<Vec<Section>, Kernel32Case> {
    if data.starts_with(&[0xFF, 0xFE]) || data.starts_with(&[0xFE, 0xFF]) || data.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Err(Kernel32Case::ProfileUnicodeFile);
    }
    parse(&wide(data, code_page).ok_or(Kernel32Case::ProfileFileUnreadable)?).map_err(case_of)
}

/// 答えを入れ物へ書き、戻り値と最後のエラーにする。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Va, Answer) -> Result<Answered, End>)]
fn deliver(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, out: Va, answer: Answer) -> Result<Answered, End> {
    if !answer.bytes.is_empty() {
        abi::write_bytes(ctx.process(), ctx.env(), out, &answer.bytes).or_unsupported(api, Kernel32Case::ProfileBufferUnwritable)?;
    }
    Ok(answer.answered)
}

/// 問い合わせ `query` の、ファイルの中身 `data` (無ければ `None`) での答えを入れ物へ書く。
///
/// # 契約
/// - 拒む: `sections_of`・`answer`・`deliver` の拒むものは `Unsupported`。kome の失敗は `End`
/// - 後: 答えを書いた後の戻り値と最後のエラー @test(sake::guests profile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &Query, Option<&[u8]>) -> Result<Answered, End>)]
pub fn respond(ctx: &mut Ctx<'_, '_, Kernel32>, query: &Query, data: Option<&[u8]>) -> Result<Answered, End> {
    let sections = match data {
        Some(data) => Some(sections_of(data, query.code_page).map_err(|case| unsupported(query.api.name, case))?),
        None => None,
    };
    let reply = answer(sections.as_deref(), &query.ask, query.code_page).map_err(|case| unsupported(query.api.name, case))?;
    deliver(ctx, query.api.name, query.out, reply)
}

/// 読み込みが終端した。中身で問い合わせに答えて入れ物へ書き、ファイルを閉じて、答えを返す。
///
/// # 契約
/// - 拒む: 覚えていない要求は `End`。失敗や取消の終端、中身が短い (読む途中でファイルが変わった)、`respond` の拒むものは問い合わせの関数の `Unsupported`
/// - 後: 書いた答え (戻り値と最後のエラー)。ファイルは転送を終えて閉じる @test(sake::guests profile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 問い合わせを外した後で止まる
/// - 順序: 入れ物へ書いてからファイルを閉じる @test(sake::guests profile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Finished) -> Result<Answered, End>)]
pub(crate) fn settled(ctx: &mut Ctx<'_, '_, Kernel32>, finished: Finished<'_>) -> Result<Answered, End> {
    let Finished { io, file, outcome, data } = finished;
    if matches!(ctx.dll().profile_writes.get(&io), Some(Stage::Done)) {
        if !matches!(outcome, IoOutcome::Done { .. }) {
            return Err(unsupported("WritePrivateProfileStringA", Kernel32Case::ProfileWriteFailed));
        }
        let IoOutcome::Done { transferred } = outcome else { return Err(state("終端していない書き込み")) };
        let now = sake::win::kernel32::stat::file_time(ctx);
        let (_, core, env) = ctx.parts();
        core.files.finish_writing(file, sake::svc::files::Length { len: transferred, now }, env.host);
        return Ok(Answered { value: 1, error: WinError::SUCCESS });
    }
    let query = ctx.dll_mut().profile_reads.remove(&io).ok_or(state("問い合わせの無い初期化ファイルの読み込み"))?;
    let expected = ctx.core().files.length(file).ok_or(state("読んでいる初期化ファイルが表に無い"))?;
    if !matches!(outcome, IoOutcome::Done { .. }) {
        return Err(unsupported(query.api.name, Kernel32Case::ProfileReadFailed));
    }
    let Some(whole) = whole_bytes(outcome, expected, data)? else { return Err(unsupported(query.api.name, Kernel32Case::ProfileFileChanged)) };
    let transferred = expected;
    let answered = match (&query.ask, ctx.dll_mut().profile_writes.get_mut(&io)) {
        (Ask::Write { .. }, Some(Stage::Write { data, .. })) => {
            *data = crate::inifile::write::contents(&query, whole)?;
            Answered { value: 1, error: WinError::SUCCESS }
        }
        (Ask::Write { .. }, _) => return Err(state("続きの無い初期化ファイルの書き込み")),
        (Ask::Text { .. } | Ask::Number { .. }, _) => respond(ctx, &query, Some(whole))?,
    };
    let (_, core, env) = ctx.parts();
    core.files.finish_reading(file, transferred, env.host);
    Ok(answered)
}
