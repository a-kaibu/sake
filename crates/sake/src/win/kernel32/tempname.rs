//! 一時ファイルの名前 (kernel32 の `GetTempFileNameA`・`GetTempFileNameW`)。
//!
//! 全て Windows 実機 (guest/tmpname.golden、W 版は guest/searchpath.golden の temporary) で測った:
//! - 名前はディレクトリの名前 (区切りで終わらなければ `\` を足す)、接頭辞の先頭の 3 文字、番号の 16 進の大文字 (0 を
//!   詰めない)、`.tmp` を並べる。
//! - 0 でない番号は下位 16 ビットを使い、ファイルを作らずにその番号を返す。最後のエラーは変えない。
//! - 番号 0 は GetTickCount の下位 16 ビットから始め (0 は失敗の答えなので 1 にする)、同じ名前のファイルがあれば一つずつ増やして、無い名前のファイルを
//!   作って閉じ、その番号を返す。最後のエラーは 0。
//! - 無いディレクトリと、ファイルや使えない名前は 0 と ERROR_DIRECTORY で、A 版は名前を書かず、W 版は渡したディレクトリの名前を書く。

#[cfg(kani)]
mod proofs;

use crate::win::cases::Kernel32Case;
use crate::win::api::{Api, api, unsupported};
use crate::win::error::WinError;
use crate::text::Wide;
use crate::win::kernel32::folders::{Chars, read_text};
use crate::win::kernel32::lookup::ansi;
use crate::win::kernel32::path::{BACKSLASH, PathError, resolve_wide, separator, terminated};
use crate::win::winmm::timer::tick_count_millis;
use crate::win::Reply;
use crate::end::End;
use crate::guest::Va;
use crate::host::{Create, OpenHow, StorageError};
use crate::svc::stamps::Entry;
use crate::win::ctx::Ctx;
use crate::svc::watches::Kinds;
use crate::win::kernel32::{Kernel32, notify};
use crate::win::kernel32::stat::file_time;

/// 一時ファイルの名前の関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "GetTempFileNameA", get_temp_file_name_a),
    api!(Kernel32, "GetTempFileNameW", get_temp_file_name_w),
];

/// 名前の拡張子。
const EXTENSION: [u16; 4] = [0x2E, 0x74, 0x6D, 0x70];
/// 接頭辞から使う文字の数。
const PREFIX_CHARS: usize = 3;

/// ディレクトリの名前 `dir`、接頭辞 `prefix` (先頭の 3 文字を使う)、番号 `number` の一時ファイルの名前。
///
/// # 契約
/// - 後: `dir`、区切りで終わらなければ `\`、`prefix` の先頭の 3 単位、`number` の 16 進の大文字 (0 を詰めない)、`.tmp` を並べたもの @test(sake::guests tmpname::the_default_host_matches_windows) @kani(temp_name_shape)
///
/// 篩型で絞らない: 名前はどの長さでも (並べるだけ)
#[flux_rs::sig(fn(&[u16], &[u16], u16) -> Vec<u16>)]
fn temp_name(dir: &[u16], prefix: &[u16], number: u16) -> Vec<u16> {
    let mut name = dir.to_vec();
    if !dir.last().is_some_and(|unit| separator(*unit)) {
        name.push(BACKSLASH);
    }
    name.extend(prefix.iter().take(PREFIX_CHARS));
    let hex = [12u32, 8, 4, 0].map(|shift| {
        let digit = number.wrapping_shr(shift) & 0xF;
        if digit < 10 { digit.wrapping_add(0x30) } else { digit.wrapping_add(0x37) }
    });
    let digits: &[u16] = match number {
        0..=0xF => &hex[3..],
        0x10..=0xFF => &hex[2..],
        0x100..=0xFFF => &hex[1..],
        _ => &hex,
    };
    name.extend_from_slice(digits);
    name.extend_from_slice(&EXTENSION);
    name
}

