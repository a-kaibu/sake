//! winmm のメモリの上の RIFF のファイル (`mmioOpenA`・`mmioClose`・`mmioRead`・`mmioDescend`・`mmioAscend`・
//! `mmioStringToFOURCCA`)。
//!
//! 開けるのは、MMIOINFO の fccIOProc が 'MEM ' で、呼び手の入れ物を渡した読むだけのファイル (古い体験版が読み込んだ WAVE を
//! 開く形)。読む関数はそのつど呼び手の入れ物から読む。規則は Windows 実機 guest/mmiomem.golden・guest/mmiofirst.golden。

use std::collections::BTreeMap;

use crate::end::End;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::WinmmCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::{Env, Reply, state};
use kome::ProcessId;

use super::Winmm;
use super::api::{read_words, write_word};

/// 実装している mmio の関数。
pub static APIS: [Api; 6] = [
    api!(Winmm, "mmioOpenA", mmio_open_a, loads Unmeasured),
    api!(Winmm, "mmioClose", mmio_close),
    api!(Winmm, "mmioRead", mmio_read),
    api!(Winmm, "mmioDescend", mmio_descend),
    api!(Winmm, "mmioAscend", mmio_ascend),
    api!(Winmm, "mmioStringToFOURCCA", mmio_string_to_fourcc_a),
];

/// MMSYSERR_NOERROR・MMSYSERR_INVALHANDLE。
const MMSYSERR_NOERROR: u32 = 0;
const MMSYSERR_INVALHANDLE: u32 = 5;
/// NULL の HMMIO の mmioDescend の答え (Windows 実機 guest/mmiomem.golden の null.descend)。
const DESCEND_INVALID_HANDLE: u32 = 0x102;
/// MMIOERR_CANNOTSEEK・MMIOERR_CHUNKNOTFOUND。
const MMIOERR_CANNOTSEEK: u32 = 0x107;
const MMIOERR_CHUNKNOTFOUND: u32 = 0x109;
/// 塊の終わりが 31 ビットに収まらない mmioAscend の答え (guest/mmiomem.golden の up.back・up.large・up.negative)。
const ASCEND_OUT_OF_RANGE: u32 = 0x110;
/// mmioStringToFOURCCA の MMIO_TOUPPER。
const MMIO_TOUPPER: u32 = 0x10;
/// mmioDescend の MMIO_FINDCHUNK・MMIO_FINDRIFF・MMIO_FINDLIST。
const MMIO_FINDCHUNK: u32 = 0x10;
const MMIO_FINDRIFF: u32 = 0x20;
const MMIO_FINDLIST: u32 = 0x40;
/// 塊の名前 'MEM '・'RIFF'・'LIST'。
const MEM: u32 = u32::from_le_bytes(*b"MEM ");
const RIFF: u32 = u32::from_le_bytes(*b"RIFF");
const LIST: u32 = u32::from_le_bytes(*b"LIST");
/// 塊の頭 (名前と大きさ) と、RIFF・LIST の種類の長さ。
const HEADER_LEN: u32 = 8;
const TYPE_LEN: u32 = 4;
/// MMIOINFO の wErrorRet の位置。
const ERROR_RET_AT: u32 = 12;
/// 最初の HMMIO と、その次への増え方。
const FIRST_MMIO: u32 = 0x0000_F001;
const MMIO_STEP: u32 = 2;

/// 開いたメモリのファイル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MemoryFile {
    /// 呼び手の入れ物。
    buffer: u32,
    /// 入れ物の大きさ。
    size: u32,
    /// 次に読む位置 (`size` 以下)。
    at: u32,
}

/// プロセスの mmio の状態。
#[derive(Debug, Default)]
pub struct Mmio {
    /// 開いたファイル。
    open: BTreeMap<u32, MemoryFile>,
    /// 次の HMMIO (0 なら [`FIRST_MMIO`])。
    next: u32,
    /// mmio の関数を一度でも呼んだ (初めての呼び出しは最後のエラーを 0 にする。guest/mmiomem.golden の open、
    /// guest/mmiofirst.golden の plain)。
    used: bool,
    /// 空でない名前を MMIO_TOUPPER で一度でも変えた (初めては最後のエラーを ERROR_SXS_KEY_NOT_FOUND にする。
    /// guest/mmiofirst.golden の upper)。
    raised: bool,
}

