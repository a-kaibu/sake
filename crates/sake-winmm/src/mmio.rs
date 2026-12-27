//! winmm の RIFF のファイル (mmio の関数)。
//!
//! 関数の進み方は [`machine`] が持ち、[`run`] がゲストのメモリ・呼び手の手続き・kernel32 のファイルとつなぐ。ここは引数を読んで
//! 進め始める入口と、開いたファイルの表。規則は Windows 実機 guest/mmiomem.golden・guest/mmiofirst.golden・guest/mmiowrite.golden・
//! guest/mmiofile.golden・guest/mmioproc.golden・guest/mmiostep.golden・guest/mmiofail.golden・guest/mmioname.golden・
//! guest/mmiowide.golden。

mod installing;
use self::installing::{mmio_install_io_proc_a, mmio_install_io_proc_w, mmio_send_message};
mod chunks;
use self::chunks::{mmio_descend, mmio_ascend, mmio_create_chunk, mmio_string_to_fourcc_a, mmio_string_to_fourcc_w};
mod buffered;
use self::buffered::{mmio_close, mmio_read, mmio_write, mmio_seek, mmio_get_info, mmio_set_info, mmio_set_buffer, mmio_flush, mmio_advance};
pub(super) mod machine;
mod opening;
mod procs;
mod riff;
pub(crate) mod run;
mod stream;
mod want;
#[cfg(kani)]
mod proofs;

use sake_save::Save;
use sake::win::args::Flags;
use sake_ordered::BTreeMap;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

use sake_winmm_core::riff::Chunk;
use sake_winmm_core::mmio::open::Handles;
use sake_winmm_core::mmio::{ALLOCATED, File, INFO_WORDS};
use self::opening::ASKING;
use self::procs::{DISK, MEMORY, Procedures, Request, extension};
use self::riff::FLAGS_AT;
use self::run::{Asked, Job, advance};
use self::want::{DONE, Device, FAILED, Operation};
use super::Winmm;
use super::api::read_words;
use super::needs::{self, Entry};

/// 実装している mmio の関数。
pub static APIS: [Api; 19] = [
    api!(Winmm, "mmioOpenA", mmio_open_a, loads Unmeasured),
    api!(Winmm, "mmioOpenW", mmio_open_w, loads Unmeasured),
    api!(Winmm, "mmioClose", mmio_close),
    api!(Winmm, "mmioRead", mmio_read),
    api!(Winmm, "mmioWrite", mmio_write),
    api!(Winmm, "mmioSeek", mmio_seek),
    api!(Winmm, "mmioGetInfo", mmio_get_info),
    api!(Winmm, "mmioSetInfo", mmio_set_info),
    api!(Winmm, "mmioSetBuffer", mmio_set_buffer),
    api!(Winmm, "mmioFlush", mmio_flush),
    api!(Winmm, "mmioAdvance", mmio_advance),
    api!(Winmm, "mmioInstallIOProcA", mmio_install_io_proc_a),
    api!(Winmm, "mmioInstallIOProcW", mmio_install_io_proc_w),
    api!(Winmm, "mmioSendMessage", mmio_send_message),
    api!(Winmm, "mmioDescend", mmio_descend),
    api!(Winmm, "mmioAscend", mmio_ascend),
    api!(Winmm, "mmioCreateChunk", mmio_create_chunk),
    api!(Winmm, "mmioStringToFOURCCA", mmio_string_to_fourcc_a),
    api!(Winmm, "mmioStringToFOURCCW", mmio_string_to_fourcc_w),
];

