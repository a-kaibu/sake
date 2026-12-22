//! 音の圧縮の変換の流れ: 開く・大きさを聞く・頭を用意する・変換する・閉じることと、形式の勧めと管理の数。
//!
//! 決まりは Windows 実機 (guest/acmstream.golden) で測った。流れの関数は最後のエラーを変えない。駆動部を探す acmStreamOpen と
//! acmFormatSuggest は、引数を確かめた後で最後のエラーを 0 にする。

use std::collections::BTreeMap;

use super::Msacm32;
use super::driver::{INVALHANDLE, INVALPARAM, NOERROR, NOTPOSSIBLE, counts, known, numbered};
use super::format::{Codec, Conversion, Fields, Format, TAG_IMA, TAG_MS, TAG_PCM, Wanted};
use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Msacm32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::state;

#[cfg(kani)]
mod proofs;

/// 流れの関数。
pub static APIS: [Api; 9] = [
    api!(Msacm32, "acmFormatSuggest", acm_format_suggest),
    api!(Msacm32, "acmMetrics", acm_metrics),
    api!(Msacm32, "acmStreamClose", acm_stream_close),
    api!(Msacm32, "acmStreamConvert", acm_stream_convert),
    api!(Msacm32, "acmStreamOpen", acm_stream_open),
    api!(Msacm32, "acmStreamPrepareHeader", acm_stream_prepare_header),
    api!(Msacm32, "acmStreamReset", acm_stream_reset),
    api!(Msacm32, "acmStreamSize", acm_stream_size),
    api!(Msacm32, "acmStreamUnprepareHeader", acm_stream_unprepare_header),
];

/// MMSYSERR_NODRIVER。
const NODRIVER: u32 = 6;
/// MMSYSERR_NOTSUPPORTED。
const NOTSUPPORTED: u32 = 8;
/// MMSYSERR_INVALFLAG。
const INVALFLAG: u32 = 10;
/// ACMERR_UNPREPARED。
const UNPREPARED: u32 = 0x202;
/// 最初の HACMSTREAM。
const FIRST_STREAM: u32 = 0x0000_C001;
/// ACMSTREAMHEADER のバイト数。
const HEADER: u32 = 84;
/// ACMSTREAMHEADER_STATUSF_DONE。
const DONE: u32 = 0x0001_0000;
/// ACMSTREAMHEADER_STATUSF_PREPARED。
const PREPARED: u32 = 0x0002_0000;
/// ACM_STREAMOPENF_QUERY・ACM_STREAMOPENF_ASYNC・ACM_STREAMOPENF_NONREALTIME。
const OPEN_QUERY: u32 = 1;
const OPEN_ASYNC: u32 = 2;
const OPEN_NONREALTIME: u32 = 4;
/// CALLBACK_TYPEMASK。
const CALLBACKS: u32 = 0x0007_0000;
/// ACM_STREAMCONVERTF_BLOCKALIGN と、受け取る全ての旗 (START と END を加えたもの)。
const CONVERT_BLOCKALIGN: u32 = 4;
const CONVERT_FLAGS: u32 = 0x34;
/// ACM_FORMATSUGGESTF_WFORMATTAG・NCHANNELS・NSAMPLESPERSEC・WBITSPERSAMPLE。
const SUGGEST_TAG: u32 = 0x0001_0000;
const SUGGEST_CHANNELS: u32 = 0x0002_0000;
const SUGGEST_RATE: u32 = 0x0004_0000;
const SUGGEST_BITS: u32 = 0x0008_0000;
/// ACM_FORMATSUGGESTF_TYPEMASK。
const SUGGEST_FLAGS: u32 = 0x00FF_0000;
/// WAVEFORMATEX・IMAADPCMWAVEFORMAT・標準の ADPCMWAVEFORMAT のバイト数。
const PLAIN_SIZE: u32 = 18;
const IMA_SIZE: u32 = 20;
const MS_SIZE: u32 = 50;

/// 頭を用意したときの、元と先の番地と大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Buffers {
    /// 元の番地。
    source: u32,
    /// 元のバイト数。
    given: u32,
    /// 先の番地。
    target: u32,
    /// 先のバイト数。
    room: u32,
}