/// MMCKINFO。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Chunk {
    /// ckid。
    pub id: u32,
    /// cksize。
    pub size: u32,
    /// fccType。
    pub form: u32,
    /// dwDataOffset。
    pub offset: u32,
    /// dwFlags。
    pub flags: u32,
}

impl Chunk {
    /// 5 語からの塊。
    ///
    /// # 契約
    /// - 後: MMCKINFO の欄の順の塊 @kani(winmm_chunk_words)
    ///
    /// 篩型で絞らない: 語はどの値でも (写すだけ)
    #[flux_rs::spec(fn([u32; 5]) -> Chunk)]
    pub(super) const fn from_words([id, size, form, offset, flags]: [u32; 5]) -> Chunk {
        Chunk { id, size, form, offset, flags }
    }

    /// 5 語の形。
    ///
    /// # 契約
    /// - 後: MMCKINFO の欄の順の語 @kani(winmm_chunk_words)
    ///
    /// 篩型で絞らない: 語はどの値でも (写すだけ)
    #[flux_rs::spec(fn(Self) -> [u32; 5])]
    pub(super) const fn words(self) -> [u32; 5] {
        [self.id, self.size, self.form, self.offset, self.flags]
    }
}

/// mmioDescend の探し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Find {
    /// 次の塊。
    Next,
    /// 名前の塊 (MMIO_FINDCHUNK)。
    Named(u32),
    /// 種類の RIFF か LIST (MMIO_FINDRIFF・MMIO_FINDLIST)。
    Form {
        /// RIFF か LIST。
        id: u32,
        /// 種類。
        form: u32,
    },
}

impl Find {
    /// mmioDescend の旗 `flags` と、渡した塊 `wanted` の探し方。
    ///
    /// # 契約
    /// - 拒む: 0・MMIO_FINDCHUNK・MMIO_FINDRIFF・MMIO_FINDLIST の他の旗 (測っていない) なら `None`
    /// - 後: 0 は次の塊、MMIO_FINDCHUNK は名前 ckid、MMIO_FINDRIFF と MMIO_FINDLIST は種類 fccType の RIFF と LIST @kani(winmm_find_accepts) @test(sake::guests mmiomem::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 旗はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(u32, Chunk) -> Option<Find>)]
    pub(super) const fn of(flags: u32, wanted: Chunk) -> Option<Find> {
        match flags {
            0 => Some(Find::Next),
            MMIO_FINDCHUNK => Some(Find::Named(wanted.id)),
            MMIO_FINDRIFF => Some(Find::Form { id: RIFF, form: wanted.form }),
            MMIO_FINDLIST => Some(Find::Form { id: LIST, form: wanted.form }),
            _ => None,
        }
    }

    /// 名前 `id`・種類 `form` の塊が探すものか。
    ///
    /// # 契約
    /// - 後: 次の塊なら真、名前なら `id` が同じとき、RIFF・LIST なら `id` と `form` が共に同じとき真 @kani(winmm_find_accepts)
    ///
    /// 篩型で絞らない: 語はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(Self, u32, u32) -> bool)]
    pub(super) const fn accepts(self, id: u32, form: u32) -> bool {
        match self {
            Find::Next => true,
            Find::Named(wanted) => wanted == id,
            Find::Form { id: wanted, form: kind } => wanted == id && kind == form,
        }
    }
}

/// 塊の中身の始まり `offset` と大きさ `size` から、塊の後の位置。
///
/// # 契約
/// - 拒む: 偶数に切り上げた大きさ (0xFFFFFFFF は回って 0) を足した位置が 31 ビットを越えれば `None` (guest/mmiomem.golden の up.back・up.large・up.negative)
/// - 後: `offset` に偶数に切り上げた大きさを足した位置 (walk.odd.ascend・up.odd) @kani(winmm_chunk_end) @test(sake::guests mmiomem::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (越えれば拒む)
#[must_use]
#[flux_rs::spec(fn(u32, u32) -> Option<u32>)]
pub(super) const fn chunk_end(offset: u32, size: u32) -> Option<u32> {
    match offset.checked_add(size.wrapping_add(size & 1)) {
        Some(end) if end <= i32::MAX.cast_unsigned() => Some(end),
        Some(_) | None => None,
    }
}

