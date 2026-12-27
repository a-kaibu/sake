//! 道筋の名前の長い形と短い形 (kernel32 の `GetLongPathNameA`・`GetLongPathNameW`・`GetShortPathNameA`・`GetShortPathNameW`)。
//!
//! Windows 実機 (guest/searchpath.golden の long・short) で測った。短い名前 (8.3 の別名) を作らないディスクなので:
//! - どちらも、在るファイルかディレクトリの名前だけを答える。書いた区切り・`.`・`..`・ドライブの綴りはそのまま残る。
//! - 長い形は、8.3 の形 (点は一つまでで、前が 8 単位、後が 3 単位まで。空白や記号を含んでもよい) をした部分だけを記憶域の綴りに直す。8.3 の形でない部分は、書いた大文字と小文字のまま残る。
//! - 短い形は、書いた名前のまま。

#[cfg(kani)]
mod proofs;

use sake_num::{Absent, OrAbsent as _};

use sake::end::End;
use sake::guest::Va;
use sake::host::HostPath;
use sake::text::{Wide, Wtf8};
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::DataLength;
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

use sake::win::kernel32::Kernel32;
use sake::win::kernel32::folders::{Chars, Out, read_text, write_name};
use sake::win::kernel32::look::kind_of;
use sake::win::kernel32::lookup::ansi;
use sake::win::kernel32::path::{COLON, DOT, PathError, ending_of, resolve_wide, separator, terminated};

/// 名前の長い形と短い形の関数。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "GetLongPathNameA", get_long_path_name_a),
    api!(Kernel32, "GetLongPathNameW", portable get_long_path_name_w),
    api!(Kernel32, "GetShortPathNameA", get_short_path_name_a),
    api!(Kernel32, "GetShortPathNameW", get_short_path_name_w),
];

/// 答える名前の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    /// 長い形。
    Long,
    /// 短い形。
    Short,
}

/// 名前の部分 `name` が 8.3 の形か。
///
/// # 契約
/// - 後: 8 単位までの空でない名前だけか、それに点と 3 単位までの空でない拡張子が続けば真 (点は一つまで。文字の種類は見ない) @kani(short_name_shapes) @test(sake::guests searchpath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
fn short_shaped(name: &[u16]) -> bool {
    let mut base = 0_usize;
    let mut extension = None;
    for &unit in name.iter().take(13) {
        if unit == DOT {
            if extension.is_some() {
                return false;
            }
            extension = Some(0_usize);
        } else {
            match extension.as_mut() {
                Some(count) => *count = count.saturating_add(1),
                None => base = base.saturating_add(1),
            }
        }
    }
    name.len() <= 12 && matches!(base, 1..=8) && extension.is_none_or(|count| matches!(count, 1..=3))
}

/// ディレクトリ `dir` の中の `name` (大文字と小文字を区別しない) の、記憶域の綴り。
///
/// # 契約
/// - 拒む: 並べられない記憶域の失敗なら `End`
/// - 後: 置かれた綴りの名前。無ければ `name` @test(sake::guests searchpath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記憶域の失敗
pub(crate) fn stored_name(ctx: &mut Ctx<'_, '_, Kernel32>, dir: &HostPath, name: &Wtf8) -> Result<Wtf8, End> {
    let wanted = HostPath::new(vec![name.clone()]).folded();
    let listed = ctx.env().host.list(dir).map_err(End::Host)?;
    Ok(listed.into_iter().map(|entry| entry.name).find(|entry| HostPath::new(vec![entry.clone()]).folded() == wanted).absent_with(Absent::NotFound, || name.clone()))
}

/// 在る名前 `name` の長い形。
///
/// # 契約
/// - 拒む: 記憶域の失敗なら `End`
/// - 後: 区切り・`.`・`..`・ドライブと 8.3 の形でない部分は書いたまま、8.3 の形の部分は記憶域の綴り @test(sake::guests searchpath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記憶域の失敗
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &[u16]) -> Result<Vec<u16>, End>)]
fn long_name(ctx: &mut Ctx<'_, '_, Kernel32>, name: &[u16]) -> Result<Vec<u16>, End> {
    let drive = if name.get(1) == Some(&COLON) { 2 } else { 0 };
    let mut out = name.get(..drive).absent_default(Absent::PastEnd).to_vec();
    let rest = name.get(drive..).absent_default(Absent::PastEnd);
    let rooted = rest.first().is_some_and(|unit| separator(*unit));
    let mut dir: Vec<Wtf8> = if rooted { Vec::new() } else { ctx.dll().current_dir.parts().to_vec() };
    let mut left = rest;
    while !left.is_empty() {
        let length = left.iter().take_while(|unit| !separator(**unit)).count();
        let (part, after) = left.split_at_checked(length).absent(Absent::PastEnd, (left, &[]));
        let (ending, next) = after.split_at_checked(1).absent(Absent::PastEnd, (&[], &[]));
        left = next;
        if part == [DOT, DOT] {
            dir.pop();
            out.extend_from_slice(part);
        } else if part.is_empty() || part == [DOT] {
            out.extend_from_slice(part);
        } else {
            let written = Wtf8::from_units(part);
            let shown = if short_shaped(part) { stored_name(ctx, &HostPath::new(dir.clone()), &written)? } else { written };
            out.extend(shown.to_units());
            dir.push(shown);
        }
        out.extend_from_slice(ending);
    }
    Ok(out)
}