impl Buffers {
    /// 用意した頭 `self` で、今の頭 `now` を変換できるか。
    ///
    /// # 契約
    /// - 後: 番地が同じで、大きさが用意したとき以下で、先が空でなければ真 @kani(acm_prepared_buffers) @test(sake::guests acmstream::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &Buffers) -> bool)]
    const fn hold(&self, now: &Buffers) -> bool {
        self.source == now.source && self.target == now.target && now.given <= self.given && now.room <= self.room && now.room != 0
    }
}

/// 開いている流れ。
#[derive(Debug)]
pub struct Stream {
    /// 変換。
    conversion: Conversion,
    /// 用意した頭の番地から、そのときの番地と大きさへ。
    prepared: BTreeMap<u32, Buffers>,
}

/// ゲストの ACMSTREAMHEADER の、流れの関数が見る欄。
#[derive(Clone, Copy, Debug)]
struct Header {
    /// cbStruct。
    size: u32,
    /// fdwStatus。
    status: u32,
    /// pbSrc・cbSrcLength・pbDst・cbDstLength。
    buffers: Buffers,
}

impl Header {
    /// `addr` から読む。
    ///
    /// # 契約
    /// - 拒む: 読めなければ `api` の `End`
    /// - 後: 頭の欄 @test(sake::guests acmstream::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (読めなければ拒む)
    #[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, u32) -> Result<Header, End>)]
    fn read(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, addr: u32) -> Result<Header, End> {
        let [size, status, _, source, given, _, _, target, room]: [u32; 9] =
            abi::read_value(ctx.process(), ctx.env(), Va::new(addr)).or_unsupported(api, Msacm32Case::UnreadableArgs)?;
        Ok(Header { size, status, buffers: Buffers { source, given, target, room } })
    }
}

/// `addr` の `at` バイト目に語を書く。
///
/// # 契約
/// - 拒む: 書けなければ `api` の `End`
/// - 後: 小さい端の順の語 @test(sake::guests acmstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書けなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, u32, u32, u32) -> Result<(), End>)]
fn put(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, addr: u32, at: u32, word: u32) -> Result<(), End> {
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(addr.wrapping_add(at)), &word.to_le_bytes()).or_unsupported(api, Msacm32Case::UnwritableOut)
}