/// 中身の始まりが `offset` の塊の頭が、親 `parent` の終わりより後ろにあるか。
///
/// # 契約
/// - 後: 頭 (`offset` の 8 バイト前) が親の中身の終わり以後なら真 (guest/mmiomem.golden の bound.6c は真、bound.6d は偽) @kani(winmm_beyond_parent) @test(sake::guests mmiomem::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (広い整数で比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32, Chunk) -> bool)]
pub(super) fn beyond_parent(offset: u32, parent: Chunk) -> bool {
    let start = u64::from(parent.offset).saturating_add(u64::from(HEADER_LEN));
    u64::from(offset) >= start.saturating_add(u64::from(parent.size))
}

/// 名前の文字 (`text` の先頭の 4 文字。足りなければ空白) の FOURCC。
///
/// # 契約
/// - 後: 4 文字に足りない所を空白にし、`upper` なら ASCII の小文字を大文字にした、小さい端の語 @kani(winmm_fourcc_padding) @test(sake::guests mmiomem::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (先頭だけを見る)
#[must_use]
#[flux_rs::spec(fn(&[u8], bool) -> u32)]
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
#[flux_rs::spec(fn(u32) -> Option<(u32, u32)>)]
pub(super) const fn issue(next: u32) -> Option<(u32, u32)> {
    let handle = if next == 0 { FIRST_MMIO } else { next };
    match handle.checked_add(MMIO_STEP) {
        Some(after) => Some((handle, after)),
        None => None,
    }
}

/// メモリのファイルとして開ける MMIOINFO (fccIOProc・pIOProc・cchBuffer・pchBuffer) か。
///
/// # 契約
/// - 後: 'MEM ' で、手続きが無く、入れ物が NULL でなく、大きさが負でなければ真 @kani(winmm_mmio_memory_info)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32, u32, u32, u32) -> bool)]
pub(super) const fn in_memory(code: u32, procedure: u32, size: u32, buffer: u32) -> bool {
    code == MEM && procedure == 0 && buffer != 0 && size.cast_signed() >= 0
}

impl MemoryFile {
    /// `count` を求めたときに今の位置から読める長さ。
    ///
    /// # 契約
    /// - 後: 残りと `count` の短い方。負の `count` は 0 (guest/mmiomem.golden の read.minus) @test(sake::guests mmiomem::the_default_host_matches_windows) @kani(winmm_mmio_readable)
    ///
    /// 篩型で絞らない: 数はどの値でも (短い方を返すだけ)
    #[flux_rs::spec(fn(Self, u32) -> u32)]
    const fn readable(self, count: u32) -> u32 {
        let left = self.size.saturating_sub(self.at);
        if count.cast_signed() < 0 {
            0
        } else if count < left {
            count
        } else {
            left
        }
    }

    /// 今の位置から `into` に入るだけ読み、位置を進める。
    ///
    /// # 契約
    /// - 拒む: 呼び手の入れ物を読めなければ `api` の `Unsupported`。kome の失敗なら `End`
    /// - 後: 残りと `into` の短い方だけ先頭から写し、その長さを返す (`into` の残りは変えない) @test(sake::guests mmiomem::the_default_host_matches_windows)
    /// - 変える: self, env, into
    /// - 失敗: 変えうる self, env, into — 読む途中で止まる
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (短い方だけ写す)
    #[flux_rs::spec(fn(&mut Self, ProcessId, &mut Env, &str, &mut [u8]) -> Result<u32, End>)]
    fn read(&mut self, process: ProcessId, env: &mut Env<'_>, api: &'static str, into: &mut [u8]) -> Result<u32, End> {
        let count = self.readable(u32::try_from(into.len()).or(Err(state("mmio の読み先の長さ")))?);
        if let Some(part) = into.get_mut(..crate::guest::host_len(count)) {
            abi::read_into(process, env, Va::new(self.buffer.wrapping_add(self.at)), part).or_unsupported(api, WinmmCase::UnreadableMemoryFile)?;
        }
        self.at = self.at.saturating_add(count);
        Ok(count)
    }

    /// 位置 `target` へ移る。
    ///
    /// # 契約
    /// - 後: 入れ物の終わりまでなら移って真、越えれば位置を変えずに偽 (guest/mmiomem.golden の up.ascend・up.read) @test(sake::guests mmiomem::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> bool)]
    const fn seek(&mut self, target: u32) -> bool {
        if target > self.size {
            return false;
        }
        self.at = target;
        true
    }