/// MMSYSERR_INVALHANDLE。
const INVALID_HANDLE: u32 = 5;
/// NULL の HMMIO の mmioDescend の答え (Windows 実機 guest/mmiomem.golden の null.descend)。
const DESCEND_INVALID_HANDLE: u32 = 0x102;
/// NULL の HMMIO の mmioCreateChunk と mmioAscend の答え (guest/mmiowrite.golden の zero.create・zero.ascend)。
const CHUNK_INVALID_HANDLE: u32 = 0x107;
/// mmioStringToFOURCC の MMIO_TOUPPER。
const MMIO_TOUPPER: u32 = 0x10;
/// 開いたファイル。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Opened {
    /// 状態。
    #[save(1)]
    file: File,
    /// 中身を持つもの。
    #[save(2)]
    device: Device,
}

/// プロセスの mmio の状態。
#[derive(Debug, Default, Save)]
pub struct Mmio {
    /// 開いたファイル。
    #[save(1)]
    open: BTreeMap<u32, Opened>,
    /// 据えた手続き。
    #[save(2)]
    procedures: Procedures,
    /// 次の HMMIO (0 なら [`FIRST_MMIO`])。
    #[save(3)]
    next: u32,
    /// mmio の関数を一度でも呼んだ (初めての呼び出しは最後のエラーを 0 にする。guest/mmiomem.golden の open、
    /// guest/mmiofirst.golden の plain)。
    #[save(4)]
    used: bool,
    /// 空でない名前を一度でも大文字にした (初めては最後のエラーを ERROR_SXS_KEY_NOT_FOUND にする。
    /// guest/mmiofirst.golden の upper、guest/mmioname.golden の ext.plus)。
    #[save(5)]
    raised: bool,
}

/// 名前の文字 (`text` の先頭の 4 文字。足りなければ空白) の FOURCC。
///
/// # 契約
/// - 後: 4 文字に足りない所を空白にし、`upper` なら ASCII の小文字を大文字にした、小さい端の語 @kani(winmm_fourcc_padding) @test(sake::guests mmiomem::the_default_host_matches_windows)
#[must_use]
pub(super) fn fourcc(text: &[u8], upper: bool) -> u32 {
    let mut code = [b' '; 4];
    for (slot, byte) in code.iter_mut().zip(text) {
        *slot = if upper { byte.to_ascii_uppercase() } else { *byte };
    }
    u32::from_le_bytes(code)
}

/// プロセスで初めての mmio の呼び出しなら、最後のエラーを 0 にする。
///
/// # 契約
/// - 拒む: 最後のエラーを書く kome の失敗なら `End`
/// - 後: 初めてなら最後のエラーが 0 で、以後は変えない @test(sake::guests mmiofirst::the_default_host_matches_windows)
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
fn opened(winmm: &Winmm, api: &'static str, handle: u32) -> Result<Option<Opened>, End> {
    let found = winmm.mmio.open.get(&handle).copied();
    if found.is_none() && handle != 0 && !Handles(winmm.mmio.next).issued(handle) {
        return Err(unsupported(api, WinmmCase::UnopenedMmio));
    }
    Ok(found)
}

/// 開いた `handle` のファイルで関数 `operation` を進め始める。
///
/// # 契約
/// - 拒む: [`opened`] と [`advance`] の拒むもの
/// - 後: 開いていなければ `absent`、他は [`advance`] の答え @test(sake::guests mmiowrite::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, u32, Operation) -> Result<Reply, End>)]
fn begin(ctx: &mut Ctx<'_, '_, Winmm>, handle: u32, absent: u32, operation: Operation) -> Result<Reply, End> {
    first_use(ctx)?;
    let Some(Opened { file, device }) = opened(ctx.dll(), operation.api(), handle)? else { return Ok(Reply::Return(absent)) };
    advance(ctx, Job { handle, device, operation, start: file, past: Vec::new(), name: Vec::new(), asked: None, waiting: None })
}

/// MMCKINFO を読む。
///
/// # 契約
/// - 拒む: 読めなければ `api` の `Unsupported`。kome の失敗なら `End`
/// - 後: `addr` の MMCKINFO @test(sake::guests mmiomem::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32) -> Result<Chunk, End>)]
fn read_chunk(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, addr: u32) -> Result<Chunk, End> {
    read_words::<5>(ctx.process(), ctx.env(), addr)?.map(Chunk::from).ok_or(unsupported(api, WinmmCase::UnreadableChunkInfo))
}