/// 変換 `conversion` の駆動部を使った後の最後のエラー。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 別のファイルの駆動部なら最後のエラーは 0、PCM どうしなら変わらない @test(sake::guests acmadpcm::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &Conversion) -> Result<(), End>)]
fn touch(ctx: &mut Ctx<'_, '_, Msacm32>, conversion: &Conversion) -> Result<(), End> {
    if conversion.by_codec() {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(())
}

/// 流れ `handle`。
///
/// # 契約
/// - 拒む: 開いていなければ `api` の `End`
/// - 後: 開いている流れ @test(sake::guests acmstream::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表に無ければ拒む)
#[flux_rs::spec(fn(&Ctx<Msacm32>, &str, u32) -> Result<&Stream, End>)]
fn stream<'c>(ctx: &'c Ctx<'_, '_, Msacm32>, api: &'static str, handle: u32) -> Result<&'c Stream, End> {
    ctx.dll().streams.get(&handle).ok_or(unsupported(api, Msacm32Case::UnknownStream))
}

/// acmStreamOpen。
///
/// # 契約
/// - 拒む: 駆動部・フィルター・知らせの受け手を渡したもの、扱わない形式、読めない形式、書けない出力先、尽きた HACMSTREAM なら `End`
/// - 後: 出力先は始めに NULL。表に無い HACMDRIVER は MMSYSERR_INVALHANDLE、知らない旗は MMSYSERR_INVALFLAG、NULL の形式と問いでない NULL の出力先は MMSYSERR_INVALPARAM。他は最後のエラーを 0 にして、変換が無いか非同期なら ACMERR_NOTPOSSIBLE、問いなら流れを作らずに、他は新しい流れを書いて MMSYSERR_NOERROR @test(sake::guests acmstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力先か最後のエラーを書いた後で止まることがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn acm_stream_open(
    ctx: &mut Ctx<'_, '_, Msacm32>,
    (out, driver, from, to, filter, callback, _instance, flags): (u32, u32, u32, u32, u32, u32, u32, u32),
) -> Result<Reply, End> {
    const API: &str = "acmStreamOpen";
    if out != 0 {
        put(ctx, API, out, 0, 0)?;
    }
    if flags & CALLBACKS != 0 || callback != 0 {
        return Err(unsupported(API, Msacm32Case::StreamCallback));
    }
    if flags & !(OPEN_QUERY | OPEN_ASYNC | OPEN_NONREALTIME) != 0 {
        return Ok(Reply::Return(INVALFLAG));
    }
    let query = flags & OPEN_QUERY != 0;
    if from == 0 || to == 0 || (out == 0 && !query) {
        return Ok(Reply::Return(INVALPARAM));
    }
    if driver != 0 {
        if ctx.dll().open.contains_key(&driver) {
            return Err(unsupported(API, Msacm32Case::StreamDriver));
        }
        return Ok(Reply::Return(INVALHANDLE));
    }
    if filter != 0 {
        return Err(unsupported(API, Msacm32Case::StreamFilter));
    }
    let from = Format::read(ctx, API, from)?;
    let to = Format::read(ctx, API, to)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    let Some(conversion) = from.zip(to).and_then(|(from, to)| Conversion::new(&from, &to)) else {
        return Ok(Reply::Return(NOTPOSSIBLE));
    };
    if flags & OPEN_ASYNC != 0 {
        return Ok(Reply::Return(NOTPOSSIBLE));
    }
    if query {
        return Ok(Reply::Return(NOERROR));
    }
    let made = ctx.dll().streamed;
    let handle = numbered(FIRST_STREAM, made).ok_or(unsupported(API, Msacm32Case::StreamsRunOut))?;
    put(ctx, API, out, 0, handle)?;
    let state = ctx.dll_mut();
    state.streamed = made.saturating_add(1);
    state.streams.insert(handle, Stream { conversion, prepared: BTreeMap::new() });
    Ok(Reply::Return(NOERROR))
}

/// acmStreamClose。用意したままの頭があっても閉じる。
///
/// # 契約
/// - 拒む: 渡していないか閉じた HACMSTREAM なら `End`
/// - 後: 0 でない旗は MMSYSERR_INVALFLAG、NULL は MMSYSERR_INVALHANDLE、他は閉じて MMSYSERR_NOERROR @test(sake::guests acmstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32)) -> Result<Reply, End>)]
fn acm_stream_close(ctx: &mut Ctx<'_, '_, Msacm32>, (handle, flags): (u32, u32)) -> Result<Reply, End> {
    let answer = standing(ctx, "acmStreamClose", handle, flags)?;
    if answer == NOERROR {
        ctx.dll_mut().streams.remove(&handle);
    }
    Ok(Reply::Return(answer))
}

/// 流れ `handle` があり、旗が 0 か。
///
/// # 契約
/// - 拒む: 渡していないか閉じた HACMSTREAM なら `api` の `End`
/// - 後: NULL は MMSYSERR_INVALHANDLE、0 でない旗は MMSYSERR_INVALFLAG、他は MMSYSERR_NOERROR @test(sake::guests acmstream::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルと旗はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&Ctx<Msacm32>, &str, u32, u32) -> Result<u32, End>)]
fn standing(ctx: &Ctx<'_, '_, Msacm32>, api: &'static str, handle: u32, flags: u32) -> Result<u32, End> {
    if handle != 0 {
        stream(ctx, api, handle)?;
    }
    Ok(plain(handle, flags))
}

/// 開いているか NULL の流れ `handle` に、旗 `flags` を渡した答え。
///
/// # 契約
/// - 後: NULL は旗によらず MMSYSERR_INVALHANDLE、0 でない旗は MMSYSERR_INVALFLAG、他は MMSYSERR_NOERROR @kani(acm_stream_flags) @test(sake::guests acmstream::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルと旗はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32) -> u32)]
const fn plain(handle: u32, flags: u32) -> u32 {
    if handle == 0 {
        INVALHANDLE
    } else if flags == 0 {
        NOERROR
    } else {
        INVALFLAG
    }
}

