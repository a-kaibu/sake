//! 標準のハンドルとファイルの読み書き (kernel32 の GetStdHandle・ReadFile・WriteFile・SetEndOfFile)。
//!
//! SetEndOfFile の規則は [`sake_winfiles::truncating`]。

use sake::win::portable::OverlappedAt;
use sake::win::leaf::Finished;
use sake::win::{Answered, Reply, abi};
use sake::win::args::DataLength;
use sake::win::kernel32::standard_handles::standard_handles;
use sake_kernel32_core::handles::standard::{get_std_handle, set_std_handle};
use sake::win::error::{Side, WinError};
use sake::win::handles::{Handle, Object};
use sake::win::abi::Guest;
use sake::win::api::{Api, FALSE, api};
use sake::win::report::Report;
use sake::end::End;
use sake::guest::{Va, host_len};
use sake_cpu::exec::Access;
use sake::win::ctx::{Ctx, DllState};
use sake::win::kernel32::Kernel32;
use crate::notice::finished;
use sake_kernel32_core::notice::Area;
use sake_kernel32_core::pipe::calls::transfer::Transfer as PipeTransfer;
use sake::win::kernel32::overlapped::Status;
use sake::win::kernel32::seeking::truncating;
use sake_winfiles::truncating::SetEndOfFile;
use sake::win::kernel32::file::{Asked, transfer, whole_bytes};

/// 関数の表。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "GetStdHandle", pure(standard_handles) get_std_handle),
    api!(Kernel32, "SetStdHandle", pure(standard_handles) set_std_handle),
    api!(Kernel32, "ReadFile", portable read_file),
    api!(Kernel32, "WriteFile", portable write_file),
    api!(Kernel32, "SetEndOfFile", step(truncating) SetEndOfFile),
];

/// 読み出しの要求を出してスレッドを待たせる答え (他は `transfer` の答え)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, DataLength, Va, OverlappedAt)) -> Result<Reply, End>)]
fn read_file(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, buffer, len, count, overlapped): (Handle, Va, DataLength, Va, OverlappedAt)) -> Result<Reply, End> {
    let overlapped = overlapped.at();
    overlapped_transfer(ctx, "ReadFile", [handle.0, buffer.get(), len.0, count.get(), overlapped.get()], Access::Write)
}

/// 書き込みの要求を出してスレッドを待たせる答え (他は `transfer` の答え)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, DataLength, Va, OverlappedAt)) -> Result<Reply, End>)]
fn write_file(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, buffer, len, count, overlapped): (Handle, Va, DataLength, Va, OverlappedAt)) -> Result<Reply, End> {
    let overlapped = overlapped.at();
    overlapped_transfer(ctx, "WriteFile", [handle.0, buffer.get(), len.0, count.get(), overlapped.get()], Access::Read)
}

/// `ReadFile` (`buffer_access` が書き込み) と `WriteFile` (読み出し)。
///
/// # 契約
/// - 拒む: [`overlapped::transfer`]・[`pipe::transfer`]・[`transfer`] の拒むもの
/// - 後: パイプは [`pipe::transfer`]、NUL は [`null_transfer`]、他に OVERLAPPED を渡せば [`overlapped::transfer`] の答え。他は転送量を (書き先があれば) 0 にしてから [`transfer`] の答え (転送量を番地へ書いて真偽を返す)。転送量を書けなければ例外 @test(short_transfers_are_continued_until_the_request_is_whole) @test(sake::guests asyncio::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 転送量を 0 にした後で [`transfer`] が止まる
/// - 順序: 転送量を 0 にしてから [`transfer`]
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, [u32; 5], Access) -> Result<Reply, End>)]
fn overlapped_transfer(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, [handle, buffer, len, count, given]: [u32; 5], buffer_access: Access) -> Result<Reply, End> {
    let object = ctx.core().handles.get(Handle(handle));
    if given != 0 && !matches!(object, Some(Object::Pipe(_) | Object::Null)) {
        return crate::overlapped::transfer(ctx, api, [handle, buffer, len, count, given], buffer_access);
    }
    // 転送量は、要求を出す前に呼び出し元のスレッドの中で 0 にする。
    let count = Va::new(count);
    if count.get() != 0
        && let Err(reply) = ctx.write_or_raise(count, &0u32.to_le_bytes())?
    {
        return Ok(reply);
    }
    let area = match given {
        0 => None,
        given => match crate::notice::begun(ctx, given)? {
            Ok(area) => Some(area),
            Err(reply) => return Ok(reply),
        },
    };
    let reading = buffer_access == Access::Write;
    match object {
        Some(Object::Pipe(end)) => crate::pipe::transfer(ctx, PipeTransfer { end, reading, buffer: Va::new(buffer), len, count, area }),
        Some(Object::Null) => null_transfer(ctx, reading, (Va::new(buffer), len), count, area),
        _ => transfer(ctx, api, Asked { handle: Handle(handle), buffer: Va::new(buffer), len }, buffer_access, Report::Counted(count)),
    }
}

