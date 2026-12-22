//! 一時ファイルの名前 (kernel32 の `GetTempFileNameA`)。
//!
//! 全て Windows 実機 (guest/tmpname.golden) で測った:
//! - 名前はディレクトリの名前 (区切りで終わらなければ `\` を足す)、接頭辞の先頭の 3 文字、番号の 16 進の大文字 (0 を
//!   詰めない)、`.tmp` を並べる。
//! - 0 でない番号は下位 16 ビットを使い、ファイルを作らずにその番号を返す。最後のエラーは変えない。
//! - 番号 0 は GetTickCount の下位 16 ビットから始め (0 は失敗の答えなので 1 にする)、同じ名前のファイルがあれば一つずつ増やして、無い名前のファイルを
//!   作って閉じ、その番号を返す。最後のエラーは 0。
//! - 無いディレクトリは 0 と ERROR_DIRECTORY で、名前を書かない。

#[cfg(kani)]
mod proofs;

use crate::win::cases::Kernel32Case;
use crate::win::api::{Api, api, unsupported};
use crate::win::error::WinError;
use crate::win::kernel32::folders::read_name;
use crate::win::kernel32::fullpath::name_error;
use crate::win::kernel32::names::{NamePage, name_page};
use crate::win::kernel32::path::{PathError, answer_units, decode, resolve};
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
pub static APIS: [Api; 1] = [
    api!(Kernel32, "GetTempFileNameA", get_temp_file_name_a),
];

/// 名前の拡張子。
const EXTENSION: &[u8] = b".tmp";
/// 接頭辞から使う文字の数。
const PREFIX_CHARS: usize = 3;

