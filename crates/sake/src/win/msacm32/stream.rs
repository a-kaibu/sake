//! 音の圧縮の変換の流れ: 開く・大きさを聞く・頭を用意する・変換する・閉じること。
//!
//! 決まりは Windows 実機 (guest/acmstream.golden) で測った。流れの関数は最後のエラーを変えない。駆動部を探す acmStreamOpen と
//! acmFormatSuggest は、引数を確かめた後で最後のエラーを 0 にする。

use std::collections::BTreeMap;

use super::Msacm32;
use super::adpcm::{Care, Strides};
use super::driver::{AcmDriver, INVALFLAG, INVALHANDLE, INVALPARAM, NOERROR, NOTPOSSIBLE, NOTSUPPORTED, Object, Place, load, put, searched};
use super::format::{Conversion, Format, Manner};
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
pub static APIS: [Api; 7] = [
    api!(Msacm32, "acmStreamClose", acm_stream_close),
    api!(Msacm32, "acmStreamConvert", acm_stream_convert),
    api!(Msacm32, "acmStreamOpen", acm_stream_open),
    api!(Msacm32, "acmStreamPrepareHeader", acm_stream_prepare_header),
    api!(Msacm32, "acmStreamReset", acm_stream_reset),
    api!(Msacm32, "acmStreamSize", acm_stream_size),
    api!(Msacm32, "acmStreamUnprepareHeader", acm_stream_unprepare_header),
];

/// ACMERR_UNPREPARED。
const UNPREPARED: u32 = 0x202;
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
/// CALLBACK_TYPEMASK と、その中の CALLBACK_WINDOW・CALLBACK_FUNCTION。
const CALLBACKS: u32 = 0x0007_0000;
const CALLBACK_WINDOW: u32 = 0x0001_0000;
const CALLBACK_FUNCTION: u32 = 0x0003_0000;
/// WAVEFILTER のバイト数。
const FILTER: u32 = 32;
/// ACM_STREAMCONVERTF_BLOCKALIGN と、受け取る全ての旗 (START と END を加えたもの)。
const CONVERT_BLOCKALIGN: u32 = 4;
/// ACM_STREAMCONVERTF_START。
const CONVERT_START: u32 = 0x10;
const CONVERT_FLAGS: u32 = 0x34;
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
    /// - 後: 番地が同じで、大きさが用意したとき以下で、先を後から空にしたのでなければ真 @kani(acm_prepared_buffers) @test(sake::guests acmstream::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &Buffers) -> bool)]
    const fn hold(&self, now: &Buffers) -> bool {
        self.source == now.source && self.target == now.target && now.given <= self.given && now.room <= self.room && (now.room != 0 || self.room == 0)
    }
}

/// 開いている流れ。
#[derive(Debug)]
pub struct Stream {
    /// 変換する駆動部。
    place: Place,
    /// 変換。
    conversion: Conversion,
    /// Microsoft ADPCM への圧縮の選び方。
    care: Care,
    /// IMA ADPCM への圧縮が持ち続ける歩幅の番号。
    strides: Strides,
    /// 用意した頭の番地から、そのときの番地と大きさへ。
    prepared: BTreeMap<u32, Buffers>,
}

