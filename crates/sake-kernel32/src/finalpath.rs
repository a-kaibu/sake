//! 開いたファイルとディレクトリの、ディスクの上の名前 (kernel32 の `GetFinalPathNameByHandleA`・`GetFinalPathNameByHandleW`)。
//!
//! Windows 実機との照合は guest/finalpath.golden。名前は `\\?\C:\` の形で、各々の部分は開いたときに書いた綴りでなく、
//! 置かれた綴り。

use sake::end::End;
use sake::guest::Va;
use sake::host::HostPath;
use sake::text::Wtf8;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{DataLength, Flags};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::{Handle, Object};
use sake::win::state;

use sake::win::kernel32::Kernel32;
use sake::win::kernel32::folders::{Chars, Out, write_name};
use crate::longname::stored_name;
use sake::win::kernel32::lookup::ansi;
use sake::win::kernel32::path::{current_units, terminated};

/// 開いたものの名前の関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "GetFinalPathNameByHandleA", get_final_path_name_by_handle_a),
    api!(Kernel32, "GetFinalPathNameByHandleW", portable get_final_path_name_by_handle_w),
];

/// GetFinalPathNameByHandle が答えに使う旗 (他の旗は見ない、guest/finalpath.golden の flags)。
const SEEN_FLAGS: u32 = 0xF;
/// VOLUME_NAME_GUID
const VOLUME_NAME_GUID: u32 = 1;
/// VOLUME_NAME_NT
const VOLUME_NAME_NT: u32 = 2;
/// VOLUME_NAME_NONE
const VOLUME_NAME_NONE: u32 = 4;
/// FILE_NAME_OPENED
const FILE_NAME_OPENED: u32 = 8;

/// 名前の頭に付ける形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Volume {
    /// `\\?\C:` (VOLUME_NAME_DOS)。
    Dos,
    /// 無し (VOLUME_NAME_NONE)。
    None,
}

/// 旗 `flags` の頭の形。`Ok(None)` は測れないボリュームの名前 (GUID と NT の形)。
///
/// # 契約
/// - 後: ボリュームの形の旗が二つ以上なら ERROR_INVALID_PARAMETER、GUID と NT の形は None、他は頭の形 (下の 4 ビットより上は見ない) @test(final_path_flags_choose_the_volume_form)
pub(crate) const fn volume_of(flags: u32) -> Result<Option<Volume>, WinError> {
    match flags & SEEN_FLAGS & !FILE_NAME_OPENED {
        0 => Ok(Some(Volume::Dos)),
        VOLUME_NAME_NONE => Ok(Some(Volume::None)),
        VOLUME_NAME_GUID | VOLUME_NAME_NT => Ok(None),
        _ => Err(WinError::INVALID_PARAMETER),
    }
}