    /// 塊の頭を読んで、`find` の塊の中身へ降りる。`chunk` に見つけた塊の欄を書く。
    ///
    /// # 契約
    /// - 拒む: 飛ばす塊の終わりが 31 ビットを越える (測っていない) か、入れ物を読めなければ `Unsupported`
    /// - 後: 塊の頭を順に読み (途中で切れていれば読めた分だけ欄に書いて MMIOERR_CHUNKNOTFOUND)、中身の始まりを書き、親の終わりより後ろなら MMIOERR_CHUNKNOTFOUND、種類 (RIFF・LIST は次の 4 バイト、他は 0) を書き、探すものなら 0。違えば塊の後へ移り、入れ物の終わりを越えれば MMIOERR_CANNOTSEEK @test(sake::guests mmiomem::the_default_host_matches_windows)
    /// - 変える: self, env, chunk
    /// - 失敗: 変えうる self, env, chunk — 途中の塊まで進んで止まる
    ///
    /// 篩型で絞らない: 塊の欄はどの値でも (ゲストの入れ物が決める)
    #[flux_rs::spec(fn(&mut Self, ProcessId, &mut Env, &mut Chunk, Option<Chunk>, Find) -> Result<u32, End>)]
    fn descend(&mut self, process: ProcessId, env: &mut Env<'_>, chunk: &mut Chunk, parent: Option<Chunk>, find: Find) -> Result<u32, End> {
        const API: &str = "mmioDescend";
        loop {
            let mut header = crate::guest::le_bytes(&[chunk.id, chunk.size]);
            let count = self.read(process, env, API, &mut header)?;
            let words = header.as_chunks::<4>().0;
            chunk.id = words.first().map_or(chunk.id, |word| u32::from_le_bytes(*word));
            chunk.size = words.get(1).map_or(chunk.size, |word| u32::from_le_bytes(*word));
            if count < HEADER_LEN {
                return Ok(MMIOERR_CHUNKNOTFOUND);
            }
            chunk.offset = self.at;
            if parent.is_some_and(|parent| beyond_parent(chunk.offset, parent)) {
                return Ok(MMIOERR_CHUNKNOTFOUND);
            }
            if chunk.id == RIFF || chunk.id == LIST {
                let mut form = chunk.form.to_le_bytes();
                let count = self.read(process, env, API, &mut form)?;
                chunk.form = u32::from_le_bytes(form);
                if count < TYPE_LEN {
                    return Ok(MMIOERR_CHUNKNOTFOUND);
                }
            } else {
                chunk.form = 0;
            }
            if find.accepts(chunk.id, chunk.form) {
                return Ok(MMSYSERR_NOERROR);
            }
            let end = chunk_end(chunk.offset, chunk.size).ok_or(unsupported(API, WinmmCase::SkippedChunkOutOfRange))?;
            if !self.seek(end) {
                return Ok(MMIOERR_CANNOTSEEK);
            }
        }
    }
}

#[cfg(kani)]
mod proofs;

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

/// 開いている `handle` のファイル。
///
/// # 契約
/// - 拒む: 開いていない番号 (NULL の答えは関数ごとに呼び手が先に返す) なら `api` の `Unsupported`
/// - 後: そのファイルの写し @test(sake::guests mmiomem::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Winmm, &str, u32) -> Result<MemoryFile, End>)]
fn opened(winmm: &Winmm, api: &'static str, handle: u32) -> Result<MemoryFile, End> {
    winmm.mmio.open.get(&handle).copied().ok_or(unsupported(api, WinmmCase::UnopenedMmio))
}

/// MMCKINFO を読む。
///
/// # 契約
/// - 拒む: 読めなければ `api` の `Unsupported`。kome の失敗なら `End`
/// - 後: `addr` の MMCKINFO @test(sake::guests mmiomem::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(ProcessId, &mut Env, &str, u32) -> Result<Chunk, End>)]
fn read_chunk(process: ProcessId, env: &mut Env<'_>, api: &'static str, addr: u32) -> Result<Chunk, End> {
    read_words::<5>(process, env, addr)?.map(Chunk::from_words).ok_or(unsupported(api, WinmmCase::UnreadableChunkInfo))
}

