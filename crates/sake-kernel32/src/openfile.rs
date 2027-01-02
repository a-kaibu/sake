//! 16 ビットの Windows から残る `OpenFile` (kernel32)。名前を完全な道筋にして OFSTRUCT に書き、旗に従って開く・作る・消す・
//! 閉じる。規則は guest/openfile.golden。

use sake_kernel32_core::memory::regions::At as Offset;
use sake::win::portable::SecurityIn;
use sake_num::{Absent, OrAbsent as _};
use sake::end::End;
use sake::guest::Va;
use sake::host::Change;
use sake::win::{Reply, state};
use sake::win::api::{Api, TRUE, api, unsupported};
use sake::win::args::{AccessMask, Flags, Number};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::Handle;
use sake::win::kernel32::Kernel32;
use sake_kernel32_core::files::dostime::to_dos;
use crate::close::close_handle;
use sake_winapi::encoding::Encoding;
use crate::folders::read_name;
use crate::fullpath::{full_name, name_error};
use sake_kernel32_core::files::hfile::{Opening, open_mode};
use crate::names::name_page;
use crate::open::create_file;
use sake_kernel32_core::files::open::{CREATE_ALWAYS, OPEN_EXISTING};
use sake::win::report::HFILE_ERROR;

/// 関数の表。
pub static APIS: [Api; 1] = [api!(Kernel32, "OpenFile", open_file)];

const API: &str = "OpenFile";

/// OFSTRUCT のバイト数。
const OPENED_SIZE: u8 = 136;
/// OFSTRUCT の nErrCode の位置。
const ERROR_AT: u32 = 2;
/// OFSTRUCT の Reserved1・Reserved2 (ファイルの書いた時刻の MS-DOS の日付と時刻) の位置。
const STAMP_AT: u32 = 4;
/// OFSTRUCT の szPathName の位置。
const PATH_AT: u32 = 8;
/// OFSTRUCT の szPathName のバイト数。
const PATH_ROOM: usize = 128;

/// OF_PARSE: OFSTRUCT を埋めるだけ。
const PARSE: u32 = 0x100;
/// OF_DELETE: ファイルを消す。
const DELETE: u32 = 0x200;
/// OF_VERIFY: OFSTRUCT の時刻と同じファイルだけを開く。
const VERIFY: u32 = 0x400;
/// OF_CREATE: ファイルを作るか空にする。
const CREATE: u32 = 0x1000;
/// OF_EXIST: 開けることを確かめて閉じる。
const EXIST: u32 = 0x4000;
/// OF_REOPEN: OFSTRUCT の道筋を開き直す。
const REOPEN: u32 = 0x8000;
/// FILE_ATTRIBUTE_NORMAL。
const NORMAL: u32 = 0x80;