/// 関数 `api` の、名前 `name` の `form` の形を `out` へ書く手順。
///
/// # 契約
/// - 拒む: [`read_text`]・[`resolve_wide`]・[`kind_of`]・[`write_name`] の拒むもの
/// - 後: NULL の名前は 0 と ERROR_INVALID_PARAMETER、使えない名前と無い名前はそのエラーで 0 (無いドライブは ERROR_PATH_NOT_FOUND)。在れば [`write_name`] で形の名前を書く @test(sake::guests searchpath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, Form, u32, Out) -> Result<Reply, End>)]
fn answer(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, form: Form, name: u32, out: Out) -> Result<Reply, End> {
    if name == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let text = match read_text(ctx, api, name, chars)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    let path = match resolve_wide(&text, &ctx.dll().current_dir) {
        Ok(path) => path,
        Err(PathError::Guest(error)) => return ctx.fail(error, 0),
        Err(PathError::Unsupported(Kernel32Case::DriveOtherThanC)) => return ctx.fail(WinError::PATH_NOT_FOUND, 0),
        Err(PathError::Unsupported(case)) => return Err(unsupported(api, case)),
    };
    if let Err(error) = kind_of(ctx, &path, ending_of(text.units()))? {
        return ctx.fail(error, 0);
    }
    let shown = match form {
        Form::Long => Wide::new(long_name(ctx, text.units())?),
        Form::Short => text,
    };
    let (bytes, length) = match chars {
        Chars::Wide => (terminated(shown.units()), shown.units().len()),
        Chars::Ansi => {
            let bytes = ansi(ctx, api, shown.units())?;
            let length = bytes.len().saturating_sub(1);
            (bytes, length)
        }
    };
    write_name(ctx, api, out, length, &bytes)
}

/// `GetLongPathNameA(名前, 入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: [`answer`] の拒むもの
/// - 後: 長い形の [`answer`] の答え @test(sake::guests searchpath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, DataLength)) -> Result<Reply, End>)]
fn get_long_path_name_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name, buffer, size): (Va, Va, DataLength)) -> Result<Reply, End> {
    answer(ctx, "GetLongPathNameA", Chars::Ansi, Form::Long, name.get(), Out { buffer: buffer.get(), size: size.0 })
}

/// `GetLongPathNameW(名前, 入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: [`answer`] の拒むもの
/// - 後: 長い形の [`answer`] の答え @test(sake::guests searchpath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, DataLength)) -> Result<Reply, End>)]
fn get_long_path_name_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name, buffer, size): (Va, Va, DataLength)) -> Result<Reply, End> {
    answer(ctx, "GetLongPathNameW", Chars::Wide, Form::Long, name.get(), Out { buffer: buffer.get(), size: size.0 })
}

/// `GetShortPathNameA(名前, 入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: [`answer`] の拒むもの
/// - 後: 短い形の [`answer`] の答え @test(sake::guests searchpath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, DataLength)) -> Result<Reply, End>)]
fn get_short_path_name_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name, buffer, size): (Va, Va, DataLength)) -> Result<Reply, End> {
    answer(ctx, "GetShortPathNameA", Chars::Ansi, Form::Short, name.get(), Out { buffer: buffer.get(), size: size.0 })
}

/// `GetShortPathNameW(名前, 入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: [`answer`] の拒むもの
/// - 後: 短い形の [`answer`] の答え @test(sake::guests searchpath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, DataLength)) -> Result<Reply, End>)]
fn get_short_path_name_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name, buffer, size): (Va, Va, DataLength)) -> Result<Reply, End> {
    answer(ctx, "GetShortPathNameW", Chars::Wide, Form::Short, name.get(), Out { buffer: buffer.get(), size: size.0 })
}
