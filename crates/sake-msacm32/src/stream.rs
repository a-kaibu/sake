//! 音の圧縮の変換の流れ: 開く・大きさを聞く・頭を用意する・変換する・閉じること。
//!
//! 決まりは Windows 実機 (guest/acmstream.golden) で測った。流れの関数は最後のエラーを変えない。駆動部を探す acmStreamOpen と
//! acmFormatSuggest は、引数を確かめた後で最後のエラーを 0 にする。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake::win::args::{AcmHandle, DataLength, Flags, Param};
use sake_ordered::BTreeMap;

use super::Msacm32;
use sake_msacm32_core::adpcm::{Care, Strides};
use super::driver::{AcmDriver, INVALFLAG, INVALHANDLE, INVALPARAM, NOERROR, NOTPOSSIBLE, NOTSUPPORTED, Object, Place, load, put, searched};
use sake_msacm32_core::format::{Conversion, Format, Manner};
use super::own::{self, FLAGS, KEPT, OwnFlow};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::env::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use crate::cases::Msacm32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::state;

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
/// ACMSTREAMHEADER_STATUSF_DONE。
pub(super) const DONE: u32 = 0x0001_0000;
/// ACMSTREAMHEADER_STATUSF_PREPARED。
pub(super) const PREPARED: u32 = 0x0002_0000;
/// ACM_STREAMOPENF_QUERY・ACM_STREAMOPENF_ASYNC・ACM_STREAMOPENF_NONREALTIME。
pub(super) const OPEN_QUERY: u32 = 1;
pub(super) const OPEN_ASYNC: u32 = 2;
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
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    fn streaming(&self, handle: u32) -> bool {
        self.streams.contains_key(&handle) || self.flows.contains_key(&handle)
    }

    /// 流れ `handle` に、用意したままの頭があるか。
    ///
    /// # 契約
    /// - 後: 一つでも残っていれば真 @test(sake::guests acmmode::the_default_host_matches_windows) @test(sake::guests acmuser::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    fn holds_header(&self, handle: u32) -> bool {
        self.streams.get(&handle).is_some_and(|stream| !stream.prepared.is_empty()) || self.flows.get(&handle).is_some_and(OwnFlow::holds)
    }

    /// 流れ `handle` で頭 `addr` を用意したときの元と先。
    ///
    /// # 契約
    /// - 拒む: 用意していなければ `None`
    /// - 後: 用意したときの値 @test(sake::guests acmstream::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルと番地はどの値でも (表を引くだけ)
    fn prepared(&self, handle: u32, addr: u32) -> Option<Buffers> {
        let built_in = self.streams.get(&handle).and_then(|stream| stream.prepared.get(&addr).copied());
        built_in.or_else(|| self.flows.get(&handle).and_then(|flow| flow.head(addr)))
    }

    /// 次に開く流れの HACMSTREAM。
    ///
    /// # 契約
    /// - 拒む: 32 ビットで表せなければ `None`
    /// - 後: まだ渡していないハンドル @test(sake::guests acmstream::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (数え上げるだけ)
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

/// acmStreamOpen の旗 `flags` の、流れの開き方。
///
/// # 契約
/// - 後: ACM_STREAMOPENF_NONREALTIME があれば [`Care::Best`]、無ければ [`Care::Quick`] @test(sake::guests acmpack::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (一つの桁を見るだけ)
const fn care(flags: u32) -> Care {
    if flags & OPEN_NONREALTIME == 0 { Care::Quick } else { Care::Best }
}

/// Windows に入っている駆動部が、駆動部を決めない `args` の変換をするか。扱わない圧縮の形式なら、開くときに断るように真。
///
/// # 契約
/// - 拒む: 読めない形式なら `End`
/// - 後: 元と先の種類を扱う駆動部があり、標準の形式どうしの変換ができれば真 @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, OpenArgs) -> Result<bool, End>)]
pub(super) fn converts(ctx: &mut Ctx<'_, '_, Msacm32>, args: OpenArgs) -> Result<bool, End> {
    const API: &str = "acmStreamOpen";
    let tags = [own::short(ctx, API, args.from)?, own::short(ctx, API, args.to)?];
    if !tags.iter().all(|tag| Place::handled(*tag)) {
        return Ok(false);
    }
    if tags.iter().any(|tag| !sake_msacm32_core::format::converted(*tag)) {
        return Ok(true);
    }
    let Some((from, to)) = super::format::read(ctx, API, args.from)?.zip(super::format::read(ctx, API, args.to)?) else { return Ok(false) };
    Ok(Conversion::new(&from, &to, care(args.flags)).is_some_and(|conversion| converter(&conversion, &from, &to, None).is_some()))
}