/// MMIOINFO を読む。
///
/// # 契約
/// - 拒む: 読めなければ `api` の `Unsupported`。kome の失敗なら `End`
/// - 後: `addr` の MMIOINFO @test(sake::guests mmiowrite::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32) -> Result<File, End>)]
fn read_info(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, addr: u32) -> Result<File, End> {
    read_words::<INFO_WORDS>(ctx.process(), ctx.env(), addr)?.map(File::from_words).ok_or(unsupported(api, WinmmCase::UnreadableMmioInfo))
}

/// winmm の中の手続きの番地 ('MEM ' か、他は 'DOS ')。
///
/// # 契約
/// - 拒む: 境界の入口が尽きたら `Unsupported`
/// - 後: 符号ごとに一つの、NULL でない番地 @test(sake::guests mmioproc::the_default_host_matches_windows) @test(sake::guests mmiowide::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 新しい入口を足した後で範囲を超えると分かる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Result<u32, End>)]
fn built_in(ctx: &mut Ctx<'_, '_, Winmm>, code: u32) -> Result<u32, End> {
    needs::entry(ctx, Entry::Procedure(if code == MEMORY { "mmioMemIOProc" } else { "mmioDOSIOProc" }))
}

/// 開くファイル `file` と名前 `name` の、中身を持つものを決める。
///
/// # 契約
/// - 拒む: 最後のエラーを書けないか境界の入口が尽きれば `End`。ASCII でない拡張子は `NonAsciiFourcc`、拡張子が 'MEM ' か 'DOS ' になる名前 (Windows で測っていない) は `OtherMmioOpen`
/// - 後: 渡された手続き、符号の手続き (据えたものが先、次に 'MEM ' と 'DOS ')、名前の `+` の前の拡張子の手続き、どれも無ければ (据えていない符号も) kernel32 のファイル。決めた手続きと、渡されなかった符号を `file` に置く @test(sake::guests mmioproc::the_default_host_matches_windows) @test(sake::guests mmioname::the_default_host_matches_windows) @test(sake::guests mmiowide::the_default_host_matches_windows)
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
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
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
        sake_kernel32::folders::read_name(ctx.process(), ctx.env(), at, api, name.get())?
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
    let (handle, next) = Handles(mmio.next).issue().ok_or(unsupported(api, WinmmCase::MmioHandlesExhausted))?;
    mmio.next = next;
    let asked = Some(Asked { info: info.get(), name: name.get(), wide });
    advance(ctx, Job { handle, device, operation: Operation::Open { named: name.get() != 0 }, start: file, past: Vec::new(), name: text, asked, waiting: None })
}

/// # 契約
/// - 拒む: [`open`] の拒むもの
/// - 後: ANSI の名前の [`open`] @test(sake::guests mmiofile::the_default_host_matches_windows) @test(sake::guests mmiomem::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Va, Va, Flags)) -> Result<Reply, End>)]
fn mmio_open_a(ctx: &mut Ctx<'_, '_, Winmm>, (name, info, flags): (Va, Va, Flags)) -> Result<Reply, End> {
    open(ctx, "mmioOpenA", false, (name, info, flags))
}

/// # 契約
/// - 拒む: [`open`] の拒むもの
/// - 後: UTF-16 の名前の [`open`]。名前は ANSI にして、手続きにも ANSI で渡す @test(sake::guests mmiowide::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Va, Va, Flags)) -> Result<Reply, End>)]
fn mmio_open_w(ctx: &mut Ctx<'_, '_, Winmm>, (name, info, flags): (Va, Va, Flags)) -> Result<Reply, End> {
    open(ctx, "mmioOpenW", true, (name, info, flags))
}