/// # 契約
/// - 拒む: 名前の指定、0 (MMIO_READ) 以外の旗、NULL か読めないか書けない MMIOINFO、fccIOProc が 'MEM ' でないか手続きを渡したもの、入れ物が NULL か大きさが負のもの、HMMIO の値を使い切ると `Unsupported`
/// - 後: 呼び手の入れ物を読むファイルを開き、wErrorRet を 0 にして HMMIO を返す。MMIOINFO の他の欄は変えない。プロセスで初めての mmio の呼び出しだけが最後のエラーを 0 にする @test(sake::guests mmiomem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — wErrorRet を書いた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, u32, u32)) -> Result<Reply, End>)]
fn mmio_open_a(ctx: &mut Ctx<'_, '_, Winmm>, (name, info, flags): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "mmioOpenA";
    if name != 0 || flags != 0 {
        return Err(unsupported(API, WinmmCase::OtherMmioOpen));
    }
    first_use(ctx)?;
    let (winmm, core, env) = ctx.parts();
    // MMIOINFO の dwFlags・fccIOProc・pIOProc・wErrorRet・htask・cchBuffer・pchBuffer。
    let Some([_, code, proc_addr, _, _, size, buffer]) = read_words::<7>(core.process, env, info)? else {
        return Err(unsupported(API, WinmmCase::UnreadableMmioInfo));
    };
    if !in_memory(code, proc_addr, size, buffer) {
        return Err(unsupported(API, WinmmCase::OtherMmioOpen));
    }
    let mmio = &mut winmm.mmio;
    let (handle, next) = issue(mmio.next).ok_or(unsupported(API, WinmmCase::MmioHandlesExhausted))?;
    if !write_word(core.process, env, info.wrapping_add(ERROR_RET_AT), 0)? {
        return Err(unsupported(API, WinmmCase::UnwritableMmioInfo));
    }
    mmio.next = next;
    mmio.open.insert(handle, MemoryFile { buffer, size, at: 0 });
    Ok(Reply::Return(handle))
}

/// # 契約
/// - 拒む: 0 以外の旗、NULL でない開いていない番号は `Unsupported`
/// - 後: 開いたファイルを閉じて 0。NULL は MMSYSERR_INVALHANDLE。最後のエラーは [`first_use`] の他は変えない @test(sake::guests mmiomem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, u32)) -> Result<Reply, End>)]
fn mmio_close(ctx: &mut Ctx<'_, '_, Winmm>, (handle, flags): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "mmioClose";
    if flags != 0 {
        return Err(unsupported(API, WinmmCase::OtherMmioFlags));
    }
    first_use(ctx)?;
    if handle == 0 {
        return Ok(Reply::Return(MMSYSERR_INVALHANDLE));
    }
    opened(ctx.dll(), API, handle)?;
    ctx.dll_mut().mmio.open.remove(&handle);
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

/// # 契約
/// - 拒む: NULL でない開いていない番号、読めない入れ物、書けない読み先は `Unsupported`
/// - 後: 今の位置から残りと `count` の短い方だけ写し、位置を進めてその長さを返す。負の数は何も読まずに 0、NULL の番号は -1。最後のエラーは [`first_use`] の他は変えない @test(sake::guests mmiomem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, u32, u32)) -> Result<Reply, End>)]
fn mmio_read(ctx: &mut Ctx<'_, '_, Winmm>, (handle, out, count): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "mmioRead";
    first_use(ctx)?;
    if handle == 0 {
        return Ok(Reply::Return(u32::MAX));
    }
    let mut file = opened(ctx.dll(), API, handle)?;
    let mut bytes = vec![0u8; crate::guest::host_len(file.readable(count))];
    let (winmm, core, env) = ctx.parts();
    let read = file.read(core.process, env, API, &mut bytes)?;
    abi::write_bytes(core.process, env, Va::new(out), &bytes).or_unsupported(API, WinmmCase::UnwritableBuffer)?;
    winmm.mmio.open.insert(handle, file);
    Ok(Reply::Return(read))
}

/// # 契約
/// - 拒む: NULL でない開いていない番号、[`Find::of`] の拒む旗、親と同じ塊、読めないか書けない MMCKINFO、[`MemoryFile::descend`] の拒むものは `Unsupported`
/// - 後: dwFlags を 0 にし、[`MemoryFile::descend`] の答えと塊の欄を書く。NULL の番号は dwFlags だけを 0 にして 0x102。最後のエラーは [`first_use`] の他は変えない @test(sake::guests mmiomem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 塊の欄を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn mmio_descend(ctx: &mut Ctx<'_, '_, Winmm>, (handle, info, parent, flags): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "mmioDescend";
    if info == parent {
        return Err(unsupported(API, WinmmCase::ChunkIsItsParent));
    }
    first_use(ctx)?;
    let file = if handle == 0 { None } else { Some(opened(ctx.dll(), API, handle)?) };
    let (winmm, core, env) = ctx.parts();
    let mut chunk = read_chunk(core.process, env, API, info)?;
    let find = Find::of(flags, chunk).ok_or(unsupported(API, WinmmCase::OtherMmioFlags))?;
    let parent = if parent == 0 { None } else { Some(read_chunk(core.process, env, API, parent)?) };
    chunk.flags = 0;
    let answer = match file {
        None => DESCEND_INVALID_HANDLE,
        Some(mut file) => {
            let answer = file.descend(core.process, env, &mut chunk, parent, find)?;
            winmm.mmio.open.insert(handle, file);
            answer
        }
    };
    abi::write_bytes(core.process, env, Va::new(info), &crate::guest::le_bytes(&chunk.words())).or_unsupported(API, WinmmCase::UnwritableChunkInfo)?;
    Ok(Reply::Return(answer))
}

