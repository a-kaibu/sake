//! winmm の RIFF のファイル (mmio の関数)。
//!
//! 関数の進み方は [`machine`] が持ち、[`run`] がゲストのメモリ・呼び手の手続き・kernel32 のファイルとつなぐ。ここは引数を読んで
//! 進め始める入口と、開いたファイルの表。規則は Windows 実機 guest/mmiomem.golden・guest/mmiofirst.golden・guest/mmiowrite.golden・
//! guest/mmiofile.golden・guest/mmioproc.golden・guest/mmiostep.golden・guest/mmiofail.golden・guest/mmioname.golden・
//! guest/mmiowide.golden。

pub(super) mod chunk;
mod file;
mod machine;
mod opening;
mod procs;
mod riff;
pub(in crate::win) mod run;
mod stream;
mod want;
#[cfg(kani)]
mod proofs;

use crate::win::args::{DataLength, Flags, Fourcc, MessageNumber, MmioHandle, Offset, Param, SeekOrigin};
use std::collections::BTreeMap;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::WinmmCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

use self::chunk::{Chunk, Find};
use self::file::{ALLOCATED, File, INFO_WORDS};
use self::opening::ASKING;
use self::procs::{DISK, MEMORY, Procedures, Request, extension};
use self::riff::FLAGS_AT;
use self::run::{Asked, Job, advance};
use self::want::{DONE, Device, FAILED, Operation};
use super::Winmm;
use super::api::{read_words, write_word};
use super::needs::{self, Entry};

/// 実装している mmio の関数。
pub static APIS: [Api; 19] = [
    api!(Winmm, "mmioOpenA", typed mmio_open_a, loads Unmeasured),
    api!(Winmm, "mmioOpenW", typed mmio_open_w, loads Unmeasured),
    api!(Winmm, "mmioClose", typed mmio_close),
    api!(Winmm, "mmioRead", typed mmio_read),
    api!(Winmm, "mmioWrite", typed mmio_write),
    api!(Winmm, "mmioSeek", typed mmio_seek),
    api!(Winmm, "mmioGetInfo", typed mmio_get_info),
    api!(Winmm, "mmioSetInfo", typed mmio_set_info),
    api!(Winmm, "mmioSetBuffer", typed mmio_set_buffer),
    api!(Winmm, "mmioFlush", typed mmio_flush),
    api!(Winmm, "mmioAdvance", typed mmio_advance),
    api!(Winmm, "mmioInstallIOProcA", typed mmio_install_io_proc_a),
    api!(Winmm, "mmioInstallIOProcW", typed mmio_install_io_proc_w),
    api!(Winmm, "mmioSendMessage", typed mmio_send_message),
    api!(Winmm, "mmioDescend", typed mmio_descend),
    api!(Winmm, "mmioAscend", typed mmio_ascend),
    api!(Winmm, "mmioCreateChunk", typed mmio_create_chunk),
    api!(Winmm, "mmioStringToFOURCCA", typed mmio_string_to_fourcc_a),
    api!(Winmm, "mmioStringToFOURCCW", typed mmio_string_to_fourcc_w),
];

/// MMSYSERR_INVALHANDLE。
const INVALID_HANDLE: u32 = 5;
/// NULL の HMMIO の mmioDescend の答え (Windows 実機 guest/mmiomem.golden の null.descend)。
const DESCEND_INVALID_HANDLE: u32 = 0x102;
/// NULL の HMMIO の mmioCreateChunk と mmioAscend の答え (guest/mmiowrite.golden の zero.create・zero.ascend)。
const CHUNK_INVALID_HANDLE: u32 = 0x107;
/// mmioStringToFOURCC の MMIO_TOUPPER。
const MMIO_TOUPPER: u32 = 0x10;
/// 最初の HMMIO と、その次への増え方。
const FIRST_MMIO: u32 = 0x0000_F001;
const MMIO_STEP: u32 = 2;

/// 開いたファイル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Opened {
    /// 状態。
    file: File,
    /// 中身を持つもの。
    device: Device,
}

