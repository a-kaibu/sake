//! 初期化ファイル (.ini) の関数: GetPrivateProfileStringA・GetPrivateProfileIntA (読む規則は下)、WritePrivateProfileStringA
//! (書く規則は [`write`])。
//!
//! Windows 実機 (808、guest/profile.golden) で測った規則:
//! - ファイルの名前に区切り (`\`・`/`) もドライブも無ければ Windows のディレクトリから探す (現在のディレクトリの
//!   ファイルは見つからない)。`.\名前` や完全な名前は CreateFileA と同じく読む。
//! - 行は CR LF で終わる (最後の行は終わりが無くてもよい)。`;` で始まる行は注釈、`=` の無い行は鍵でない。
//!   節の名前 (`[` と `]` の間)、鍵、値、引数の節と鍵の名前は前後の空白とタブを除く。値が同じ引用符 (`"` か `'`)
//!   で囲まれていれば外す (対にならない `"` は残す)。値は最初の `=` の後の全て。
//! - 節と鍵の名前は ASCII の大文字と小文字を区別しない。同じ名前の節は最初の一つだけを読み、同じ鍵は最初が勝つ。
//! - 答えた値は最後のエラーを 0 にする。既定の値を返すと (ファイルが在っても) ERROR_FILE_NOT_FOUND。既定の値は
//!   後ろの空白を除き、NULL なら空。入れ物に入らなければ `大きさ - 1` 文字と 0 を書いて `大きさ - 1` を返し、
//!   値なら ERROR_MORE_DATA、既定の値なら ERROR_FILE_NOT_FOUND。
//! - 鍵が NULL なら節の鍵 (重なりも含み、`=` の無い行と注釈は除く)、節が NULL なら全ての節の名前 (重なりも含む)
//!   を、それぞれ 0 で終えて並べ、最後にもう一つ 0 を置く。入れば最後の 0 を除いた長さで最後のエラーは 0、
//!   入らなければ `大きさ - 2` バイトまで並べて (名前の途中でも) 0 を二つ置き、`大きさ - 2` を返して ERROR_MORE_DATA。
//! - GetPrivateProfileIntA は値の符号 (`+`・`-`)、`0x` の 16 進、10 進の数字を数字でない文字まで読む
//!   (`42abc` は 42、数字の無い値は 0、4294967295 は 0xFFFFFFFF、負の数は 2 の補数)。空の値は既定の値で最後の
//!   エラーは 0、無ければ既定の値で ERROR_FILE_NOT_FOUND、在れば 0。
//!
//! 測っていない形 (Unicode のファイル、CR LF でない行の終わり、字下げした注釈や節、節の前の鍵、ASCII でない
//! 文字の大文字と小文字の照合、ASCII でない値を切ること、32 ビットを超える数、`0X`・`0o`・`0b` など) は
//! `Unsupported` で止める。

pub mod write;

use sake_num::{Absent, OrAbsent as _};
use sake::win::args::{DataLength, Number};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::host::HostPath;
use sake::win::{Pending, Reply, Whole, abi};
use sake::win::abi::Guest;
use sake::win::leaf::called;
use sake::win::api::{Api, api, unsupported};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::codepage::wide;
use crate::names::name_page;
use sake::win::kernel32::path::{PathError, decode, resolve};
use sake::win::kernel32::file::{Started, Unstarted, Writers, read_whole};
use sake_cpu::exec::Access;
use sake::win::kernel32::inifile::{Ask, Query, respond, trim};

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
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 開いた後で止まる (ホストのファイルはプロセスの終わりに閉じる)
/// - 順序: ファイルの表に入れてから読み込みを出す @test(sake::guests profile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読み書きするだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読むかファイルを開く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読むかファイルを開く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Number, Va)) -> Result<Reply, End>)]
fn get_private_profile_int_a(ctx: &mut Ctx<'_, '_, Kernel32>, (section, key, default, file): (Va, Va, Number, Va)) -> Result<Reply, End> {
    const API: &str = "GetPrivateProfileIntA";
    let section = read_label(ctx, API, section.get())?.ok_or_else(|| unsupported(API, Kernel32Case::ProfileNullName))?;
    let key = read_label(ctx, API, key.get())?.ok_or_else(|| unsupported(API, Kernel32Case::ProfileNullName))?;
    start(ctx, API, file.get(), Ask::Number { section, key, default: default.0 }, Va::new(0))
}
