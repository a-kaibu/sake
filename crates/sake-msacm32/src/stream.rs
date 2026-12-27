//! 音の圧縮の変換の流れ: 開く・大きさを聞く・頭を用意する・変換する・閉じること。
//!
//! 決まりは Windows 実機 (guest/acmstream.golden) で測った。流れの関数は最後のエラーを変えない。駆動部を探す acmStreamOpen と
//! acmFormatSuggest は、引数を確かめた後で最後のエラーを 0 にする。

mod opening;
use self::opening::{touch, acm_stream_open};
pub(super) use self::opening::{converts, OpenArgs, open_built_in};
mod headers;
use self::headers::{acm_stream_prepare_header, acm_stream_unprepare_header, acm_stream_convert};
use sake_msacm32_core::host::Object;
use sake_save::Save;
use sake::win::args::{AcmHandle, DataLength, Flags};
use sake_ordered::BTreeMap;

use super::Msacm32;
use sake_msacm32_core::adpcm::{Care, Strides};
use super::driver::{INVALFLAG, INVALHANDLE, INVALPARAM, NOERROR, NOTPOSSIBLE, NOTSUPPORTED, Place, put};
use sake_msacm32_core::format::Conversion;
use super::own::{self, OwnFlow};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;

#[cfg(kani)]
mod proofs;

/// 流れの関数。
pub static APIS: [Api; 7] = [
    api!(Msacm32, "acmStreamClose", acm_stream_close),
    api!(Msacm32, "acmStreamConvert", acm_stream_convert),
    api!(Msacm32, "acmStreamOpen", acm_stream_open, loads Unmeasured),
    api!(Msacm32, "acmStreamPrepareHeader", acm_stream_prepare_header),
    api!(Msacm32, "acmStreamReset", acm_stream_reset),
    api!(Msacm32, "acmStreamSize", acm_stream_size),
    api!(Msacm32, "acmStreamUnprepareHeader", acm_stream_unprepare_header),
];

/// ACMERR_UNPREPARED。
const UNPREPARED: u32 = 0x202;
/// ACMSTREAMHEADER のバイト数。
const HEADER: u32 = 84;
/// ACM_STREAMOPENF_QUERY・ACM_STREAMOPENF_ASYNC・ACM_STREAMOPENF_NONREALTIME。
pub(super) const OPEN_QUERY: u32 = 1;
pub(super) const OPEN_ASYNC: u32 = 2;
const OPEN_NONREALTIME: u32 = 4;
/// CALLBACK_TYPEMASK。
const CALLBACKS: u32 = 0x0007_0000;
/// WAVEFILTER のバイト数。
const FILTER: u32 = 32;
/// ACM_STREAMCONVERTF_BLOCKALIGN と、受け取る全ての旗 (START と END を加えたもの)。
const CONVERT_BLOCKALIGN: u32 = 4;
/// ACM_STREAMCONVERTF_START。
const CONVERT_START: u32 = 0x10;
const CONVERT_FLAGS: u32 = 0x34;
/// 頭を用意したときの、元と先の番地と大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Buffers {
    /// 元の番地。
    #[save(1)]
    pub(super) source: u32,
    /// 元のバイト数。
    #[save(2)]
    pub(super) given: u32,
    /// 先の番地。
    #[save(3)]
    pub(super) target: u32,
    /// 先のバイト数。
    #[save(4)]
    pub(super) room: u32,
}

impl Buffers {
    /// 用意した頭 `self` で、今の頭 `now` を変換できるか。
    ///
    /// # 契約
    /// - 後: 番地が同じで、大きさが用意したとき以下で、先を後から空にしたのでなければ真 @kani(acm_prepared_buffers) @test(sake::guests acmstream::the_default_host_matches_windows)
    const fn hold(&self, now: &Buffers) -> bool {
        self.source == now.source && self.target == now.target && now.given <= self.given && now.room <= self.room && (now.room != 0 || self.room == 0)
    }
}

/// 開いている流れ。
#[derive(Debug, Save)]
pub struct Stream {
    /// 変換する駆動部。
    #[save(1)]
    place: Place,
    /// 変換。
    #[save(2)]
    conversion: Conversion,
    /// Microsoft ADPCM への圧縮の選び方。
    #[save(3)]
    care: Care,
    /// IMA ADPCM への圧縮が持ち続ける歩幅の番号。
    #[save(4)]
    strides: Strides,
    /// 用意した頭の番地から、そのときの番地と大きさへ。
    #[save(5)]
    prepared: BTreeMap<u32, Buffers>,
}

impl Msacm32 {
    /// 流れ `handle` が開いているか。
    ///
    /// # 契約
    /// - 後: Windows の駆動部か足した駆動部の流れなら真 @test(sake::guests acmuser::the_default_host_matches_windows)
    fn streaming(&self, handle: u32) -> bool {
        self.streams.contains_key(&handle) || self.flows.contains_key(&handle)
    }

    /// 流れ `handle` に、用意したままの頭があるか。
    ///
    /// # 契約
    /// - 後: 一つでも残っていれば真 @test(sake::guests acmmode::the_default_host_matches_windows) @test(sake::guests acmuser::the_default_host_matches_windows)
    fn holds_header(&self, handle: u32) -> bool {
        self.streams.get(&handle).is_some_and(|stream| !stream.prepared.is_empty()) || self.flows.get(&handle).is_some_and(OwnFlow::holds)
    }

