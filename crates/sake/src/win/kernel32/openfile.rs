//! 16 ビットの Windows から残る `OpenFile` (kernel32)。名前を完全な道筋にして OFSTRUCT に書き、旗に従って開く・作る・消す・
//! 閉じる。規則は guest/openfile.golden。

use crate::end::End;
use crate::guest::Va;
use crate::host::Change;
use crate::win::Reply;
use crate::win::api::{Api, TRUE, api, unsupported};
use crate::win::args::{AccessMask, Flags, Number};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::handles::Handle;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::close::close_handle;
use crate::win::kernel32::folders::{self, Chars, read_name};
use crate::win::kernel32::fullpath::{full_name, name_error};
use crate::win::kernel32::hfile::open_mode;
use crate::win::kernel32::names::name_page;
use crate::win::kernel32::open::{CREATE_ALWAYS, OPEN_EXISTING, create_file};
use crate::win::report::HFILE_ERROR;

/// 関数の表。
pub static APIS: [Api; 1] = [api!(Kernel32, "OpenFile", open_file)];

const API: &str = "OpenFile";

/// OFSTRUCT のバイト数。
const OPENED_SIZE: u8 = 136;
/// OFSTRUCT の nErrCode の位置。
const ERROR_AT: u32 = 2;
/// OFSTRUCT の szPathName の位置。
const PATH_AT: u32 = 8;
/// OFSTRUCT の szPathName のバイト数。
const PATH_ROOM: usize = 128;

/// OF_PARSE: OFSTRUCT を埋めるだけ。
const PARSE: u32 = 0x100;
/// OF_DELETE: ファイルを消す。
const DELETE: u32 = 0x200;
/// OF_CREATE: ファイルを作るか空にする。
const CREATE: u32 = 0x1000;
/// OF_EXIST: 開けることを確かめて閉じる。
const EXIST: u32 = 0x4000;
/// OF_REOPEN: OFSTRUCT の道筋を開き直す。
const REOPEN: u32 = 0x8000;
/// FILE_ATTRIBUTE_NORMAL。
const NORMAL: u32 = 0x80;

/// `OpenFile(名前, OFSTRUCT, 旗)`。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Flags)) -> Result<Reply, End>)]
fn open_file(ctx: &mut Ctx<'_, '_, Kernel32>, (name, opened, style): (Va, Va, Flags)) -> Result<Reply, End> {
    let path_field = opened.wrapping_add(PATH_AT);
    let source = if style.0 & REOPEN != 0 { path_field } else { name };
    let at = ctx.at();
    let text = match read_name(ctx.process(), ctx.env(), at, API, source.get())? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    let Some(full) = full_name(&text, name_page(ctx), &ctx.dll().current_dir).map_err(|error| name_error(API, error))? else {
        return failed(ctx, opened, WinError::INVALID_NAME);
    };
    if full.bytes.len() >= PATH_ROOM {
        return Err(unsupported(API, Kernel32Case::NameOverMaxPath));
    }
    // cBytes、fFixedDisk、nErrCode。予約の二語は書かない。
    if let Err(reply) = ctx.write_or_raise(opened, &[OPENED_SIZE, 1, 0, 0])? {
        return Ok(reply);
    }
    let mut path = full.bytes;
    path.push(0);
    if let Err(reply) = ctx.write_or_raise(path_field, &path)? {
        return Ok(reply);
    }
    if style.0 & PARSE != 0 {
        return Ok(Reply::Return(0));
    }
    let reply = if style.0 & DELETE != 0 {
        folders::change(ctx, API, path_field.get(), Chars::Ansi, Change::RemoveFile)?
    } else {
        let (access, share) = open_mode(style.0);
        let how = if style.0 & CREATE != 0 { CREATE_ALWAYS } else { OPEN_EXISTING };
        create_file(ctx, API, Chars::Ansi, (path_field, AccessMask(access), Flags(share), Va::new(0), Number(how), Flags(NORMAL), Handle(0)))?
    };
    let Reply::Return(value) = reply else { return Ok(reply) };
    if style.0 & DELETE != 0 {
        if value == TRUE {
            return Ok(Reply::Return(TRUE));
        }
    } else if value != HFILE_ERROR {
        if style.0 & EXIST != 0 {
            close_handle(ctx, (Handle(value),))?;
        }
        return Ok(Reply::Return(value));
    }
    let code = ctx.last_error()?;
    keep(ctx, opened, code)
}

/// 最後のエラーを `error` にして、OFSTRUCT にも写し、HFILE_ERROR を返す。
fn failed(ctx: &mut Ctx<'_, '_, Kernel32>, opened: Va, error: WinError) -> Result<Reply, End> {
    ctx.set_last_error(error)?;
    keep(ctx, opened, error.number())
}

/// OFSTRUCT の nErrCode に `code` の下の語を書き、HFILE_ERROR を返す。
fn keep(ctx: &mut Ctx<'_, '_, Kernel32>, opened: Va, code: u32) -> Result<Reply, End> {
    let [low, high, ..] = code.to_le_bytes();
    Ok(match ctx.write_or_raise(opened.wrapping_add(ERROR_AT), &[low, high])? {
        Ok(()) => Reply::Return(HFILE_ERROR),
        Err(reply) => reply,
    })
}