/// # 契約
/// - 拒む: 0 以外の旗、開いていない番号 (NULL を含む)、読めない MMCKINFO は `Unsupported`
/// - 後: 塊の後の位置 ([`chunk_end`]) へ移って 0。31 ビットを越えれば 0x110、入れ物の終わりを越えれば MMIOERR_CANNOTSEEK で、どちらも位置を変えない。MMCKINFO は変えない。最後のエラーは [`first_use`] の他は変えない @test(sake::guests mmiomem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書くか塊を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, u32, u32)) -> Result<Reply, End>)]
fn mmio_ascend(ctx: &mut Ctx<'_, '_, Winmm>, (handle, info, flags): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "mmioAscend";
    if flags != 0 {
        return Err(unsupported(API, WinmmCase::OtherMmioFlags));
    }
    first_use(ctx)?;
    let mut file = opened(ctx.dll(), API, handle)?;
    let (winmm, core, env) = ctx.parts();
    let chunk = read_chunk(core.process, env, API, info)?;
    let Some(end) = chunk_end(chunk.offset, chunk.size) else { return Ok(Reply::Return(ASCEND_OUT_OF_RANGE)) };
    if !file.seek(end) {
        return Ok(Reply::Return(MMIOERR_CANNOTSEEK));
    }
    winmm.mmio.open.insert(handle, file);
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

/// # 契約
/// - 拒む: 0・MMIO_TOUPPER 以外の旗、NULL か読めないか MAX_PATH を超える名前、ASCII でない名前は `Unsupported`
/// - 後: [`fourcc`]。最後のエラーは、[`first_use`] と、プロセスで初めて空でない名前を MMIO_TOUPPER で変えるときに ERROR_SXS_KEY_NOT_FOUND にする他は変えない @test(sake::guests mmiofirst::the_default_host_matches_windows) @test(sake::guests mmiomem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, u32)) -> Result<Reply, End>)]
fn mmio_string_to_fourcc_a(ctx: &mut Ctx<'_, '_, Winmm>, (text, flags): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "mmioStringToFOURCCA";
    if flags & !MMIO_TOUPPER != 0 {
        return Err(unsupported(API, WinmmCase::OtherMmioFlags));
    }
    let upper = flags != 0;
    first_use(ctx)?;
    let at = ctx.at();
    let (_, core, env) = ctx.parts();
    let text = match crate::win::kernel32::folders::read_name(core.process, env, at, API, text)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    if !text.is_ascii() {
        return Err(unsupported(API, WinmmCase::NonAsciiFourcc));
    }
    if upper && !text.is_empty() && !core::mem::replace(&mut ctx.dll_mut().mmio.raised, true) {
        ctx.set_last_error(WinError::SXS_KEY_NOT_FOUND)?;
    }
    Ok(Reply::Return(fourcc(&text, upper)))
}