/// acmStreamReset。同期の流れには待っている変換が無いので、状態は変わらない。
///
/// # 契約
/// - 拒む: 渡していないか閉じた HACMSTREAM なら `End`
/// - 後: 0 でない旗は MMSYSERR_INVALFLAG、NULL は MMSYSERR_INVALHANDLE、他は MMSYSERR_NOERROR @test(sake::guests acmstream::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32)) -> Result<Reply, End>)]
fn acm_stream_reset(ctx: &mut Ctx<'_, '_, Msacm32>, (handle, flags): (u32, u32)) -> Result<Reply, End> {
    standing(ctx, "acmStreamReset", handle, flags).map(Reply::Return)
}

/// acmStreamSize。
///
/// # 契約
/// - 拒む: 渡していないか閉じた HACMSTREAM、測っていない変換、書けない出力先なら `End`
/// - 後: 出力先が NULL なら MMSYSERR_INVALPARAM。他は出力先を始めに 0 にし、NULL の流れは MMSYSERR_INVALHANDLE、2 以上の旗は MMSYSERR_NOTSUPPORTED、0 バイトは MMSYSERR_INVALPARAM、一つのまとまりに満たないか 32 ビットを越えれば ACMERR_NOTPOSSIBLE、他は向きに合う大きさを書いて MMSYSERR_NOERROR @test(sake::guests acmstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力先を 0 にした後で止まることがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn acm_stream_size(ctx: &mut Ctx<'_, '_, Msacm32>, (handle, bytes, out, flags): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "acmStreamSize";
    if out == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    put(ctx, API, out, 0, 0)?;
    if handle == 0 {
        return Ok(Reply::Return(INVALHANDLE));
    }
    let conversion = stream(ctx, API, handle)?.conversion;
    let size = match flags {
        0 | 1 if bytes == 0 => return Ok(Reply::Return(INVALPARAM)),
        0 => {
            conversion.measured(API)?;
            conversion.forward(bytes)
        }
        1 => {
            conversion.measured(API)?;
            conversion.backward(bytes)
        }
        _ => return Ok(Reply::Return(NOTSUPPORTED)),
    };
    let Some(size) = size else { return Ok(Reply::Return(NOTPOSSIBLE)) };
    put(ctx, API, out, 0, size)?;
    Ok(Reply::Return(NOERROR))
}

/// acmStreamPrepareHeader。
///
/// # 契約
/// - 拒む: 渡していないか閉じた HACMSTREAM、測っていない変換、空の出力先、読めないか書けない頭なら `End`
/// - 後: NULL の流れは MMSYSERR_INVALHANDLE、0 でない旗は MMSYSERR_INVALFLAG、小さい cbStruct・NULL の番地・空の元は MMSYSERR_INVALPARAM、用意した頭は MMSYSERR_NOERROR、一つのまとまりに満たない元は ACMERR_NOTPOSSIBLE、他は PREPARED の印を立てて MMSYSERR_NOERROR @test(sake::guests acmstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 頭の印を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn acm_stream_prepare_header(ctx: &mut Ctx<'_, '_, Msacm32>, (handle, addr, flags): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "acmStreamPrepareHeader";
    let answer = standing(ctx, API, handle, flags)?;
    if answer != NOERROR {
        return Ok(Reply::Return(answer));
    }
    let header = Header::read(ctx, API, addr)?;
    let buffers = header.buffers;
    if header.size < HEADER || buffers.source == 0 || buffers.target == 0 || buffers.given == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    if header.status & PREPARED != 0 {
        return Ok(Reply::Return(NOERROR));
    }
    if buffers.room == 0 {
        return Err(unsupported(API, Msacm32Case::EmptyTarget));
    }
    let conversion = stream(ctx, API, handle)?.conversion;
    conversion.measured(API)?;
    touch(ctx, &conversion)?;
    if conversion.forward(buffers.given).is_none() {
        return Ok(Reply::Return(NOTPOSSIBLE));
    }
    put(ctx, API, addr, 4, header.status | PREPARED)?;
    if let Some(stream) = ctx.dll_mut().streams.get_mut(&handle) {
        stream.prepared.insert(addr, buffers);
    }
    Ok(Reply::Return(NOERROR))
}