/// 読む先のバッファの全体に書けないときの最後のエラー。
///
/// # 契約
/// - 拒む: ゲストの誤りでない失敗なら `End`
/// - 後: 長さ 0 (番地を見ない) か全体に書けるなら `None`、他は触れない理由の誤り @test(sake::guests overlapedge::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, u32) -> Result<Option<WinError>, End>)]
fn unwritable(ctx: &mut Ctx<'_, '_, Kernel32>, buffer: Va, len: u32) -> Result<Option<WinError>, End> {
    if len == 0 {
        return Ok(None);
    }
    Ok(abi::probe(ctx.process(), ctx.env(), buffer, host_len(len), Access::Write).or_fault()?.err().map(|fault| WinError::of_buffer(fault, Side::Out)))
}

/// NUL の装置の読み書き。
///
/// # 契約
/// - 拒む: [`notice::placed`] の拒むもの
/// - 後: 読み出しは、バッファに触れなければ ERROR_NOACCESS、OVERLAPPED があれば長さ 0 でも ERROR_HANDLE_EOF で FALSE、無ければ 0 バイトで TRUE。書き込みは、中身に触れずに全てを書いたことにして TRUE。どちらも位置を動かさない @test(sake::guests nuldevice::the_default_host_matches_windows) @test(sake::guests overlapedge::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, bool, (Va, u32), Va, Option<Area>) -> Result<Reply, End>)]
fn null_transfer(ctx: &mut Ctx<'_, '_, Kernel32>, reading: bool, (buffer, len): (Va, u32), count: Va, area: Option<Area>) -> Result<Reply, End> {
    if reading && let Some(error) = unwritable(ctx, buffer, len)? {
        return ctx.fail(error, FALSE);
    }
    let notice = match crate::notice::placed(ctx, area, reading)? {
        Ok(notice) => notice,
        Err(error) => return ctx.fail(error, FALSE),
    };
    if reading {
        return finished(ctx, notice, if notice.is_some() { Status::EndOfFile } else { Status::Success }, 0);
    }
    if count.get() != 0
        && let Err(reply) = ctx.write_or_raise(count, &len.to_le_bytes())?
    {
        return Ok(reply);
    }
    finished(ctx, notice, Status::Success, len)
}

/// 葉の DLL が [`read_whole`] で出した読み込みの終端に答える: 読んだバイトで `answer` を呼び、答えてからファイルを閉じる。
/// 失敗か取消の終端と、読む途中で変わったファイルは `changed`。
///
/// # 契約
/// - 拒む: ファイルの表に無いファイル (`unlisted`) と `whole_bytes` の拒む終端は `End`、他は `answer` の拒むもの
/// - 後: `answer` の答え @test(sake::guests sigquery::the_default_host_matches_windows) @test(sake::guests verother::the_default_host_matches_windows)
/// - 順序: 答えてからファイルを閉じる
pub fn answer_whole<D: DllState>(
    ctx: &mut Ctx<'_, '_, D>,
    Finished { file, outcome, data, .. }: Finished<'_>,
    (unlisted, changed): (End, End),
    answer: impl FnOnce(&mut Ctx<'_, '_, D>, &[u8]) -> Result<Answered, End>,
) -> Result<Answered, End> {
    let expected = ctx.core().files.length(file).ok_or(unlisted)?;
    let Some(bytes) = whole_bytes(outcome, expected, data)? else { return Err(changed) };
    let answered = answer(ctx, bytes)?;
    let (_, core, env) = ctx.parts();
    core.files.finish_reading(file, expected, env.host);
    Ok(answered)
}