/// 番号 0 のときの最初の番号 (GetTickCount の下位 16 ビット)。
///
/// # 契約
/// - 後: ミリ秒 `millis` の下位 16 ビット
///
/// 篩型で絞らない: 時刻はどの値でも (下位を取るだけ)
#[flux_rs::sig(fn(u64) -> u16)]
const fn first_number(millis: u64) -> u16 {
    let [low, high, ..] = millis.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// 番号 0 の探し方で使う番号: 0 は関数の失敗を表す答えなので、0 なら 1 にする (Windows の GetTempFileName の約束: 成功は
/// 使った番号を返し、失敗は 0 を返す)。
///
/// # 契約
/// - 後: `number` が 0 なら 1、他はそのまま @kani(temp_name_shape)
///
/// 篩型で絞らない: 番号はどの値でも (0 だけを避ける)
#[flux_rs::sig(fn(u16) -> u16{v: v != 0})]
const fn usable_number(number: u16) -> u16 {
    if number == 0 { 1 } else { number }
}

/// 関数 `api` のディレクトリか作る名前 `name` をホストの道にする。
///
/// # 契約
/// - 拒む: 実機で測っていない名前の形と、`resolve_wide` の扱わない名前は `Unsupported`
/// - 後: ホストの道
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 名前はどの並びでも (道にするだけ)
#[flux_rs::spec(fn(&str, &[u16], &crate::host::HostPath) -> Result<crate::host::HostPath, End>)]
fn temp_path(api: &'static str, name: &[u16], current: &crate::host::HostPath) -> Result<crate::host::HostPath, End> {
    match resolve_wide(&Wide::new(name.to_vec()), current) {
        Ok(path) => Ok(path),
        Err(PathError::Guest(_)) => Err(unsupported(api, Kernel32Case::UnmeasuredTempDirectoryName)),
        Err(PathError::Unsupported(case)) => Err(unsupported(api, case)),
    }
}

/// GetTempFileNameA・GetTempFileNameW の手順。
///
/// # 契約
/// - 拒む: NULL・読めないディレクトリか接頭辞、A 版の ASCII でない接頭辞、`resolve_wide` の拒む名前、全ての番号の名前がある、無い・ある以外の記憶域の失敗 (Windows で測っていない) は `End`。書けない入れ物は access violation
/// - 後: 無いディレクトリ・ファイルの名前・使えない名前は 0 と ERROR_DIRECTORY で、A 版は何も書かず W 版は渡したディレクトリの名前を書く。空のディレクトリの名前は現在のドライブの根で、最後のエラーを ERROR_PATH_NOT_FOUND にする。下位 16 ビットが 0 でない番号は [`temp_name`] の名前と 0 を書いて番号の下位 16 ビットを返す (ファイルを作らず、最後のエラーは変えない)。下位 16 ビットが 0 の番号は時刻の下位 16 ビットから一つずつ増やし (0 は [`usable_number`] で飛ばす)、名前のファイルが無い最初の番号でファイルを作って閉じ、名前と 0 を書いてその番号を返し、最後のエラーは 0 @test(sake::guests tmpname::the_default_host_matches_windows) @test(sake::guests searchpath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを作った後で名前を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn temp_file_name(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, (dir, prefix, unique, buffer): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let dir = match read_text(ctx, api, dir, chars)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    // W 版は接頭辞を読む前に、渡したディレクトリを入れ物へ写す (guest/rawptrk.golden の GetTempFileNameW.prefix)。
    if chars == Chars::Wide && let Err(reply) = ctx.write_or_raise(Va::new(buffer), &terminated(dir.units()))? {
        return Ok(reply);
    }
    let prefix = match read_text(ctx, api, prefix, chars)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    if chars == Chars::Ansi && prefix.units().iter().any(|unit| *unit >= 0x80) {
        return Err(unsupported(api, Kernel32Case::NonAsciiTempPrefix));
    }
    let empty = dir.units().is_empty();
    let place: &[u16] = if empty { &[BACKSLASH] } else { dir.units() };
    let path = match resolve_wide(&Wide::new(place.to_vec()), &ctx.dll().current_dir) {
        Ok(path) => path,
        Err(PathError::Guest(_)) => return ctx.fail(WinError::DIRECTORY, 0),
        Err(PathError::Unsupported(case)) => return Err(unsupported(api, case)),
    };
    match ctx.env().host.open(&path, OpenHow { read: true, write: false, create: Create::Never, truncate: false }) {
        Err(StorageError::IsDirectory) => {}
        Err(StorageError::NotFound | StorageError::PathNotFound) => return ctx.fail(WinError::DIRECTORY, 0),
        Ok(opened) => {
            ctx.env().host.close(opened.file);
            return ctx.fail(WinError::DIRECTORY, 0);
        }
        Err(error @ (StorageError::AccessDenied | StorageError::AlreadyExists | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed)) => return Err(End::Host(error)),
    }
    let [low, high, ..] = unique.to_le_bytes();
    let number = u16::from_le_bytes([low, high]);
    let search = number == 0;
    let (number, name) = if search {
        let mut number = first_number(tick_count_millis(ctx.now()));
        let mut found = None;
        for _ in 0..u16::MAX {
            number = usable_number(number);
            let name = temp_name(dir.units(), prefix.units(), number);
            let file = temp_path(api, &name, &ctx.dll().current_dir)?;
            match ctx.env().host.open(&file, OpenHow { read: false, write: true, create: Create::New, truncate: false }) {
                Ok(opened) => {
                    ctx.env().host.close(opened.file);
                    let now = file_time(ctx);
                    let (_, core, env) = ctx.parts();
                    core.files.stamps().born(file.folded(), Entry::File, now);
                    notify::created(core, env, &file.folded(), Kinds::FILE_NAME, Kinds::NONE)?;
                    found = Some((number, name));
                    break;
                }
                Err(StorageError::AlreadyExists) => number = number.wrapping_add(1),
                Err(error @ (StorageError::NotFound | StorageError::PathNotFound | StorageError::AccessDenied | StorageError::IsDirectory | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed)) => return Err(End::Host(error)),
            }
        }
        let Some(found) = found else { return Err(unsupported(api, Kernel32Case::EveryTempNameTaken)) };
        found
    } else {
        (number, temp_name(dir.units(), prefix.units(), number))
    };
    let bytes = match chars {
        Chars::Ansi => ansi(ctx, api, &name)?,
        Chars::Wide => terminated(&name),
    };
    if let Err(reply) = ctx.write_or_raise(Va::new(buffer), &bytes)? {
        return Ok(reply);
    }
    if search {
        ctx.set_last_error(WinError::SUCCESS)?;
    } else if empty {
        ctx.set_last_error(WinError::PATH_NOT_FOUND)?;
    }
    Ok(Reply::Return(u32::from(number)))
}