/// acmStreamUnprepareHeader。
///
/// # 契約
/// - 拒む: 渡していないか閉じた HACMSTREAM、0 でない旗、他の流れで用意した頭、読めないか書けない頭なら `End`
/// - 後: NULL の流れは MMSYSERR_INVALHANDLE、用意していない頭は ACMERR_UNPREPARED。他は PREPARED の印を下ろし、番地と大きさが用意したときと同じなら MMSYSERR_NOERROR、違えば MMSYSERR_INVALPARAM @test(sake::guests acmstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 頭の印を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn acm_stream_unprepare_header(ctx: &mut Ctx<'_, '_, Msacm32>, (handle, addr, flags): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "acmStreamUnprepareHeader";
    match standing(ctx, API, handle, flags)? {
        NOERROR => {}
        INVALFLAG => return Err(unsupported(API, Msacm32Case::CallFlags)),
        answer => return Ok(Reply::Return(answer)),
    }
    let header = Header::read(ctx, API, addr)?;
    if header.status & PREPARED == 0 {
        return Ok(Reply::Return(UNPREPARED));
    }
    let before = ctx.dll_mut().streams.get_mut(&handle).and_then(|stream| stream.prepared.remove(&addr)).ok_or(unsupported(API, Msacm32Case::UnknownStream))?;
    put(ctx, API, addr, 4, header.status & !PREPARED)?;
    Ok(Reply::Return(if before == header.buffers { NOERROR } else { INVALPARAM }))
}

/// acmStreamConvert。
///
/// # 契約
/// - 拒む: 渡していないか閉じた HACMSTREAM、読めないか書けない頭と元と先、32 ビットを越える出力なら `End`
/// - 後: NULL の流れは MMSYSERR_INVALHANDLE、用意していない頭は ACMERR_UNPREPARED。他は使った数と書いた数を 0 にし、他の流れで用意した頭は MMSYSERR_INVALHANDLE、知らない旗は MMSYSERR_INVALFLAG、用意したときに収まらない番地と大きさは MMSYSERR_INVALPARAM、他は変換して DONE の印を立て MMSYSERR_NOERROR @test(sake::guests acmstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 先と頭を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn acm_stream_convert(ctx: &mut Ctx<'_, '_, Msacm32>, (handle, addr, flags): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "acmStreamConvert";
    if handle == 0 {
        return Ok(Reply::Return(INVALHANDLE));
    }
    let open = stream(ctx, API, handle)?;
    let (conversion, before) = (open.conversion, open.prepared.get(&addr).copied());
    let header = Header::read(ctx, API, addr)?;
    if header.status & PREPARED == 0 {
        return Ok(Reply::Return(UNPREPARED));
    }
    put(ctx, API, addr, 20, 0)?;
    put(ctx, API, addr, 36, 0)?;
    let Some(before) = before else { return Ok(Reply::Return(INVALHANDLE)) };
    if flags & !CONVERT_FLAGS != 0 {
        return Ok(Reply::Return(INVALFLAG));
    }
    let now = header.buffers;
    if !before.hold(&now) {
        return Ok(Reply::Return(INVALPARAM));
    }
    let source = abi::read_vec(ctx.process(), ctx.env(), Va::new(now.source), host_len(now.given)).or_unsupported(API, Msacm32Case::UnreadableArgs)?;
    touch(ctx, &conversion)?;
    let converted = conversion.convert(&source, now.room, flags & CONVERT_BLOCKALIGN != 0).ok_or(state("変換の大きさ"))?;
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(now.target), &converted.bytes).or_unsupported(API, Msacm32Case::UnwritableOut)?;
    put(ctx, API, addr, 4, header.status | DONE)?;
    put(ctx, API, addr, 20, converted.used)?;
    put(ctx, API, addr, 36, converted.wrote)?;
    Ok(Reply::Return(NOERROR))
}

