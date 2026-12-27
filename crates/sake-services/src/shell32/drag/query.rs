//! 落とされた一覧を読む関数の、ゲストのメモリと一覧のブロックの扱い。

use sake::end::End;
use sake::guest::{Ptr, Va};
use sake::win::Reply;
use sake::win::api::{FALSE, TRUE, unsupported};
use sake::win::args::Number;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::Handle;
use sake::win::kernel32::codepage;
use sake_shell32_core::dropfiles::{Found, HEADER, List, Stop, Text, find, lay};

use crate::shell32::Shell32;
use crate::shell32::cases::Shell32Case;

/// 呼び手の文字。
#[derive(Clone, Copy)]
enum Chars {
    Ansi,
    Wide,
}

/// 途中で答える訳。
type Early = Result<Reply, End>;

/// 低い 4 GiB の番地。
fn near(api: &'static str, at: Ptr) -> Result<Va, End> {
    at.near().ok_or_else(|| unsupported(api, Shell32Case::UnwritableBuffer))
}

/// 一覧のブロック `drop` を固定して `read` に頭を渡し、固定を解く。
///
/// # 契約
/// - 拒む: グローバルのブロックでないハンドルは kernel32 の GlobalLock の拒むもの、頭を読めなければ access violation
fn with_list(ctx: &mut Ctx<'_, '_, Shell32>, drop: u32, read: impl FnOnce(&mut Ctx<'_, '_, Shell32>, List) -> Result<Reply, End>) -> Result<Reply, End> {
    let at = sake_kernel32::global::locked(&mut ctx.base(), drop)?;
    let reply = match ctx.read_vec_or_raise(Va::new(at), HEADER)? {
        Ok(bytes) => {
            let header = <[u8; HEADER]>::try_from(bytes).map_err(|_| sake::win::state("DROPFILES の大きさ"))?;
            read(ctx, List::new(at, header))
        }
        Err(reply) => Ok(reply),
    };
    sake_kernel32::global::unlocked(&mut ctx.base(), drop)?;
    reply
}

/// 一覧の名前を呼び手の文字にする。
fn converted(ctx: &Ctx<'_, '_, Shell32>, api: &'static str, name: Text, chars: Chars) -> Result<(Text, bool), End> {
    let page = ctx.core().code_page;
    let lost = || unsupported(api, Shell32Case::UnreadableDropList);
    Ok(match (name, chars) {
        (Text::Ansi(bytes), Chars::Ansi) => (Text::Ansi(bytes), false),
        (Text::Wide(units), Chars::Wide) => (Text::Wide(units), false),
        (Text::Ansi(bytes), Chars::Wide) => (Text::Wide(codepage::wide(&bytes, page).ok_or_else(lost)?), true),
        (Text::Wide(units), Chars::Ansi) => (Text::Ansi(codepage::ansi(&units, page).ok_or_else(lost)?), true),
    })
}

/// `DragQueryFile(hDrop, iFile, lpszFile, cch)`。
///
/// # 契約
/// - 拒む: グローバルのブロックでないハンドル、終わらない一覧、コードページに無い名前は `Unsupported`
/// - 後: NULL の hDrop は 0。番号が 0xFFFFFFFF なら名前の数、他の無い番号は 0。あれば入れ物へ入る分を書いて文字の数 (入れ物が NULL か大きさ 0 なら長さだけ)。
///   別の文字にして切ったら、固定のブロックでは最後のエラーが ERROR_INSUFFICIENT_BUFFER @test(sake::guests dropfiles::the_default_host_matches_windows) @test(sake::guests x64dropfiles::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 入れ物に書けずに止まる
fn drag_query_file(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, (drop, index, buffer, room): (Handle, Number, Ptr, Number), chars: Chars) -> Result<Reply, End> {
    if drop.0 == 0 {
        return Ok(Reply::Return(0));
    }
    let buffer = near(api, buffer)?;
    with_list(ctx, drop.0, |ctx, list| {
        let found = find(list, index.0, |at, wide| -> Result<u16, Early> {
            let bytes = ctx.read_vec_or_raise(Va::new(at), if wide { 2 } else { 1 }).map_err(Err)?.map_err(Ok)?;
            Ok(bytes.iter().rev().fold(0, |unit, &byte| unit << 8 | u16::from(byte)))
        });
        let name = match found {
            Ok(Found::Without(value)) => return Ok(Reply::Return(value)),
            Ok(Found::Name(name)) => name,
            Err(Stop::Read(early)) => return early,
            Err(Stop::Endless) => return Err(unsupported(api, Shell32Case::UnreadableDropList)),
        };
        let (name, changed) = converted(ctx, api, name, chars)?;
        let laid = lay(&name, room.0, buffer.get() != 0).ok_or_else(|| unsupported(api, Shell32Case::UnwritableBuffer))?;
        if !laid.bytes.is_empty()
            && let Err(reply) = ctx.write_or_raise(buffer, &laid.bytes)?
        {
            return Ok(reply);
        }
        if laid.cut && changed {
            ctx.set_last_error(WinError::INSUFFICIENT_BUFFER)?;
        }
        Ok(Reply::Return(laid.value))
    })
}

#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Handle, Number, Ptr, Number)) -> Result<Reply, End>)]
pub(super) fn drag_query_file_a(ctx: &mut Ctx<'_, '_, Shell32>, args: (Handle, Number, Ptr, Number)) -> Result<Reply, End> {
    drag_query_file(ctx, "DragQueryFileA", args, Chars::Ansi)
}

#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Handle, Number, Ptr, Number)) -> Result<Reply, End>)]
pub(super) fn drag_query_file_w(ctx: &mut Ctx<'_, '_, Shell32>, args: (Handle, Number, Ptr, Number)) -> Result<Reply, End> {
    drag_query_file(ctx, "DragQueryFileW", args, Chars::Wide)
}

/// `DragQueryPoint(hDrop, ppt)`。
///
/// # 契約
/// - 拒む: グローバルのブロックでないハンドルは `Unsupported`
/// - 後: 落とした位置を書き、クライアント領域に落としたなら TRUE @test(sake::guests dropfiles::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Handle, Ptr)) -> Result<Reply, End>)]
pub(super) fn drag_query_point(ctx: &mut Ctx<'_, '_, Shell32>, (drop, point): (Handle, Ptr)) -> Result<Reply, End> {
    let point = near("DragQueryPoint", point)?;
    with_list(ctx, drop.0, |ctx, list| {
        Ok(match ctx.write_or_raise(point, &list.point)? {
            Ok(()) => Reply::Return(if list.nonclient { FALSE } else { TRUE }),
            Err(reply) => reply,
        })
    })
}

/// `DragFinish(hDrop)`。
///
/// # 契約
/// - 拒む: NULL でもグローバルのブロックでもないハンドルは `Unsupported`
/// - 後: NULL は何もしない。他はブロックを GlobalFree と同じに返し、最後のエラーは変えない @test(sake::guests dropfiles::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Handle,)) -> Result<Reply, End>)]
pub(super) fn drag_finish(ctx: &mut Ctx<'_, '_, Shell32>, (drop,): (Handle,)) -> Result<Reply, End> {
    if drop.0 != 0 {
        sake_kernel32::global::free_block(&mut ctx.base(), "DragFinish", drop.0)?;
    }
    Ok(Reply::Return(0))
}