/// `GetTempFileNameA(ディレクトリ, 接頭辞, 番号, 入れ物)`。
///
/// # 契約
/// - 拒む: [`temp_file_name`] の拒むもの
/// - 後: [`temp_file_name`] の答え @test(sake::guests tmpname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを作った後で名前を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn get_temp_file_name_a(ctx: &mut Ctx<'_, '_, Kernel32>, args: (u32, u32, u32, u32)) -> Result<Reply, End> {
    temp_file_name(ctx, "GetTempFileNameA", Chars::Ansi, args)
}

/// `GetTempFileNameW(ディレクトリ, 接頭辞, 番号, 入れ物)`。
///
/// # 契約
/// - 拒む: [`temp_file_name`] の拒むもの
/// - 後: [`temp_file_name`] の答え @test(sake::guests searchpath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを作った後で名前を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn get_temp_file_name_w(ctx: &mut Ctx<'_, '_, Kernel32>, args: (u32, u32, u32, u32)) -> Result<Reply, End> {
    temp_file_name(ctx, "GetTempFileNameW", Chars::Wide, args)
}

#[cfg(test)]
mod tests {
    use super::temp_name;

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn every_temp_number_uses_short_uppercase_hex() {
        for number in 0..=u16::MAX {
            let expected = format!("C:\\T\\abc{number:X}.tmp");
            for dir in ["C:\\T", "C:\\T\\"] {
                assert_eq!(temp_name(&units(dir), &units("abcd"), number), units(&expected));
            }
        }
    }
}