/// ハンドル `handle` の指すファイルかディレクトリの道筋の、置かれた綴り。
///
/// # 契約
/// - 拒む: ハンドルの指すものが無い `state` の失敗と、記憶域の失敗は `End`
/// - 後: ファイルとディレクトリは道筋、パイプと標準の出力は ERROR_BAD_PATHNAME、NUL は `Unsupported`、他と無効なハンドルは ERROR_INVALID_HANDLE @test(sake::guests finalpath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記憶域の失敗
fn stored_path(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: Handle) -> Result<Result<HostPath, WinError>, End> {
    let folded = match ctx.core().handles.get(handle) {
        Some(Object::File(key)) => ctx.core().files.path(key).ok_or(state("ハンドルの指すファイルが無い"))?.clone(),
        Some(Object::Directory(key)) => ctx.core().files.directory(key).ok_or(state("ハンドルの指すディレクトリが無い"))?.path().clone(),
        // 標準の出力は受け取る側のあるパイプ (GetFileType と同じ)。
        Some(Object::Pipe(_) | Object::ConsoleOutput(_)) => return Ok(Err(WinError::BAD_PATHNAME)),
        Some(Object::Null) => return Err(unsupported(api, Kernel32Case::FinalPathNullDevice)),
        Some(
            Object::Event(_) | Object::Thread(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Key(..) | Object::Process(_) | Object::Timer(_) | Object::Change(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Section(..) | Object::Port(_) | Object::Desktop | Object::Station | Object::Socket(_) | Object::Snapshot(_),
        )
        | None => return Ok(Err(WinError::INVALID_HANDLE)),
    };
    let mut stored: Vec<Wtf8> = Vec::new();
    for part in folded.parts() {
        let name = stored_name(ctx, &HostPath::new(stored.clone()), part)?;
        stored.push(name);
    }
    Ok(Ok(HostPath::new(stored)))
}

/// `GetFinalPathNameByHandle(ファイル, 入れ物, 大きさ, 旗)` の共通の手順。
///
/// # 契約
/// - 拒む: GUID と NT の形の名前、NULL の入れ物と 0 でない大きさは `Unsupported`
/// - 後: 収まれば名前を書いて長さ。収まらなければ何も書かず、W は終わりの 0 を含めた長さと ERROR_NOT_ENOUGH_MEMORY、A は名前の長さ。ハンドルと旗の誤りはそのエラーで 0 @test(sake::guests finalpath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, Handle, Out, u32) -> Result<Reply, End>)]
fn answer(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, handle: Handle, out: Out, flags: u32) -> Result<Reply, End> {
    let volume = match volume_of(flags) {
        Ok(Some(volume)) => volume,
        Ok(None) => return Err(unsupported(api, Kernel32Case::FinalPathVolumeName)),
        Err(error) => return ctx.fail(error, 0),
    };
    let path = match stored_path(ctx, api, handle)? {
        Ok(path) => path,
        Err(error) => return ctx.fail(error, 0),
    };
    let text = current_units(&path);
    let units: Vec<u16> = match volume {
        Volume::Dos => r"\\?\".encode_utf16().chain(text).collect(),
        Volume::None => text.into_iter().skip(2).collect(),
    };
    match chars {
        Chars::Wide => {
            // 収まらなければ ERROR_NOT_ENOUGH_MEMORY。収まれば VOLUME_NAME_DOS は 0 にし、VOLUME_NAME_NONE は変えない
            // (guest/finalpath.golden の sizes・flags)。
            if out.size <= length_of(units.len())? {
                ctx.set_last_error(WinError::NOT_ENOUGH_MEMORY)?;
            } else if volume == Volume::Dos {
                ctx.set_last_error(WinError::SUCCESS)?;
            }
            write_name(ctx, api, out, units.len(), &terminated(&units))
        }
        Chars::Ansi => {
            // A 版は収まらなくても名前の長さ (終わりの 0 を含まない) を返し、何も書かない (guest/finalpath.golden の ansi)。
            let bytes = ansi(ctx, api, &units)?;
            let length = length_of(bytes.len().saturating_sub(1))?;
            if volume == Volume::Dos {
                ctx.set_last_error(WinError::SUCCESS)?;
            }
            if out.size > length {
                write_name(ctx, api, out, bytes.len().saturating_sub(1), &bytes)
            } else {
                Ok(Reply::Return(length))
            }
        }
    }
}

/// 名前の長さ `length` の、入れ物の大きさと比べる形。
fn length_of(length: usize) -> Result<u32, End> {
    u32::try_from(length).map_err(|_| state("道筋の名前の長さ"))
}

/// `GetFinalPathNameByHandleA(ファイル, 入れ物, 大きさ, 旗)`。
///
/// # 契約
/// - 拒む: [`answer`] の拒むもの
/// - 後: A の名前の [`answer`] の答え @test(sake::guests finalpath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, DataLength, Flags)) -> Result<Reply, End>)]
fn get_final_path_name_by_handle_a(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, buffer, size, flags): (Handle, Va, DataLength, Flags)) -> Result<Reply, End> {
    answer(ctx, "GetFinalPathNameByHandleA", Chars::Ansi, handle, Out { buffer: buffer.get(), size: size.0 }, flags.0)
}

/// `GetFinalPathNameByHandleW(ファイル, 入れ物, 大きさ, 旗)`。
///
/// # 契約
/// - 拒む: [`answer`] の拒むもの
/// - 後: W の名前の [`answer`] の答え @test(sake::guests finalpath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, DataLength, Flags)) -> Result<Reply, End>)]
fn get_final_path_name_by_handle_w(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, buffer, size, flags): (Handle, Va, DataLength, Flags)) -> Result<Reply, End> {
    answer(ctx, "GetFinalPathNameByHandleW", Chars::Wide, handle, Out { buffer: buffer.get(), size: size.0 }, flags.0)
}

#[cfg(test)]
mod tests {
    use super::{Volume, volume_of};
    use sake::win::error::WinError;

    #[test]
    fn final_path_flags_choose_the_volume_form() {
        let dos = Ok(Some(Volume::Dos));
        let none = Ok(Some(Volume::None));
        let unmeasured = Ok(None);
        let invalid = Err(WinError::INVALID_PARAMETER);
        let cases = [(0, dos), (8, dos), (0x10, dos), (0x8000_0000, dos), (4, none), (0x14, none), (1, unmeasured), (2, unmeasured), (3, invalid), (6, invalid)];
        for (flags, form) in cases {
            assert_eq!(volume_of(flags), form, "{flags:#x}");
        }
    }
}