/// acmFormatSuggest。
///
/// # 契約
/// - 拒む: 駆動部を渡したもの、測っていない旗・大きさ・欄の組、扱わない形式、読めないか書けない形式なら `End`
/// - 後: 種類を決めずに元の形式より小さい大きさを渡せば、最後のエラーを変えずに MMSYSERR_INVALPARAM。他は最後のエラーを 0 にし、知らない旗か足りない大きさは MMSYSERR_INVALPARAM、同じ駆動部が扱わない圧縮どうしは MMSYSERR_NODRIVER、変換が無ければ ACMERR_NOTPOSSIBLE (ADPCM と周波数だけが違う PCM を求めれば nChannels を元の数にする)、他は勧める形式を書いて MMSYSERR_NOERROR @test(sake::guests acmstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 形式を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn acm_format_suggest(ctx: &mut Ctx<'_, '_, Msacm32>, (driver, from, to, size, flags): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "acmFormatSuggest";
    if driver != 0 {
        return Err(unsupported(API, Msacm32Case::StreamDriver));
    }
    if flags & !SUGGEST_FLAGS != 0 {
        return Err(unsupported(API, Msacm32Case::CallFlags));
    }
    let source = Format::read(ctx, API, from)?.ok_or(unsupported(API, Msacm32Case::SuggestedShape))?;
    let tagged = flags & SUGGEST_TAG != 0;
    if !tagged && let Format::Adpcm(_) = source {
        if size <= PLAIN_SIZE {
            return Ok(Reply::Return(INVALPARAM));
        }
        return Err(unsupported(API, Msacm32Case::SuggestedShape));
    }
    if flags & !(SUGGEST_TAG | SUGGEST_CHANNELS | SUGGEST_RATE | SUGGEST_BITS) != 0 || (tagged && size < 16) {
        ctx.set_last_error(WinError::SUCCESS)?;
        return Ok(Reply::Return(INVALPARAM));
    }
    if size < 16 {
        return Err(unsupported(API, Msacm32Case::StructSize));
    }
    let words: [u32; 4] = abi::read_value(ctx.process(), ctx.env(), Va::new(to)).or_unsupported(API, Msacm32Case::UnreadableArgs)?;
    let fields = Fields::new(words);
    let (codec, least) = match (tagged, fields.tag) {
        (false, _) | (true, TAG_PCM) => (None, 16),
        (true, TAG_IMA) => (Some(Codec::Ima), IMA_SIZE),
        (true, TAG_MS) => (Some(Codec::Ms), MS_SIZE),
        (true, tag) => {
            let answer = stranger(API, &source, tag)?;
            ctx.set_last_error(WinError::SUCCESS)?;
            return Ok(Reply::Return(answer));
        }
    };
    if size < least {
        return Err(unsupported(API, Msacm32Case::StructSize));
    }
    if codec.is_some() && flags != SUGGEST_TAG {
        return Err(unsupported(API, Msacm32Case::SuggestedShape));
    }
    ctx.set_last_error(WinError::SUCCESS)?;
    if codec.is_some_and(|codec| source.other_codec(codec)) {
        return Ok(Reply::Return(NODRIVER));
    }
    let wanted = Wanted {
        codec,
        channels: (flags & SUGGEST_CHANNELS != 0).then_some(fields.channels),
        rate: (flags & SUGGEST_RATE != 0).then_some(fields.rate),
        bits: (flags & SUGGEST_BITS != 0).then_some(fields.bits),
    };
    let Some(answer) = source.suggest(&wanted) else {
        if let Some(count) = source.left_behind(&wanted) {
            abi::write_bytes(ctx.process(), ctx.env(), Va::new(to.wrapping_add(2)), &count.to_le_bytes()).or_unsupported(API, Msacm32Case::UnwritableOut)?;
        }
        return Ok(Reply::Return(NOTPOSSIBLE));
    };
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(to), &answer.bytes()).or_unsupported(API, Msacm32Case::UnwritableOut)?;
    Ok(Reply::Return(NOERROR))
}