impl Stream {
    /// 変換する駆動部。
    ///
    /// # 契約
    /// - 後: 開いたときの駆動部 @test(sake::guests acmadmin::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> Place)]
    pub(super) const fn place(&self) -> Place {
        self.place
    }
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

/// 変換 `conversion` をする駆動部。`asked` があればその駆動部だけを見る。
///
/// # 契約
/// - 拒む: 変換をする駆動部が無いか、`asked` がしなければ `None`
/// - 後: 元と先の形式を扱い、PCM どうしなら PCM の変換、他は別のファイルの駆動部 @test(sake::guests acmadmin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 組はどれでも (合わなければ拒む)
#[flux_rs::spec(fn(&Conversion, &Format, &Format, Option<Place>) -> Option<Place>)]
fn converter(conversion: &Conversion, from: &Format, to: &Format, asked: Option<Place>) -> Option<Place> {
    let fits = |driver: &AcmDriver| driver.is_codec() == conversion.by_codec() && driver.handles(from.tag()) && driver.handles(to.tag());
    searched().into_iter().find(|(place, driver)| asked.is_none_or(|asked| asked == *place) && fits(driver)).map(|(place, _)| place)
}

/// フィルター `filter` を渡した acmStreamOpen の答え。フィルターを扱う駆動部は無い。
///
/// # 契約
/// - 拒む: 読めない `filter`、書けない最後のエラーなら `End`
/// - 後: 小さい cbStruct は MMSYSERR_INVALPARAM、他は ACMERR_NOTPOSSIBLE。元と先が同じ形式 (`same`) のときだけ最後のエラーが 0 になる @test(sake::guests acmedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (読めなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, u32, bool) -> Result<u32, End>)]
fn filtered(ctx: &mut Ctx<'_, '_, Msacm32>, filter: u32, same: bool) -> Result<u32, End> {
    let size: u32 = abi::read_value(ctx.process(), ctx.env(), Va::new(filter)).or_unsupported("acmStreamOpen", Msacm32Case::UnreadableArgs)?;
    if size < FILTER {
        return Ok(INVALPARAM);
    }
    if same {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(NOTPOSSIBLE)
}

/// 知らせの受け手の決め方を受け取るか。
///
/// # 契約
/// - 後: ウィンドウと関数の受け手は番地が要り、同期の流れは番地も値も受け取らない @kani(acm_stream_listeners) @test(sake::guests acmedge::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32, u32) -> bool)]
const fn listens(callback: u32, instance: u32, flags: u32) -> bool {
    let needs = matches!(flags & CALLBACKS, CALLBACK_WINDOW | CALLBACK_FUNCTION);
    if needs && callback == 0 {
        return false;
    }
    flags & OPEN_ASYNC != 0 || (callback == 0 && instance == 0)
}

/// acmStreamOpen。非同期に変換する駆動部は無い。
///
/// # 契約
/// - 拒む: 扱わない形式、読めない形式とフィルター、書けない出力先、尽きた HACMSTREAM なら `End`
/// - 後: 出力先は始めに NULL。知らない旗は MMSYSERR_INVALFLAG、NULL の形式と問いでない NULL の出力先と受け取らない知らせの受け手は MMSYSERR_INVALPARAM、開いていない HACMDRIVER は MMSYSERR_INVALHANDLE、フィルターは [`filtered`] の答え。他は変換する駆動部が無いか非同期なら ACMERR_NOTPOSSIBLE、問いなら流れを作らずに、他は新しい流れを書いて MMSYSERR_NOERROR。最後のエラーは、決めた駆動部が PCM の変換か、決めた圧縮に PCM どうしを求めたのでなければ 0 @test(sake::guests acmstream::the_default_host_matches_windows) @test(sake::guests acmadmin::the_default_host_matches_windows) @test(sake::guests acmedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力先か最後のエラーを書いた後で止まることがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn acm_stream_open(
    ctx: &mut Ctx<'_, '_, Msacm32>,
    (out, driver, from, to, filter, callback, instance, flags): (u32, u32, u32, u32, u32, u32, u32, u32),
) -> Result<Reply, End> {
    const API: &str = "acmStreamOpen";
    if out != 0 {
        put(ctx, API, out, 0, 0)?;
    }
    if flags & !(OPEN_QUERY | OPEN_ASYNC | OPEN_NONREALTIME | CALLBACKS) != 0 {
        return Ok(Reply::Return(INVALFLAG));
    }
    let query = flags & OPEN_QUERY != 0;
    if from == 0 || to == 0 || (out == 0 && !query) || !listens(callback, instance, flags) {
        return Ok(Reply::Return(INVALPARAM));
    }
    let asked = ctx.dll().open.get(&driver).copied();
    if asked.is_none() && driver != 0 {
        return Ok(Reply::Return(INVALHANDLE));
    }
    let formats = Format::read(ctx, API, from)?.zip(Format::read(ctx, API, to)?);
    load(ctx)?;
    if filter != 0 {
        return filtered(ctx, filter, formats.is_some_and(|(from, to)| from == to)).map(Reply::Return);
    }
    let conversion = formats.and_then(|(from, to)| Conversion::new(&from, &to));
    let keeps = asked.and_then(Place::driver).is_some_and(|driver| !driver.is_codec() || conversion.is_some_and(|conversion| !conversion.by_codec()));
    if !keeps {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    let found = formats.zip(conversion).and_then(|((from, to), conversion)| converter(&conversion, &from, &to, asked).map(|place| (place, conversion)));
    let Some((place, conversion)) = found else { return Ok(Reply::Return(NOTPOSSIBLE)) };
    if flags & OPEN_ASYNC != 0 {
        return Ok(Reply::Return(NOTPOSSIBLE));
    }
    if query {
        return Ok(Reply::Return(NOERROR));
    }
    let made = ctx.dll().streamed;
    let handle = Object::Stream.handle(made).ok_or(unsupported(API, Msacm32Case::StreamsRunOut))?;
    put(ctx, API, out, 0, handle)?;
    let care = if flags & OPEN_NONREALTIME == 0 { Care::Quick } else { Care::Best };
    let state = ctx.dll_mut();
    state.streamed = made.saturating_add(1);
    state.streams.insert(handle, Stream { place, conversion, care, strides: Strides::default(), prepared: BTreeMap::new() });
    Ok(Reply::Return(NOERROR))
}

/// acmStreamClose。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: [`plain`] の拒む答え、用意したままの頭があれば閉じずに MMSYSERR_INVALPARAM、他は閉じて MMSYSERR_NOERROR @test(sake::guests acmstream::the_default_host_matches_windows) @test(sake::guests acmmode::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 閉じた後で最後のエラーを書けないことがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32)) -> Result<Reply, End>)]
fn acm_stream_close(ctx: &mut Ctx<'_, '_, Msacm32>, (handle, flags): (u32, u32)) -> Result<Reply, End> {
    let stream = ctx.dll().streams.get(&handle);
    let answer = plain(stream.is_some(), flags);
    if answer != NOERROR {
        return Ok(Reply::Return(answer));
    }
    if stream.is_some_and(|stream| !stream.prepared.is_empty()) {
        return Ok(Reply::Return(INVALPARAM));
    }
    if let Some(stream) = ctx.dll_mut().streams.remove(&handle) {
        touch(ctx, &stream.conversion)?;
    }
    Ok(Reply::Return(NOERROR))
}

/// 流れが開いているか (`standing`) と、旗 `flags` だけで決まる答え。
///
/// # 契約
/// - 後: 開いていなければ旗によらず MMSYSERR_INVALHANDLE、0 でない旗は MMSYSERR_INVALFLAG、他は MMSYSERR_NOERROR @kani(acm_stream_flags) @test(sake::guests acmedge::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (比べるだけ)
#[flux_rs::spec(fn(bool, u32) -> u32)]
const fn plain(standing: bool, flags: u32) -> u32 {
    if !standing {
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
/// - 拒む: なし
/// - 後: [`plain`] の答え @test(sake::guests acmstream::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32)) -> Result<Reply, End>)]
fn acm_stream_reset(ctx: &mut Ctx<'_, '_, Msacm32>, (handle, flags): (u32, u32)) -> Result<Reply, End> {
    Ok(Reply::Return(plain(ctx.dll().streams.contains_key(&handle), flags)))
}

/// acmStreamSize。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`
/// - 後: 出力先が NULL なら MMSYSERR_INVALPARAM。他は出力先を始めに 0 にし、開いていない流れは MMSYSERR_INVALHANDLE、2 以上の旗は MMSYSERR_NOTSUPPORTED、0 バイトは MMSYSERR_INVALPARAM、一つのまとまりに満たないか 32 ビットを越えれば ACMERR_NOTPOSSIBLE、他は向きに合う大きさを書いて MMSYSERR_NOERROR @test(sake::guests acmstream::the_default_host_matches_windows)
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
    let Some(conversion) = ctx.dll().streams.get(&handle).map(|stream| stream.conversion) else { return Ok(Reply::Return(INVALHANDLE)) };
    let size = match flags {
        0 | 1 if bytes == 0 => return Ok(Reply::Return(INVALPARAM)),
        0 => conversion.forward(bytes),
        1 => conversion.backward(bytes),
        _ => return Ok(Reply::Return(NOTSUPPORTED)),
    };
    touch(ctx, &conversion)?;
    let Some(size) = size else { return Ok(Reply::Return(NOTPOSSIBLE)) };
    put(ctx, API, out, 0, size)?;
    Ok(Reply::Return(NOERROR))
}

/// 頭を用意するか下ろす関数が受け取った、開いた流れと頭。
struct Handed {
    /// HACMSTREAM。
    handle: u32,
    /// ACMSTREAMHEADER の番地。
    addr: u32,
    /// 流れの変換。
    conversion: Conversion,
    /// 読んだ頭。
    header: Header,
}

/// 流れと頭と旗を確かめ、断らなければ `work` の答え。
///
/// # 契約
/// - 拒む: 読めない頭と、`work` が拒むものなら `End`
/// - 後: [`plain`] の拒む答え、NULL の頭は MMSYSERR_INVALPARAM、他は `work` の答え @test(sake::guests acmstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `work` が頭の印を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, (u32, u32, u32), fn(&mut Ctx<Msacm32>, &str, &Handed) -> Result<u32, End>) -> Result<Reply, End>)]
fn handed(
    ctx: &mut Ctx<'_, '_, Msacm32>,
    api: &'static str,
    (handle, addr, flags): (u32, u32, u32),
    work: fn(&mut Ctx<'_, '_, Msacm32>, &'static str, &Handed) -> Result<u32, End>,
) -> Result<Reply, End> {
    let conversion = ctx.dll().streams.get(&handle).map(|stream| stream.conversion);
    let Some(conversion) = conversion.filter(|_| flags == 0) else { return Ok(Reply::Return(plain(conversion.is_some(), flags))) };
    if addr == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    let header = Header::read(ctx, api, addr)?;
    work(ctx, api, &Handed { handle, addr, conversion, header }).map(Reply::Return)
}

/// 頭を用意する。
///
/// # 契約
/// - 拒む: 書けない頭なら `End`
/// - 後: 小さい cbStruct・NULL の番地・空の元は MMSYSERR_INVALPARAM、用意した頭は MMSYSERR_NOERROR、一つのまとまりに満たない元は ACMERR_NOTPOSSIBLE、他は PREPARED の印を立てて MMSYSERR_NOERROR @test(sake::guests acmstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 頭の印を書く途中で止まる
///
/// 篩型で絞らない: 答えは MMSYSERR と ACMERR のどれか (欄はゲストの値のまま)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, &Handed) -> Result<u32, End>)]
fn prepare(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, handed: &Handed) -> Result<u32, End> {
    let Handed { handle, addr, conversion, header } = handed;
    let buffers = header.buffers;
    if header.size < HEADER || buffers.source == 0 || buffers.target == 0 || buffers.given == 0 {
        return Ok(INVALPARAM);
    }
    if header.status & PREPARED != 0 {
        return Ok(NOERROR);
    }
    touch(ctx, conversion)?;
    if conversion.forward(buffers.given).is_none() {
        return Ok(NOTPOSSIBLE);
    }
    put(ctx, api, *addr, 4, header.status | PREPARED)?;
    if let Some(stream) = ctx.dll_mut().streams.get_mut(handle) {
        stream.prepared.insert(*addr, buffers);
    }
    Ok(NOERROR)
}

/// 用意した頭を下ろす。
///
/// # 契約
/// - 拒む: 書けない頭なら `End`
/// - 後: 用意していない頭は ACMERR_UNPREPARED、他の流れで用意した頭は MMSYSERR_INVALHANDLE。他は PREPARED の印を下ろし、番地と大きさが用意したときと同じなら MMSYSERR_NOERROR、違えば MMSYSERR_INVALPARAM @test(sake::guests acmstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 頭の印を書く途中で止まる
///
/// 篩型で絞らない: 答えは MMSYSERR と ACMERR のどれか (欄はゲストの値のまま)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, &Handed) -> Result<u32, End>)]
fn unprepare(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, handed: &Handed) -> Result<u32, End> {
    let Handed { handle, addr, conversion, header } = handed;
    if header.status & PREPARED == 0 {
        return Ok(UNPREPARED);
    }
    let Some(before) = ctx.dll_mut().streams.get_mut(handle).and_then(|stream| stream.prepared.remove(addr)) else {
        return Ok(INVALHANDLE);
    };
    touch(ctx, conversion)?;
    put(ctx, api, *addr, 4, header.status & !PREPARED)?;
    Ok(if before == header.buffers { NOERROR } else { INVALPARAM })
}

/// acmStreamPrepareHeader。
///
/// # 契約
/// - 拒む: 読めないか書けない頭なら `End`
/// - 後: 開いていない流れは MMSYSERR_INVALHANDLE、0 でない旗は MMSYSERR_INVALFLAG、NULL の頭は MMSYSERR_INVALPARAM、他は [`prepare`] の答え @test(sake::guests acmstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 頭の印を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn acm_stream_prepare_header(ctx: &mut Ctx<'_, '_, Msacm32>, args: (u32, u32, u32)) -> Result<Reply, End> {
    handed(ctx, "acmStreamPrepareHeader", args, prepare)
}

/// acmStreamUnprepareHeader。
///
/// # 契約
/// - 拒む: 読めないか書けない頭なら `End`
/// - 後: 開いていない流れは MMSYSERR_INVALHANDLE、0 でない旗は MMSYSERR_INVALFLAG、NULL の頭は MMSYSERR_INVALPARAM、他は [`unprepare`] の答え @test(sake::guests acmstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 頭の印を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn acm_stream_unprepare_header(ctx: &mut Ctx<'_, '_, Msacm32>, args: (u32, u32, u32)) -> Result<Reply, End> {
    handed(ctx, "acmStreamUnprepareHeader", args, unprepare)
}

/// acmStreamConvert。
///
/// # 契約
/// - 拒む: 読めないか書けない頭と元と先、32 ビットを越える出力なら `End`
/// - 後: 開いていない流れは MMSYSERR_INVALHANDLE、NULL の頭は MMSYSERR_INVALPARAM、用意していない頭は ACMERR_UNPREPARED。他は使った数と書いた数を 0 にし、他の流れで用意した頭は MMSYSERR_INVALHANDLE、知らない旗は MMSYSERR_INVALFLAG、用意したときに収まらない番地と大きさは MMSYSERR_INVALPARAM、他は変換して DONE の印を立て MMSYSERR_NOERROR @test(sake::guests acmstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 先と頭を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn acm_stream_convert(ctx: &mut Ctx<'_, '_, Msacm32>, (handle, addr, flags): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "acmStreamConvert";
    let Some(open) = ctx.dll().streams.get(&handle) else { return Ok(Reply::Return(INVALHANDLE)) };
    let (conversion, care, before, kept) = (open.conversion, open.care, open.prepared.get(&addr).copied(), open.strides);
    if addr == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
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
    let mut strides = if flags & CONVERT_START == 0 { kept } else { Strides::default() };
    let converted = conversion.convert(&source, now.room, Manner { whole: flags & CONVERT_BLOCKALIGN != 0, care }, &mut strides).ok_or(state("変換の大きさ"))?;
    if let Some(open) = ctx.dll_mut().streams.get_mut(&handle) {
        open.strides = strides;
    }
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(now.target), &converted.bytes).or_unsupported(API, Msacm32Case::UnwritableOut)?;
    put(ctx, API, addr, 4, header.status | DONE)?;
    put(ctx, API, addr, 20, converted.used)?;
    put(ctx, API, addr, 36, converted.wrote)?;
    Ok(Reply::Return(NOERROR))
}