/// `OpenFile(名前, OFSTRUCT, 旗)`。OFSTRUCT は、失敗では nErrCode と道筋だけを書き、cBytes は成功でだけ、fFixedDisk と時刻は
/// ハンドルを返すか名前を解くだけの呼び出しでだけ書く。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Flags)) -> Result<Reply, End>)]
fn open_file(ctx: &mut Ctx<'_, '_, Kernel32>, (name, opened, style): (Va, Va, Flags)) -> Result<Reply, End> {
    let source = if style.0 & REOPEN != 0 { opened.wrapping_add(PATH_AT) } else { name };
    let at = ctx.at();
    let text = match read_name(ctx.process(), ctx.env(), at, API, source.get())? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    if text.is_empty() {
        return nameless(ctx, opened, style.0);
    }
    let Some(full) = full_name(&text, name_page(ctx), &ctx.dll().current_dir).map_err(|error| name_error(API, error))? else {
        return failed(ctx, opened, None, WinError::INVALID_NAME);
    };
    if full.bytes.len() >= PATH_ROOM {
        return Err(unsupported(API, Kernel32Case::NameOverMaxPath));
    }
    let mut path = full.bytes;
    path.push(0);
    if style.0 & PARSE != 0 {
        ctx.set_last_error(WinError::SUCCESS)?;
        return filled(ctx, opened, &[(0, &[OPENED_SIZE, 1, 0, 0, 0, 0, 0, 0]), (PATH_AT, &path)], 0);
    }
    if style.0 & DELETE != 0 {
        let reply = crate::folders::change(ctx, API, source.get(), Encoding::Ansi, Change::RemoveFile)?;
        return match reply {
            Reply::Return(TRUE) => {
                ctx.set_last_error(WinError::SUCCESS)?;
                filled(ctx, opened, &[(0, &[OPENED_SIZE]), (ERROR_AT, &[0, 0]), (PATH_AT, &path)], TRUE)
            }
            Reply::Return(_) => {
                let code = ctx.last_error()?;
                refused(ctx, opened, Some(&path), code)
            }
            other @ (Reply::Return64(_) | Reply::ReturnSingle(_) | Reply::Fiber(_) | Reply::Block(_) | Reply::Ended | Reply::Raise(_) | Reply::Call(_) | Reply::Seh(_)) => Ok(other),
        };
    }
    let Opening { access, share } = open_mode(style.0);
    let how = if style.0 & CREATE != 0 { CREATE_ALWAYS } else { OPEN_EXISTING };
    let reply = create_file(ctx, API, Encoding::Ansi, (source, AccessMask(access), Flags(share), SecurityIn::narrow(Va::new(0)), Number(how), Flags(NORMAL), Handle(0)))?;
    let Reply::Return(handle) = reply else { return Ok(reply) };
    if handle == HFILE_ERROR {
        let code = ctx.last_error()?;
        // OF_EXIST は、途中のディレクトリが無くてもファイルが無いと答える。
        if style.0 & EXIST != 0 && code == WinError::PATH_NOT_FOUND.number() {
            ctx.set_last_error(WinError::FILE_NOT_FOUND)?;
            return refused(ctx, opened, Some(&path), WinError::FILE_NOT_FOUND.number());
        }
        return refused(ctx, opened, Some(&path), code);
    }
    // OF_EXIST は OF_VERIFY の時刻を比べない。
    if style.0 & EXIST != 0 {
        close_handle(ctx, (Handle(handle),))?;
        return filled(ctx, opened, &[(0, &[OPENED_SIZE]), (ERROR_AT, &[0, 0]), (PATH_AT, &path)], TRUE);
    }
    let written = match sake_winfiles::info::opened(sake::win::kernel32::informing::informing(ctx), Handle(handle), WinError::INVALID_HANDLE).map_err(|halt| sake::win::step::ended(API, halt))? {
        Ok(file) => file.times[2],
        Err(_) => return Err(state("開いたばかりのファイルの時刻が無い")),
    };
    // MS-DOS の日付で表せない時刻 (1980 年より前か 2107 年より後) は、時刻の欄を書かない。
    let stamp = to_dos(written).map(|(date, time)| {
        let [date_low, date_high] = date.to_le_bytes();
        let [time_low, time_high] = time.to_le_bytes();
        [date_low, date_high, time_low, time_high]
    });
    if style.0 & VERIFY != 0 {
        let kept = match ctx.read_or_raise::<[u8; 4]>(opened.wrapping_add(STAMP_AT))? {
            Ok(kept) => kept,
            Err(reply) => return Ok(reply),
        };
        // MS-DOS の日付で表せない時刻は比べられないので、違うとは言わない。
        if stamp.is_some_and(|stamp| stamp != kept) {
            close_handle(ctx, (Handle(handle),))?;
            ctx.set_last_error(WinError::SUCCESS)?;
            return refused(ctx, opened, None, 0);
        }
    }
    // CREATE_ALWAYS で在ったファイルを空にすれば、nErrCode は ERROR_ALREADY_EXISTS。
    let [low, high, ..] = ctx.last_error()?.to_le_bytes();
    filled(ctx, opened, &[(0, &[OPENED_SIZE, 1, low, high]), (STAMP_AT, stamp.as_ref().map(|stamp| &stamp[..]).absent(Absent::Omitted, &[][..])), (PATH_AT, &path)], handle)
}

/// 空の名前。名前を解くだけなら OFSTRUCT を道筋の他は埋めて 0、開き直しは ERROR_PATH_NOT_FOUND、他は ERROR_INVALID_DATA。
fn nameless(ctx: &mut Ctx<'_, '_, Kernel32>, opened: Va, style: u32) -> Result<Reply, End> {
    if style & PARSE != 0 {
        ctx.set_last_error(WinError::INVALID_NAME)?;
        let [low, high, ..] = WinError::INVALID_NAME.number().to_le_bytes();
        return filled(ctx, opened, &[(0, &[OPENED_SIZE, 1, low, high, 0, 0, 0, 0])], 0);
    }
    failed(ctx, opened, None, if style & REOPEN != 0 { WinError::PATH_NOT_FOUND } else { WinError::INVALID_DATA })
}

/// OFSTRUCT の `fields` (位置と中身) を順に書き、`value` を返す。
fn filled(ctx: &mut Ctx<'_, '_, Kernel32>, opened: Va, fields: &[(u32, &[u8])], value: u32) -> Result<Reply, End> {
    for (at, bytes) in fields {
        if let Err(reply) = ctx.write_or_raise(Va::new(Offset { base: opened.get(), offset: *at }.address()), bytes)? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(value))
}

/// 最後のエラーを `error` にして [`refused`]。
fn failed(ctx: &mut Ctx<'_, '_, Kernel32>, opened: Va, path: Option<&[u8]>, error: WinError) -> Result<Reply, End> {
    ctx.set_last_error(error)?;
    refused(ctx, opened, path, error.number())
}

/// OFSTRUCT の nErrCode に `code` の下の語を、道筋があれば szPathName に書き、HFILE_ERROR を返す。
fn refused(ctx: &mut Ctx<'_, '_, Kernel32>, opened: Va, path: Option<&[u8]>, code: u32) -> Result<Reply, End> {
    let [low, high, ..] = code.to_le_bytes();
    let code = [low, high];
    let fields: [(u32, &[u8]); 2] = [(ERROR_AT, &code), (PATH_AT, path.absent_default(Absent::Omitted))];
    filled(ctx, opened, &fields, HFILE_ERROR)
}