/// PCM と二つの ADPCM の他の形式 `tag` を、元 `source` から勧めるときの答え。
///
/// # 契約
/// - 拒む: PCM からの、変換のある他の圧縮なら `api` の `End`
/// - 後: どの駆動部も知らない形式と、復号だけの MPEG Layer-3 は ACMERR_NOTPOSSIBLE、圧縮どうしは MMSYSERR_NODRIVER @test(sake::guests acmstream::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&str, &Format, u16) -> Result<u32, End>)]
fn stranger(api: &'static str, source: &Format, tag: u16) -> Result<u32, End> {
    const MPEG_LAYER_3: u16 = 0x55;
    if !known(tag) {
        return Ok(NOTPOSSIBLE);
    }
    match source {
        Format::Adpcm(_) => Ok(NODRIVER),
        Format::Pcm(_) if tag == MPEG_LAYER_3 => Ok(NOTPOSSIBLE),
        Format::Pcm(_) => Err(unsupported(api, Msacm32Case::OtherCodec)),
    }
}

/// acmMetrics。
///
/// # 契約
/// - 拒む: 駆動部か流れを渡したもの、測っていない問い、書けない出力先なら `End`
/// - 後: 出力先が NULL なら MMSYSERR_INVALPARAM、知らない問いは MMSYSERR_NOTSUPPORTED で何も書かない。駆動部を要する問いに NULL を渡せば 0 を書いて MMSYSERR_INVALHANDLE。他は数を書いて MMSYSERR_NOERROR。駆動部の数と装置の数の問いだけ最後のエラーが 0 になる @test(sake::guests acmstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 数を書いた後で最後のエラーを書けないことがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn acm_metrics(ctx: &mut Ctx<'_, '_, Msacm32>, (object, metric, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "acmMetrics";
    if object != 0 {
        return Err(unsupported(API, Msacm32Case::MetricObject));
    }
    if out == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    let (codecs, converters) = counts();
    let (answer, value) = match measure(metric, codecs, converters).ok_or(unsupported(API, Msacm32Case::UnmeasuredMetric))? {
        Measure::Unknown => return Ok(Reply::Return(NOTSUPPORTED)),
        Measure::NeedsDriver => (INVALHANDLE, 0),
        Measure::Fixed(value) => (NOERROR, value),
        Measure::Asked(value) => {
            ctx.set_last_error(WinError::SUCCESS)?;
            (NOERROR, value)
        }
    };
    put(ctx, API, out, 0, value)?;
    Ok(Reply::Return(answer))
}

/// NULL を渡した acmMetrics の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Measure {
    /// 知らない問い。
    Unknown,
    /// 駆動部か流れを要する問い。
    NeedsDriver,
    /// 覚えてある数。最後のエラーを変えない。
    Fixed(u32),
    /// 駆動部を数えた数。最後のエラーが 0 になる。
    Asked(u32),
}

/// NULL を渡した問い `metric` の答え。`codecs` は圧縮の駆動部、`converters` は変換だけの駆動部の数。
///
/// # 契約
/// - 拒む: 測っていない問いなら `None`
/// - 後: 1 は全ての駆動部、2 は圧縮、3 は変換の数。使えなくした駆動部と装置の問いは 0。50 は形式の最も大きいバイト数 @kani(acm_metric_answers) @test(sake::guests acmstream::the_default_host_matches_windows)
///
/// 篩型で絞らない: 問いはどの値でも (表の外は拒む)
#[flux_rs::spec(fn(u32, u32, u32) -> Option<Measure>)]
const fn measure(metric: u32, codecs: u32, converters: u32) -> Option<Measure> {
    Some(match metric {
        1 => Measure::Asked(codecs.saturating_add(converters)),
        2 => Measure::Asked(codecs),
        3 => Measure::Asked(converters),
        4..=6 | 20..=24 => Measure::Asked(0),
        50 => Measure::Fixed(MS_SIZE),
        100 | 101 => Measure::NeedsDriver,
        7 | 25..=27 | 999 => Measure::Unknown,
        _ => return None,
    })
}