    /// 流れ `handle` で頭 `addr` を用意したときの元と先。
    ///
    /// # 契約
    /// - 拒む: 用意していなければ `None`
    /// - 後: 用意したときの値 @test(sake::guests acmstream::the_default_host_matches_windows)
    fn prepared(&self, handle: u32, addr: u32) -> Option<Buffers> {
        let built_in = self.streams.get(&handle).and_then(|stream| stream.prepared.get(&addr).copied());
        built_in.or_else(|| self.flows.get(&handle).and_then(|flow| flow.head(addr)))
    }

    /// 次に開く流れの HACMSTREAM。
    ///
    /// # 契約
    /// - 拒む: 32 ビットで表せなければ `None`
    /// - 後: まだ渡していないハンドル @test(sake::guests acmstream::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self) -> Option<u32>)]
    pub(super) fn issue_stream(&mut self) -> Option<u32> {
        let handle = Object::Stream.handle(self.streamed)?;
        self.streamed = self.streamed.saturating_add(1);
        Some(handle)
    }
}

impl Stream {
    /// 変換する駆動部。
    ///
    /// # 契約
    /// - 後: 開いたときの駆動部 @test(sake::guests acmadmin::the_default_host_matches_windows)
    pub(super) const fn place(&self) -> Place {
        self.place
    }
}

/// acmStreamClose。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: [`plain`] の拒む答え、用意したままの頭があれば閉じずに MMSYSERR_INVALPARAM、他は閉じて MMSYSERR_NOERROR @test(sake::guests acmstream::the_default_host_matches_windows) @test(sake::guests acmmode::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 閉じた後で最後のエラーを書けないことがある
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (AcmHandle, Flags)) -> Result<Reply, End>)]
fn acm_stream_close(ctx: &mut Ctx<'_, '_, Msacm32>, (handle, flags): (AcmHandle, Flags)) -> Result<Reply, End> {
    let answer = plain(ctx.dll().streaming(handle.0), flags.0);
    if answer != NOERROR {
        return Ok(Reply::Return(answer));
    }
    if ctx.dll().holds_header(handle.0) {
        return Ok(Reply::Return(INVALPARAM));
    }
    if let Some(reply) = own::end(ctx, handle.0)? {
        return Ok(reply);
    }
    if let Some(stream) = ctx.dll_mut().streams.remove(&handle.0) {
        touch(ctx, &stream.conversion)?;
    }
    Ok(Reply::Return(NOERROR))
}

/// 流れが開いているか (`standing`) と、旗 `flags` だけで決まる答え。
///
/// # 契約
/// - 後: 開いていなければ旗によらず MMSYSERR_INVALHANDLE、0 でない旗は MMSYSERR_INVALFLAG、他は MMSYSERR_NOERROR @kani(acm_stream_flags) @test(sake::guests acmedge::the_default_host_matches_windows)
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
/// - 後: [`plain`] の答え @test(sake::guests acmstream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (AcmHandle, Flags)) -> Result<Reply, End>)]
fn acm_stream_reset(ctx: &mut Ctx<'_, '_, Msacm32>, (handle, flags): (AcmHandle, Flags)) -> Result<Reply, End> {
    Ok(Reply::Return(plain(ctx.dll().streaming(handle.0), flags.0)))
}

/// acmStreamSize。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`
/// - 後: 出力先が NULL なら MMSYSERR_INVALPARAM。他は出力先を始めに 0 にし、開いていない流れは MMSYSERR_INVALHANDLE、2 以上の旗は MMSYSERR_NOTSUPPORTED、0 バイトは MMSYSERR_INVALPARAM、一つのまとまりに満たないか 32 ビットを越えれば ACMERR_NOTPOSSIBLE、他は向きに合う大きさを書いて MMSYSERR_NOERROR @test(sake::guests acmstream::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 出力先を 0 にした後で止まることがある
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (AcmHandle, DataLength, Va, Flags)) -> Result<Reply, End>)]
fn acm_stream_size(ctx: &mut Ctx<'_, '_, Msacm32>, (handle, bytes, out, flags): (AcmHandle, DataLength, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "acmStreamSize";
    if out.get() == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    put(ctx, API, out.get(), 0, 0)?;
    if !ctx.dll().streaming(handle.0) {
        return Ok(Reply::Return(INVALHANDLE));
    }
    if flags.0 > 1 {
        return Ok(Reply::Return(NOTSUPPORTED));
    }
    if bytes.0 == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    if let Some(reply) = own::size(ctx, handle.0, bytes.0, flags.0 == 1, out.get())? {
        return Ok(reply);
    }
    let Some(conversion) = ctx.dll().streams.get(&handle.0).map(|stream| stream.conversion) else { return Ok(Reply::Return(INVALHANDLE)) };
    let size = if flags.0 == 0 { conversion.forward(bytes.0) } else { conversion.backward(bytes.0) };
    touch(ctx, &conversion)?;
    let Some(size) = size else { return Ok(Reply::Return(NOTPOSSIBLE)) };
    put(ctx, API, out.get(), 0, size)?;
    Ok(Reply::Return(NOERROR))
}