/// プロセスの mmio の状態。
#[derive(Debug, Default)]
pub struct Mmio {
    /// 開いたファイル。
    open: BTreeMap<u32, Opened>,
    /// 据えた手続き。
    procedures: Procedures,
    /// 次の HMMIO (0 なら [`FIRST_MMIO`])。
    next: u32,
    /// mmio の関数を一度でも呼んだ (初めての呼び出しは最後のエラーを 0 にする。guest/mmiomem.golden の open、
    /// guest/mmiofirst.golden の plain)。
    used: bool,
    /// 空でない名前を一度でも大文字にした (初めては最後のエラーを ERROR_SXS_KEY_NOT_FOUND にする。
    /// guest/mmiofirst.golden の upper、guest/mmioname.golden の ext.plus)。
    raised: bool,
}

/// 名前の文字 (`text` の先頭の 4 文字。足りなければ空白) の FOURCC。
///
/// # 契約
/// - 後: 4 文字に足りない所を空白にし、`upper` なら ASCII の小文字を大文字にした、小さい端の語 @kani(winmm_fourcc_padding) @test(sake::guests mmiomem::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (先頭だけを見る)
#[must_use]
pub(super) fn fourcc(text: &[u8], upper: bool) -> u32 {
    let mut code = [b' '; 4];
    for (slot, byte) in code.iter_mut().zip(text) {
        *slot = if upper { byte.to_ascii_uppercase() } else { *byte };
    }
    u32::from_le_bytes(code)
}

/// 前に渡した HMMIO の次の番号 `next` (初めは 0) から、渡す HMMIO とその次の番号。
///
/// # 契約
/// - 拒む: 次の番号が 32 ビットを越えれば `None`
/// - 後: 初めは [`FIRST_MMIO`]、以後は `next`。渡す番号は 0 (NULL) にならず、次の番号はそれより大きい @kani(winmm_mmio_handles)
///
/// 篩型で絞らない: 番号はどの値でも (越えれば拒む)
pub(super) const fn issue(next: u32) -> Option<(u32, u32)> {
    let handle = if next == 0 { FIRST_MMIO } else { next };
    match handle.checked_add(MMIO_STEP) {
        Some(after) => Some((handle, after)),
        None => None,
    }
}

/// 番号 `handle` が、次の番号が `next` のときに一度渡したものか。
///
/// # 契約
/// - 後: 初めの番号から `next` の手前までの、増え方の倍数だけ離れた番号なら真 @kani(winmm_mmio_handles)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
pub(super) const fn issued(handle: u32, next: u32) -> bool {
    FIRST_MMIO <= handle && handle < next && handle.wrapping_sub(FIRST_MMIO) & (MMIO_STEP - 1) == 0
}