/// 知らせの受け手の決め方を受け取るか。
///
/// # 契約
/// - 後: ウィンドウと関数の受け手は番地が要り、同期の流れは番地も値も受け取らない @kani(acm_stream_listeners) @test(sake::guests acmedge::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (比べるだけ)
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
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (Va, AcmHandle, Va, Va, Va, Va, Param, Flags)) -> Result<Reply, End>)]
fn acm_stream_open(
    ctx: &mut Ctx<'_, '_, Msacm32>,
    (out, driver, from, to, filter, callback, instance, flags): (Va, AcmHandle, Va, Va, Va, Va, Param, Flags),
) -> Result<Reply, End> {
    const API: &str = "acmStreamOpen";
    if out.get() != 0 {
        put(ctx, API, out.get(), 0, 0)?;
    }
    if flags.0 & !(OPEN_QUERY | OPEN_ASYNC | OPEN_NONREALTIME | CALLBACKS) != 0 {
        return Ok(Reply::Return(INVALFLAG));
    }
    if from.get() == 0 || to.get() == 0 || (out.get() == 0 && flags.0 & OPEN_QUERY == 0) || !listens(callback.get(), instance.0, flags.0) {
        return Ok(Reply::Return(INVALPARAM));
    }
    let state = ctx.dll();
    if driver.0 != 0 && !state.open.contains_key(&driver.0) && !state.opened_own.contains_key(&driver.0) {
        return Ok(Reply::Return(INVALHANDLE));
    }
    let args = OpenArgs { out: out.get(), driver: driver.0, from: from.get(), to: to.get(), filter: filter.get(), callback: callback.get(), instance: instance.0, flags: flags.0 };
    if let Some(reply) = own::begin(ctx, API, args)? {
        return Ok(reply);
    }
    open_built_in(ctx, args)
}

/// acmStreamOpen の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct OpenArgs {
    /// HACMSTREAM を書く先。
    #[save(1)]
    pub(super) out: u32,
    /// HACMDRIVER。
    #[save(2)]
    pub(super) driver: u32,
    /// 元と先の形式。
    #[save(3)]
    pub(super) from: u32,
    #[save(4)]
    pub(super) to: u32,
    /// WAVEFILTER。
    #[save(5)]
    pub(super) filter: u32,
    /// 知らせの受け手と、その値。
    #[save(6)]
    pub(super) callback: u32,
    #[save(7)]
    pub(super) instance: u32,
    /// fdwOpen。
    #[save(8)]
    pub(super) flags: u32,
}

/// Windows に入っている駆動部で流れを開く。引数の検めは済んでいる。
///
/// # 契約
/// - 拒む: 扱わない形式、読めない形式とフィルター、書けない出力先、尽きた HACMSTREAM なら `End`
/// - 後: フィルターは [`filtered`] の答え。他は変換する駆動部が無いか非同期なら ACMERR_NOTPOSSIBLE、問いなら流れを作らずに、他は新しい流れを書いて MMSYSERR_NOERROR @test(sake::guests acmstream::the_default_host_matches_windows) @test(sake::guests acmadmin::the_default_host_matches_windows) @test(sake::guests acmedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力先か最後のエラーを書いた後で止まることがある
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, OpenArgs) -> Result<Reply, End>)]
pub(super) fn open_built_in(ctx: &mut Ctx<'_, '_, Msacm32>, args: OpenArgs) -> Result<Reply, End> {
    const API: &str = "acmStreamOpen";
    let OpenArgs { out, driver, from, to, filter, flags, .. } = args;
    let asked = ctx.dll().open.get(&driver).copied();
    // 片方の種類を扱う駆動部が無ければ、もう片方が測っていない圧縮でも開けない。
    let handled = Place::handled(own::short(ctx, API, from)?) && Place::handled(own::short(ctx, API, to)?);
    let formats = if handled { super::format::read(ctx, API, from)?.zip(super::format::read(ctx, API, to)?) } else { None };
    load(ctx)?;
    if filter != 0 {
        return filtered(ctx, filter, formats.is_some_and(|(from, to)| from == to)).map(Reply::Return);
    }
    let conversion = formats.and_then(|(from, to)| Conversion::new(&from, &to, care(flags)));
    let keeps = asked.and_then(Place::driver).is_some_and(|driver| !driver.is_codec() || conversion.is_some_and(|conversion| !conversion.by_codec()));
    if !keeps {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    let found = formats.zip(conversion).and_then(|((from, to), conversion)| converter(&conversion, &from, &to, asked).map(|place| (place, conversion)));
    let Some((place, conversion)) = found else { return Ok(Reply::Return(NOTPOSSIBLE)) };
    if flags & OPEN_ASYNC != 0 {
        return Ok(Reply::Return(NOTPOSSIBLE));
    }
    if flags & OPEN_QUERY != 0 {
        return Ok(Reply::Return(NOERROR));
    }
    let handle = ctx.dll_mut().issue_stream().ok_or(unsupported(API, Msacm32Case::StreamsRunOut))?;
    put(ctx, API, out, 0, handle)?;
    ctx.dll_mut().streams.insert(handle, Stream { place, conversion, care: care(flags), strides: Strides::default(), prepared: BTreeMap::new() });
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
///
/// 篩型で絞らない: 旗はどの値でも (比べるだけ)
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
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (AcmHandle, Flags)) -> Result<Reply, End>)]
fn acm_stream_reset(ctx: &mut Ctx<'_, '_, Msacm32>, (handle, flags): (AcmHandle, Flags)) -> Result<Reply, End> {
    Ok(Reply::Return(plain(ctx.dll().streaming(handle.0), flags.0)))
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

/// 流れと頭と旗を確かめて頭を読む。
///
/// # 契約
/// - 拒む: 読めない頭なら `End`
/// - 後: [`plain`] の拒む答え、NULL の頭は MMSYSERR_INVALPARAM、他は読んだ頭 @test(sake::guests acmstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, (AcmHandle, Va, Flags)) -> Result<Result<Header, u32>, End>)]
fn handed(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, (handle, addr, flags): (AcmHandle, Va, Flags)) -> Result<Result<Header, u32>, End> {
    let answer = plain(ctx.dll().streaming(handle.0), flags.0);
    if answer != NOERROR {
        return Ok(Err(answer));
    }
    if addr.get() == 0 {
        return Ok(Err(INVALPARAM));
    }
    Header::read(ctx, api, addr.get()).map(Ok)
}

/// 頭に、用意した流れと元と先を覚える欄 (dwReservedDriver の後ろ) を書く。
///
/// # 契約
/// - 拒む: 書けない頭なら `End`
/// - 後: 流れが決まっていればハンドルと番地と大きさ、無ければ全て 0 @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書けなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, u32, Option<(u32, Buffers)>) -> Result<(), End>)]
fn keep(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, addr: u32, kept: Option<(u32, Buffers)>) -> Result<(), End> {
    let words = kept.map(|(handle, now)| [handle, now.source, now.given, now.target, now.room]).absent(Absent::Unset, [0; 5]);
    let bytes = sake::guest::le_bytes(&words);
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(addr.wrapping_add(KEPT)), &bytes).or_unsupported(api, Msacm32Case::UnwritableOut)
}