/// ディレクトリの名前 `dir`、接頭辞 `prefix` (先頭の 3 文字を使う)、番号 `number` の一時ファイルの名前。
///
/// # 契約
/// - 後: `dir`、区切りで終わらなければ `\`、`prefix` の先頭の 3 バイト、`number` の 16 進の大文字 (0 を詰めない)、`.tmp` を並べたもの @test(sake::guests tmpname::the_default_host_matches_windows) @kani(temp_name_shape)
///
/// 篩型で絞らない: 名前はどの長さでも (並べるだけ)
#[flux_rs::sig(fn(&[u8], &[u8], u16) -> Vec<u8>)]
fn temp_name(dir: &[u8], prefix: &[u8], number: u16) -> Vec<u8> {
    const DIGITS: &[u8; 16] = b"0123456789ABCDEF";
    let mut name = dir.to_vec();
    if !matches!(dir.last(), Some(b'\\' | b'/')) {
        name.push(b'\\');
    }
    name.extend(prefix.iter().take(PREFIX_CHARS));
    let hex = [12u32, 8, 4, 0].map(|shift| {
        let digit = usize::from(number.wrapping_shr(shift) & 0xF);
        DIGITS.get(digit).copied().unwrap_or(b'0')
    });
    let digits: &[u8] = match number {
        0..=0xF => &hex[3..],
        0x10..=0xFF => &hex[2..],
        0x100..=0xFFF => &hex[1..],
        _ => &hex,
    };
    name.extend_from_slice(digits);
    name.extend_from_slice(EXTENSION);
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

/// GetTempFileNameA のディレクトリか作る名前 `name` をホストの道にする。
///
/// # 契約
/// - 拒む: 実機で測っていない名前の形と、`resolve` の扱わない名前は `Unsupported`
/// - 後: ホストの道
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 名前はどのバイト列でも (道にするだけ)
#[flux_rs::spec(fn(&[u8], NamePage, &crate::host::HostPath) -> Result<crate::host::HostPath, End>)]
fn temp_path(name: &[u8], page: NamePage, current: &crate::host::HostPath) -> Result<crate::host::HostPath, End> {
    const API: &str = "GetTempFileNameA";
    match resolve(name, page, current) {
        Ok(path) => Ok(path),
        Err(PathError::Guest(_)) => Err(unsupported(API, Kernel32Case::UnmeasuredTempDirectoryName)),
        Err(PathError::Unsupported(case)) => Err(unsupported(API, case)),
    }
}

/// `GetTempFileNameA(ディレクトリ, 接頭辞, 番号, 入れ物)`。
///
/// # 契約
/// - 拒む: NULL・読めないディレクトリか接頭辞、ASCII でない接頭辞、`resolve` の拒む名前、ファイルを指すディレクトリの名前、下位 16 ビットが 0 の 0 でない番号、全ての番号の名前がある、無い・ある以外の記憶域の失敗 (Windows で測っていない) は `End`。書けない入れ物は access violation
/// - 後: 無いディレクトリは 0 と ERROR_DIRECTORY で名前を書かない。0 でない番号は [`temp_name`] の名前と 0 を書いて番号の下位 16 ビットを返す (ファイルを作らず、最後のエラーは変えない)。番号 0 は時刻の下位 16 ビットから一つずつ増やし (0 は [`usable_number`] で飛ばす)、名前のファイルが無い最初の番号でファイルを作って閉じ、名前と 0 を書いてその番号を返し、最後のエラーは 0 @test(sake::guests tmpname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを作った後で名前を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn get_temp_file_name_a(ctx: &mut Ctx<'_, '_, Kernel32>, (dir, prefix, unique, buffer): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetTempFileNameA";
    let at = ctx.at();
    let dir = match read_name(ctx.process(), ctx.env(), at, API, dir)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let prefix = match read_name(ctx.process(), ctx.env(), at, API, prefix)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    if !prefix.is_ascii() {
        return Err(unsupported(API, Kernel32Case::NonAsciiTempPrefix));
    }
    let page = name_page(ctx);
    let path = temp_path(&dir, page, &ctx.dll().current_dir)?;
    match ctx.env().host.open(&path, OpenHow { read: true, write: false, create: Create::Never, truncate: false }) {
        Err(StorageError::IsDirectory) => {}
        Err(StorageError::NotFound | StorageError::PathNotFound) => return ctx.fail(WinError::DIRECTORY, 0),
        Ok(opened) => {
            ctx.env().host.close(opened.file);
            return Err(unsupported(API, Kernel32Case::TempDirectoryIsFile));
        }
        Err(error @ (StorageError::AccessDenied | StorageError::AlreadyExists | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed)) => return Err(End::Host(error)),
    }
    let number = if unique == 0 {
        let mut number = first_number(tick_count_millis(ctx.now()));
        let mut found = None;
        for _ in 0..u16::MAX {
            number = usable_number(number);
            let file = temp_path(&temp_name(&dir, &prefix, number), page, &ctx.dll().current_dir)?;
            match ctx.env().host.open(&file, OpenHow { read: false, write: true, create: Create::New, truncate: false }) {
                Ok(opened) => {
                    ctx.env().host.close(opened.file);
                    let now = file_time(ctx);
                    let (_, core, env) = ctx.parts();
                    core.files.stamps().born(file.folded(), Entry::File, now);
                    notify::created(core, env, &file.folded(), Kinds::FILE_NAME, Kinds::NONE)?;
                    found = Some(number);
                    break;
                }
                Err(StorageError::AlreadyExists) => number = number.wrapping_add(1),
                Err(error @ (StorageError::NotFound | StorageError::PathNotFound | StorageError::AccessDenied | StorageError::IsDirectory | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed)) => return Err(End::Host(error)),
            }
        }
        let Some(found) = found else { return Err(unsupported(API, Kernel32Case::EveryTempNameTaken)) };
        found
    } else {
        let [low, high, ..] = unique.to_le_bytes();
        let number = u16::from_le_bytes([low, high]);
        if number == 0 {
            return Err(unsupported(API, Kernel32Case::TempNumberLowZero));
        }
        number
    };
    // 受け取った名前を OEM で読んでも、返す名前は ANSI。
    let shown = decode(&dir, page).and_then(|units| answer_units(&units, page.answers())).map_err(|error| name_error(API, error))?;
    let mut bytes = temp_name(&shown, &prefix, number);
    bytes.push(0);
    if let Err(reply) = ctx.write_or_raise(Va::new(buffer), &bytes)? {
        return Ok(reply);
    }
    if unique == 0 {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(u32::from(number)))
}

#[cfg(test)]
mod tests {
    use super::temp_name;

    #[test]
    fn every_temp_number_uses_short_uppercase_hex() {
        for number in 0..=u16::MAX {
            let expected = format!("C:\\T\\abc{number:X}.tmp");
            for dir in [b"C:\\T".as_slice(), b"C:\\T\\".as_slice()] {
                assert_eq!(temp_name(dir, b"abcd", number), expected.as_bytes());
            }
        }
    }
}