/// プロセスで初めての mmio の呼び出しなら、最後のエラーを 0 にする。
///
/// # 契約
/// - 拒む: 最後のエラーを書く kome の失敗なら `End`
/// - 後: 初めてなら最後のエラーが 0 で、以後は変えない @test(sake::guests mmiofirst::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 印を付けた後で最後のエラーを書く途中で止まる
fn first_use(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<(), End> {
    if core::mem::replace(&mut ctx.dll_mut().mmio.used, true) {
        return Ok(());
    }
    ctx.set_last_error(WinError::SUCCESS)
}

/// 空でない名前を大文字にする。初めてなら最後のエラーを ERROR_SXS_KEY_NOT_FOUND にする。
///
/// # 契約
/// - 拒む: 最後のエラーを書く kome の失敗なら `End`
/// - 後: 初めてなら最後のエラーが ERROR_SXS_KEY_NOT_FOUND で、以後は変えない @test(sake::guests mmiofirst::the_default_host_matches_windows) @test(sake::guests mmioname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 印を付けた後で最後のエラーを書く途中で止まる
fn first_raise(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<(), End> {
    if core::mem::replace(&mut ctx.dll_mut().mmio.raised, true) {
        return Ok(());
    }
    ctx.set_last_error(WinError::SXS_KEY_NOT_FOUND)
}

/// 関数 `api` の引数の番号 `handle` のファイル。
///
/// # 契約
/// - 拒む: 渡したことの無い番号 (Windows では読めない番地になりうる) なら `api` の `Unsupported`
/// - 後: 開いていればそのファイル。NULL と閉じた番号は `None` @test(sake::guests mmiowrite::the_default_host_matches_windows) @test(sake::guests mmiofile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn opened(winmm: &Winmm, api: &'static str, handle: u32) -> Result<Option<Opened>, End> {
    let found = winmm.mmio.open.get(&handle).copied();
    if found.is_none() && handle != 0 && !issued(handle, winmm.mmio.next) {
        return Err(unsupported(api, WinmmCase::UnopenedMmio));
    }
    Ok(found)
}

/// 開いた `handle` のファイルで関数 `operation` を進め始める。
///
/// # 契約
/// - 拒む: [`opened`] と [`advance`] の拒むもの
/// - 後: 開いていなければ `absent`、他は [`advance`] の答え @test(sake::guests mmiowrite::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32, u32, Operation) -> Result<Reply, End>)]
fn begin(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, handle: u32, absent: u32, operation: Operation) -> Result<Reply, End> {
    first_use(ctx)?;
    let Some(Opened { file, device }) = opened(ctx.dll(), api, handle)? else { return Ok(Reply::Return(absent)) };
    advance(ctx, Job { api, handle, device, operation, start: file, past: Vec::new(), name: Vec::new(), asked: None, waiting: None })
}

/// MMCKINFO を読む。
///
/// # 契約
/// - 拒む: 読めなければ `api` の `Unsupported`。kome の失敗なら `End`
/// - 後: `addr` の MMCKINFO @test(sake::guests mmiomem::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32) -> Result<Chunk, End>)]
fn read_chunk(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, addr: u32) -> Result<Chunk, End> {
    read_words::<5>(ctx.process(), ctx.env(), addr)?.map(Chunk::from_words).ok_or(unsupported(api, WinmmCase::UnreadableChunkInfo))
}

/// MMIOINFO を読む。
///
/// # 契約
/// - 拒む: 読めなければ `api` の `Unsupported`。kome の失敗なら `End`
/// - 後: `addr` の MMIOINFO @test(sake::guests mmiowrite::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32) -> Result<File, End>)]
fn read_info(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, addr: u32) -> Result<File, End> {
    read_words::<INFO_WORDS>(ctx.process(), ctx.env(), addr)?.map(File::from_words).ok_or(unsupported(api, WinmmCase::UnreadableMmioInfo))
}

/// winmm の中の手続きの番地 ('MEM ' か、他は 'DOS ')。
///
/// # 契約
/// - 拒む: 境界の入口が尽きたら `Unsupported`
/// - 後: 符号ごとに一つの、NULL でない番地 @test(sake::guests mmioproc::the_default_host_matches_windows) @test(sake::guests mmiowide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しい入口を足した後で範囲を超えると分かる
///
/// 篩型で絞らない: 符号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Result<u32, End>)]
fn built_in(ctx: &mut Ctx<'_, '_, Winmm>, code: u32) -> Result<u32, End> {
    needs::entry(ctx, Entry::Procedure(if code == MEMORY { "mmioMemIOProc" } else { "mmioDOSIOProc" }))
}

/// 開くファイル `file` と名前 `name` の、中身を持つものを決める。
///
/// # 契約
/// - 拒む: 最後のエラーを書けないか境界の入口が尽きれば `End`。ASCII でない拡張子は `NonAsciiFourcc`、拡張子が 'MEM ' か 'DOS ' になる名前 (Windows で測っていない) は `OtherMmioOpen`
/// - 後: 渡された手続き、符号の手続き (据えたものが先、次に 'MEM ' と 'DOS ')、名前の `+` の前の拡張子の手続き、どれも無ければ (据えていない符号も) kernel32 のファイル。決めた手続きと、渡されなかった符号を `file` に置く @test(sake::guests mmioproc::the_default_host_matches_windows) @test(sake::guests mmioname::the_default_host_matches_windows) @test(sake::guests mmiowide::the_default_host_matches_windows)
/// - 変える: ctx, file
/// - 失敗: 変えうる ctx, file — 符号を置いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, &mut File, &[u8]) -> Result<Device, End>)]
fn choose(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, file: &mut File, name: &[u8]) -> Result<Device, End> {
    if file.procedure != 0 {
        return Ok(Device::Guest(file.procedure));
    }
    if file.code == 0 {
        file.code = DISK;
        if let Some(extension) = extension(name) {
            if !extension.is_ascii() {
                return Err(unsupported(api, WinmmCase::NonAsciiFourcc));
            }
            first_raise(ctx)?;
            let code = fourcc(extension, true);
            if code == MEMORY || code == DISK {
                return Err(unsupported(api, WinmmCase::OtherMmioOpen));
            }
            if ctx.dll().mmio.procedures.find(code).is_some() {
                file.code = code;
            }
        }
    }
    if let Some(procedure) = ctx.dll().mmio.procedures.find(file.code) {
        file.procedure = procedure;
        return Ok(Device::Guest(procedure));
    }
    file.procedure = built_in(ctx, file.code)?;
    Ok(if file.code == MEMORY { Device::Memory } else { Device::Disk })
}

/// mmioOpenA (`wide` でない) と mmioOpenW の処理。
///
/// # 契約
/// - 拒む: 測っていない旗は `OtherMmioFlags`、読めない MMIOINFO、[`choose`] の拒むもの、調べる・消す・完全な名前にする旗のメモリのファイルは `OtherMmioOpen`、HMMIO の値を使い切ると `Unsupported`。[`advance`] の拒むもの
/// - 後: 手続きを決めて開く。読めない名前は access violation @test(sake::guests mmiofile::the_default_host_matches_windows) @test(sake::guests mmiowide::the_default_host_matches_windows) @test(sake::guests mmiomem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, bool, (Va, Va, Flags)) -> Result<Reply, End>)]
fn open(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, wide: bool, (name, info, flags): (Va, Va, Flags)) -> Result<Reply, End> {
    /// 測った旗: 読み書き・作る・共有の仕方・完全な名前にする・消す・調べる・入れ物の確保。
    const MEASURED: u32 = 0x3 | 0x1000 | 0x70 | ASKING | ALLOCATED;
    if flags.0 & !MEASURED != 0 {
        return Err(unsupported(api, WinmmCase::OtherMmioFlags));
    }
    first_use(ctx)?;
    let mut file = if info.get() == 0 { File::from_words([0; INFO_WORDS]) } else { read_info(ctx, api, info.get())? };
    file.flags = flags.0;
    file.buffer_at = 0;
    file.disk_at = 0;
    let read = if name.get() == 0 {
        Ok(Vec::new())
    } else if wide {
        needs::read_wide_name(ctx, api, name.get())?
    } else {
        let at = ctx.at();
        crate::win::kernel32::folders::read_name(ctx.process(), ctx.env(), at, api, name.get())?
    };
    let text = match read {
        Ok(text) => text,
        Err(raised) => return Ok(raised),
    };
    let device = choose(ctx, api, &mut file, &text)?;
    if device == Device::Memory && flags.0 & ASKING != 0 {
        return Err(unsupported(api, WinmmCase::OtherMmioOpen));
    }
    let mmio = &mut ctx.dll_mut().mmio;
    let (handle, next) = issue(mmio.next).ok_or(unsupported(api, WinmmCase::MmioHandlesExhausted))?;
    mmio.next = next;
    let asked = Some(Asked { info: info.get(), name: name.get(), wide });
    advance(ctx, Job { api, handle, device, operation: Operation::Open { named: name.get() != 0 }, start: file, past: Vec::new(), name: text, asked, waiting: None })
}

/// # 契約
/// - 拒む: [`open`] の拒むもの
/// - 後: ANSI の名前の [`open`] @test(sake::guests mmiofile::the_default_host_matches_windows) @test(sake::guests mmiomem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Va, Va, Flags)) -> Result<Reply, End>)]
fn mmio_open_a(ctx: &mut Ctx<'_, '_, Winmm>, (name, info, flags): (Va, Va, Flags)) -> Result<Reply, End> {
    open(ctx, "mmioOpenA", false, (name, info, flags))
}

/// # 契約
/// - 拒む: [`open`] の拒むもの
/// - 後: UTF-16 の名前の [`open`]。名前は ANSI にして、手続きにも ANSI で渡す @test(sake::guests mmiowide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Va, Va, Flags)) -> Result<Reply, End>)]
fn mmio_open_w(ctx: &mut Ctx<'_, '_, Winmm>, (name, info, flags): (Va, Va, Flags)) -> Result<Reply, End> {
    open(ctx, "mmioOpenW", true, (name, info, flags))
}

/// # 契約
/// - 拒む: 0・MMIO_FHOPEN 以外の旗、[`begin`] の拒むものは `Unsupported`
/// - 後: 書き出して閉じ、0。NULL と閉じた番号は 5。書き出せないか手続きが断れば、その答えでファイルは開いたまま @test(sake::guests mmiofail::the_default_host_matches_windows) @test(sake::guests mmiofile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (MmioHandle, Flags)) -> Result<Reply, End>)]
fn mmio_close(ctx: &mut Ctx<'_, '_, Winmm>, (handle, flags): (MmioHandle, Flags)) -> Result<Reply, End> {
    const API: &str = "mmioClose";
    const MMIO_FHOPEN: u32 = 0x10;
    if flags.0 & !MMIO_FHOPEN != 0 {
        return Err(unsupported(API, WinmmCase::OtherMmioFlags));
    }
    begin(ctx, API, handle.0, INVALID_HANDLE, Operation::Close { flags: flags.0 })
}

/// # 契約
/// - 拒む: [`begin`] の拒むもの
/// - 後: 読んだ数。NULL と閉じた番号は -1 @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiomem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (MmioHandle, Va, DataLength)) -> Result<Reply, End>)]
fn mmio_read(ctx: &mut Ctx<'_, '_, Winmm>, (handle, to, count): (MmioHandle, Va, DataLength)) -> Result<Reply, End> {
    begin(ctx, "mmioRead", handle.0, FAILED, Operation::Read { to: to.get(), count: count.0 })
}

/// # 契約
/// - 拒む: [`begin`] の拒むもの
/// - 後: 書いた数。NULL と閉じた番号は -1 @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiowrite::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (MmioHandle, Va, DataLength)) -> Result<Reply, End>)]
fn mmio_write(ctx: &mut Ctx<'_, '_, Winmm>, (handle, from, count): (MmioHandle, Va, DataLength)) -> Result<Reply, End> {
    begin(ctx, "mmioWrite", handle.0, FAILED, Operation::Write { from: from.get(), count: count.0 })
}

/// # 契約
/// - 拒む: [`begin`] の拒むもの
/// - 後: 新しい位置。NULL と閉じた番号は -1 @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiowrite::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (MmioHandle, Offset, SeekOrigin)) -> Result<Reply, End>)]
fn mmio_seek(ctx: &mut Ctx<'_, '_, Winmm>, (handle, offset, origin): (MmioHandle, Offset, SeekOrigin)) -> Result<Reply, End> {
    begin(ctx, "mmioSeek", handle.0, FAILED, Operation::Seek { offset: offset.0, origin: origin.0 })
}

/// # 契約
/// - 拒む: 0 でない旗、[`opened`] の拒むもの、書けない MMIOINFO は `Unsupported`
/// - 後: ファイルの状態を MMIOINFO に書いて 0。NULL と閉じた番号は何も書かずに 5 @test(sake::guests mmiowrite::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (MmioHandle, Va, Flags)) -> Result<Reply, End>)]
fn mmio_get_info(ctx: &mut Ctx<'_, '_, Winmm>, (handle, info, flags): (MmioHandle, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "mmioGetInfo";
    if flags.0 != 0 {
        return Err(unsupported(API, WinmmCase::OtherMmioFlags));
    }
    first_use(ctx)?;
    let Some(found) = opened(ctx.dll(), API, handle.0)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    let words = crate::guest::le_bytes(&found.file.words(handle.0));
    abi::write_bytes(ctx.process(), ctx.env(), info, &words).or_unsupported(API, WinmmCase::UnwritableMmioInfo)?;
    Ok(Reply::Return(DONE))
}

/// # 契約
/// - 拒む: 0 でない旗、[`opened`] の拒むもの、読めない MMIOINFO は `Unsupported`
/// - 後: 呼び手の進めた欄 ([`File::take`]) を取り込んで 0。NULL と閉じた番号は 5 @test(sake::guests mmiowrite::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (MmioHandle, Va, Flags)) -> Result<Reply, End>)]
fn mmio_set_info(ctx: &mut Ctx<'_, '_, Winmm>, (handle, info, flags): (MmioHandle, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "mmioSetInfo";
    if flags.0 != 0 {
        return Err(unsupported(API, WinmmCase::OtherMmioFlags));
    }
    first_use(ctx)?;
    let Some(mut found) = opened(ctx.dll(), API, handle.0)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    let given = read_info(ctx, API, info.get())?;
    found.file.take(&given);
    ctx.dll_mut().mmio.open.insert(handle.0, found);
    Ok(Reply::Return(DONE))
}

/// # 契約
/// - 拒む: [`begin`] の拒むもの
/// - 後: 入れ物を替えて 0 (旗は見ない)。NULL と閉じた番号は 5 @test(sake::guests mmiowrite::the_default_host_matches_windows) @test(sake::guests mmiostep::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (MmioHandle, Va, DataLength, Flags)) -> Result<Reply, End>)]
fn mmio_set_buffer(ctx: &mut Ctx<'_, '_, Winmm>, (handle, buffer, size, _flags): (MmioHandle, Va, DataLength, Flags)) -> Result<Reply, End> {
    begin(ctx, "mmioSetBuffer", handle.0, INVALID_HANDLE, Operation::SetBuffer { buffer: buffer.get(), size: size.0 })
}

/// # 契約
/// - 拒む: 0・MMIO_EMPTYBUF 以外の旗、[`begin`] の拒むものは `Unsupported`
/// - 後: 書き出して 0 か 0x106。NULL と閉じた番号は 5 @test(sake::guests mmiowrite::the_default_host_matches_windows) @test(sake::guests mmiofail::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (MmioHandle, Flags)) -> Result<Reply, End>)]
fn mmio_flush(ctx: &mut Ctx<'_, '_, Winmm>, (handle, flags): (MmioHandle, Flags)) -> Result<Reply, End> {
    const API: &str = "mmioFlush";
    const MMIO_EMPTYBUF: u32 = 0x10;
    if flags.0 & !MMIO_EMPTYBUF != 0 {
        return Err(unsupported(API, WinmmCase::OtherMmioFlags));
    }
    begin(ctx, API, handle.0, INVALID_HANDLE, Operation::Flush { flags: flags.0 })
}

/// # 契約
/// - 拒む: 読み書きの指定 (下の 2 ビット) 以外の旗、読めない MMIOINFO、[`begin`] の拒むものは `Unsupported`
/// - 後: 入れ物を先へ進めて 0 か mmio のエラー。NULL と閉じた番号は 5 @test(sake::guests mmiowrite::the_default_host_matches_windows) @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiofail::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (MmioHandle, Va, Flags)) -> Result<Reply, End>)]
fn mmio_advance(ctx: &mut Ctx<'_, '_, Winmm>, (handle, info, flags): (MmioHandle, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "mmioAdvance";
    /// 読み書きの指定の欄 (MMIO_READ・MMIO_WRITE・MMIO_READWRITE と 3)。
    const MMIO_RWMODE: u32 = 3;
    if flags.0 > MMIO_RWMODE {
        return Err(unsupported(API, WinmmCase::OtherMmioFlags));
    }
    let given = if info.get() == 0 { None } else { Some((info.get(), read_info(ctx, API, info.get())?)) };
    begin(ctx, API, handle.0, INVALID_HANDLE, Operation::Advance { given, flags: flags.0 })
}

/// mmioInstallIOProcA と mmioInstallIOProcW の処理 (手続きの表は一つ)。
///
/// # 契約
/// - 拒む: 測っていない旗は `OtherMmioFlags`。境界の入口が尽きたら `Unsupported`
/// - 後: 据えれば渡した手続き (NULL は据えずに NULL)、外せば外した手続き、探せば新しい手続きか winmm の中の 'DOS '・'MEM ' の手続き、無ければ NULL @test(sake::guests mmioproc::the_default_host_matches_windows) @test(sake::guests mmioname::the_default_host_matches_windows) @test(sake::guests mmiowide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しい入口を足した後で範囲を超えると分かる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, (Fourcc, Va, Flags)) -> Result<Reply, End>)]
fn install(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, (code, procedure, flags): (Fourcc, Va, Flags)) -> Result<Reply, End> {
    let request = Request::of(flags.0).ok_or(unsupported(api, WinmmCase::OtherMmioFlags))?;
    first_use(ctx)?;
    let procedures = &mut ctx.dll_mut().mmio.procedures;
    let answer = match request {
        Request::Nothing => 0,
        Request::Install => {
            if procedure.get() != 0 {
                procedures.install(code.0, procedure.get());
            }
            procedure.get()
        }
        Request::Remove => procedures.remove(code.0).unwrap_or(0),
        Request::Find => match procedures.find(code.0) {
            Some(found) => found,
            None if code.0 == DISK || code.0 == MEMORY => built_in(ctx, code.0)?,
            None => 0,
        },
    };
    Ok(Reply::Return(answer))
}

/// # 契約
/// - 拒む: [`install`] の拒むもの
/// - 後: [`install`] の答え @test(sake::guests mmioproc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Fourcc, Va, Flags)) -> Result<Reply, End>)]
fn mmio_install_io_proc_a(ctx: &mut Ctx<'_, '_, Winmm>, (code, procedure, flags): (Fourcc, Va, Flags)) -> Result<Reply, End> {
    install(ctx, "mmioInstallIOProcA", (code, procedure, flags))
}

/// # 契約
/// - 拒む: [`install`] の拒むもの
/// - 後: [`install`] の答え @test(sake::guests mmiowide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Fourcc, Va, Flags)) -> Result<Reply, End>)]
fn mmio_install_io_proc_w(ctx: &mut Ctx<'_, '_, Winmm>, (code, procedure, flags): (Fourcc, Va, Flags)) -> Result<Reply, End> {
    install(ctx, "mmioInstallIOProcW", (code, procedure, flags))
}

/// # 契約
/// - 拒む: 開いていない番号 (NULL の答えは測っていない)、[`begin`] の拒むものは `Unsupported`
/// - 後: 手続きの答え @test(sake::guests mmioproc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (MmioHandle, MessageNumber, Param, Param)) -> Result<Reply, End>)]
fn mmio_send_message(ctx: &mut Ctx<'_, '_, Winmm>, (handle, message, first, second): (MmioHandle, MessageNumber, Param, Param)) -> Result<Reply, End> {
    const API: &str = "mmioSendMessage";
    if opened(ctx.dll(), API, handle.0)?.is_none() {
        return Err(unsupported(API, WinmmCase::UnopenedMmio));
    }
    begin(ctx, API, handle.0, 0, Operation::Send { message: message.0, first: first.0, second: second.0 })
}

/// # 契約
/// - 拒む: [`Find::of`] の拒む旗、親と同じ塊、読めないか書けない MMCKINFO、[`begin`] の拒むものは `Unsupported`
/// - 後: dwFlags を 0 にして降り、0 か mmio のエラー。NULL と閉じた番号は dwFlags だけを 0 にして 0x102 @test(sake::guests mmiomem::the_default_host_matches_windows) @test(sake::guests mmiostep::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (MmioHandle, Va, Va, Flags)) -> Result<Reply, End>)]
fn mmio_descend(ctx: &mut Ctx<'_, '_, Winmm>, (handle, info, parent, flags): (MmioHandle, Va, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "mmioDescend";
    if info == parent {
        return Err(unsupported(API, WinmmCase::ChunkIsItsParent));
    }
    let find = Find::of(flags.0, read_chunk(ctx, API, info.get())?).ok_or(unsupported(API, WinmmCase::OtherMmioFlags))?;
    let parent = if parent.get() == 0 { None } else { Some(read_chunk(ctx, API, parent.get())?) };
    if !write_word(ctx.process(), ctx.env(), info.wrapping_add(FLAGS_AT).get(), 0)? {
        return Err(unsupported(API, WinmmCase::UnwritableChunkInfo));
    }
    begin(ctx, API, handle.0, DESCEND_INVALID_HANDLE, Operation::Descend { at: info.get(), parent, find })
}

/// # 契約
/// - 拒む: 0 でない旗、読めない MMCKINFO、[`begin`] の拒むものは `Unsupported`
/// - 後: 塊の後へ動くか、作った塊の大きさを書いて 0。NULL と閉じた番号は 0x107 @test(sake::guests mmiomem::the_default_host_matches_windows) @test(sake::guests mmiowrite::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (MmioHandle, Va, Flags)) -> Result<Reply, End>)]
fn mmio_ascend(ctx: &mut Ctx<'_, '_, Winmm>, (handle, info, flags): (MmioHandle, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "mmioAscend";
    if flags.0 != 0 {
        return Err(unsupported(API, WinmmCase::OtherMmioFlags));
    }
    let chunk = read_chunk(ctx, API, info.get())?;
    begin(ctx, API, handle.0, CHUNK_INVALID_HANDLE, Operation::Ascend { at: info.get(), chunk })
}

/// # 契約
/// - 拒む: [`begin`] の拒むもの
/// - 後: 塊の頭を書いて 0 か mmio のエラー。NULL と閉じた番号は 0x107 @test(sake::guests mmiowrite::the_default_host_matches_windows) @test(sake::guests mmiofail::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (MmioHandle, Va, Flags)) -> Result<Reply, End>)]
fn mmio_create_chunk(ctx: &mut Ctx<'_, '_, Winmm>, (handle, info, flags): (MmioHandle, Va, Flags)) -> Result<Reply, End> {
    begin(ctx, "mmioCreateChunk", handle.0, CHUNK_INVALID_HANDLE, Operation::CreateChunk { at: info.get(), flags: flags.0 })
}

/// 名前 `text` の FOURCC を答える (mmioStringToFOURCCA と mmioStringToFOURCCW)。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: [`fourcc`]。大文字にする空でない名前なら [`first_raise`] @test(sake::guests mmiofirst::the_default_host_matches_windows) @test(sake::guests mmiowrite::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 切れ端はどの長さでも (先頭だけを見る)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &[u8], bool) -> Result<Reply, End>)]
fn answer_fourcc(ctx: &mut Ctx<'_, '_, Winmm>, text: &[u8], upper: bool) -> Result<Reply, End> {
    if upper && !text.is_empty() {
        first_raise(ctx)?;
    }
    Ok(Reply::Return(fourcc(text, upper)))
}

/// # 契約
/// - 拒む: 0・MMIO_TOUPPER 以外の旗、NULL か MAX_PATH を超える名前、ASCII でない名前は `Unsupported`
/// - 後: [`answer_fourcc`] の答え。読めない名前は access violation @test(sake::guests mmiofirst::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Va, Flags)) -> Result<Reply, End>)]
fn mmio_string_to_fourcc_a(ctx: &mut Ctx<'_, '_, Winmm>, (text, flags): (Va, Flags)) -> Result<Reply, End> {
    const API: &str = "mmioStringToFOURCCA";
    if flags.0 & !MMIO_TOUPPER != 0 {
        return Err(unsupported(API, WinmmCase::OtherMmioFlags));
    }
    let upper = flags.0 != 0;
    first_use(ctx)?;
    let at = ctx.at();
    let text = match crate::win::kernel32::folders::read_name(ctx.process(), ctx.env(), at, API, text.get())? {
        Ok(text) => text,
        Err(raised) => return Ok(raised),
    };
    if !text.is_ascii() {
        return Err(unsupported(API, WinmmCase::NonAsciiFourcc));
    }
    answer_fourcc(ctx, &text, upper)
}

/// # 契約
/// - 拒む: 0・MMIO_TOUPPER 以外の旗、NULL か MAX_PATH を超える名前、ANSI にできない名前、大文字にする ASCII でない名前は `Unsupported`
/// - 後: [`answer_fourcc`] の答え (名前は ANSI にしてから見る)。読めない名前は access violation @test(sake::guests mmiowrite::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Va, Flags)) -> Result<Reply, End>)]
fn mmio_string_to_fourcc_w(ctx: &mut Ctx<'_, '_, Winmm>, (text, flags): (Va, Flags)) -> Result<Reply, End> {
    const API: &str = "mmioStringToFOURCCW";
    if flags.0 & !MMIO_TOUPPER != 0 {
        return Err(unsupported(API, WinmmCase::OtherMmioFlags));
    }
    let upper = flags.0 != 0;
    first_use(ctx)?;
    let text = match needs::read_wide_name(ctx, API, text.get())? {
        Ok(text) => text,
        Err(raised) => return Ok(raised),
    };
    if upper && !text.is_ascii() {
        return Err(unsupported(API, WinmmCase::NonAsciiFourcc));
    }
    answer_fourcc(ctx, &text, upper)
}