/// acmStreamPrepareHeader。
///
/// # 契約
/// - 拒む: 読めないか書けない頭なら `End`
/// - 後: 開いていない流れは MMSYSERR_INVALHANDLE、0 でない旗は MMSYSERR_INVALFLAG、NULL の頭は MMSYSERR_INVALPARAM、他は小さい cbStruct・NULL の番地・空の元は MMSYSERR_INVALPARAM、用意した頭は MMSYSERR_NOERROR、一つのまとまりに満たない元は ACMERR_NOTPOSSIBLE、足した駆動部の流れは [`own::prepare`] の答え、他は流れと元と先を頭に覚え PREPARED の印を立てて MMSYSERR_NOERROR @test(sake::guests acmuser::the_default_host_matches_windows) @test(sake::guests acmstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 頭の印を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (AcmHandle, Va, Flags)) -> Result<Reply, End>)]
fn acm_stream_prepare_header(ctx: &mut Ctx<'_, '_, Msacm32>, args: (AcmHandle, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "acmStreamPrepareHeader";
    let header = match handed(ctx, API, args)? {
        Ok(header) => header,
        Err(answer) => return Ok(Reply::Return(answer)),
    };
    let (handle, addr, _) = args;
    let buffers = header.buffers;
    if header.size < HEADER || buffers.source == 0 || buffers.target == 0 || buffers.given == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    if header.status & PREPARED != 0 {
        return Ok(Reply::Return(NOERROR));
    }
    if let Some(reply) = own::prepare(ctx, handle.0, addr.get(), (header.status, buffers))? {
        return Ok(reply);
    }
    let Some(conversion) = ctx.dll().streams.get(&handle.0).map(|stream| stream.conversion) else { return Ok(Reply::Return(INVALHANDLE)) };
    touch(ctx, &conversion)?;
    if conversion.forward(buffers.given).is_none() {
        return Ok(Reply::Return(NOTPOSSIBLE));
    }
    keep(ctx, API, addr.get(), Some((handle.0, buffers)))?;
    put(ctx, API, addr.get(), 4, header.status | PREPARED)?;
    if let Some(stream) = ctx.dll_mut().streams.get_mut(&handle.0) {
        stream.prepared.insert(addr.get(), buffers);
    }
    Ok(Reply::Return(NOERROR))
}

/// acmStreamUnprepareHeader。
///
/// # 契約
/// - 拒む: 読めないか書けない頭なら `End`
/// - 後: 開いていない流れは MMSYSERR_INVALHANDLE、0 でない旗は MMSYSERR_INVALFLAG、NULL の頭は MMSYSERR_INVALPARAM、他は用意していない頭は ACMERR_UNPREPARED、他の流れで用意した頭は MMSYSERR_INVALHANDLE、足した駆動部の流れは [`own::unprepare`] の答え。他は覚えた欄を 0 にし、二つの大きさを用意したときのものに戻し、PREPARED の印を下ろし、番地と大きさが用意したときと同じなら MMSYSERR_NOERROR、違えば MMSYSERR_INVALPARAM @test(sake::guests acmuser::the_default_host_matches_windows) @test(sake::guests acmstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 頭の印を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (AcmHandle, Va, Flags)) -> Result<Reply, End>)]
fn acm_stream_unprepare_header(ctx: &mut Ctx<'_, '_, Msacm32>, (handle, addr, flags): (AcmHandle, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "acmStreamUnprepareHeader";
    let header = match handed(ctx, API, (handle, addr, flags))? {
        Ok(header) => header,
        Err(answer) => return Ok(Reply::Return(answer)),
    };
    if header.status & PREPARED == 0 {
        return Ok(Reply::Return(UNPREPARED));
    }
    let Some(before) = ctx.dll().prepared(handle.0, addr.get()) else { return Ok(Reply::Return(INVALHANDLE)) };
    if let Some(reply) = own::unprepare(ctx, handle.0, addr.get(), (header.status, header.buffers), before)? {
        return Ok(reply);
    }
    let conversion = ctx.dll_mut().streams.get_mut(&handle.0).map(|stream| {
        stream.prepared.remove(&addr.get());
        stream.conversion
    });
    let Some(conversion) = conversion else { return Ok(Reply::Return(INVALHANDLE)) };
    touch(ctx, &conversion)?;
    put(ctx, API, addr.get(), FLAGS, 0)?;
    keep(ctx, API, addr.get(), None)?;
    put(ctx, API, addr.get(), own::GIVEN, before.given)?;
    put(ctx, API, addr.get(), own::ROOM, before.room)?;
    put(ctx, API, addr.get(), 4, header.status & !PREPARED)?;
    Ok(Reply::Return(if before == header.buffers { NOERROR } else { INVALPARAM }))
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
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (AcmHandle, Va, Flags)) -> Result<Reply, End>)]
fn acm_stream_convert(ctx: &mut Ctx<'_, '_, Msacm32>, (handle, addr, flags): (AcmHandle, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "acmStreamConvert";
    if !ctx.dll().streaming(handle.0) {
        return Ok(Reply::Return(INVALHANDLE));
    }
    if addr.get() == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    let header = Header::read(ctx, API, addr.get())?;
    if header.status & PREPARED == 0 {
        return Ok(Reply::Return(UNPREPARED));
    }
    put(ctx, API, addr.get(), 20, 0)?;
    put(ctx, API, addr.get(), 36, 0)?;
    let Some(before) = ctx.dll().prepared(handle.0, addr.get()) else { return Ok(Reply::Return(INVALHANDLE)) };
    if flags.0 & !CONVERT_FLAGS != 0 {
        return Ok(Reply::Return(INVALFLAG));
    }
    let now = header.buffers;
    if !before.hold(&now) {
        return Ok(Reply::Return(INVALPARAM));
    }
    if let Some(reply) = own::convert(ctx, handle.0, addr.get(), (header.status, now), flags.0)? {
        return Ok(reply);
    }
    let Some(open) = ctx.dll().streams.get(&handle.0) else { return Ok(Reply::Return(INVALHANDLE)) };
    let (conversion, care, kept) = (open.conversion, open.care, open.strides);
    put(ctx, API, addr.get(), FLAGS, flags.0)?;
    let source = abi::read_vec(ctx.process(), ctx.env(), Va::new(now.source), host_len(now.given)).or_unsupported(API, Msacm32Case::UnreadableArgs)?;
    touch(ctx, &conversion)?;
    let mut strides = if flags.0 & CONVERT_START == 0 { kept } else { Strides::default() };
    let converted = conversion.convert(&source, now.room, Manner { whole: flags.0 & CONVERT_BLOCKALIGN != 0, care }, &mut strides).ok_or(state("変換の大きさ"))?;
    if let Some(open) = ctx.dll_mut().streams.get_mut(&handle.0) {
        open.strides = strides;
    }
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(now.target), &converted.bytes).or_unsupported(API, Msacm32Case::UnwritableOut)?;
    put(ctx, API, addr.get(), 4, header.status | DONE)?;
    put(ctx, API, addr.get(), 20, converted.used)?;
    put(ctx, API, addr.get(), 36, converted.wrote)?;
    Ok(Reply::Return(NOERROR))
}
