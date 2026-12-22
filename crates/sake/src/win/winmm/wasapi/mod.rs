//! 音の終端 (MMDevice API) と WASAPI: 終端を列挙する物 (IMMDeviceEnumerator)・終端の集まり・終端・終端の名前の項目 ([`device`])、
//! 共有モードのクライアントとその出力の面 ([`client`])。
//!
//! 出力の終端は、仮想の音の装置があれば一つ、無ければ無い ([`Speakers`](crate::run::Speakers))。入力の終端は無い (waveInGetNumDevs も 0)。
//!
//! 全て Windows 実機 (guest/wasapidev.golden・guest/wasapiclient.golden・guest/wasapirender.golden) で測った。
//! - 列挙する物はプロセスに一つで、Windows が一つの参照を持ち続ける。
//! - 終端の IMMEndpoint と、クライアント・出力の面の IUnknown は、参照の数を分け合う別のポインタ。
//! - 集まりは終端の、終端は開いた名前の項目の、出力の面はクライアントの参照を一つ持つ。

mod client;
mod device;
mod format;
#[cfg(kani)]
mod proofs;
mod stream;
pub mod vtables;

use std::collections::BTreeMap;

use self::stream::Stream;
use super::Winmm;
use crate::end::End;
use crate::guest::Va;
use crate::host::{Output, Sound, SoundStream};
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::WinmmCase;
use crate::win::ctx::Ctx;
use crate::win::ole32::com::{Counted, IID_IUNKNOWN, Interface, S_OK, guid};
use crate::win::{Env, Reply, state};

/// E_POINTER。
const E_POINTER: u32 = 0x8000_4003;
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;

/// 音の終端のオブジェクト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
enum Thing {
    /// 終端を列挙する物。
    Enumerator,
    /// 終端の集まり (一つの終端か、空)。
    Collection(Option<u32>),
    /// 出力の終端 (読む・書く・読み書きの使い方ごとの、開いた名前の項目)。
    Device([Option<u32>; 3]),
    /// 終端の名前の項目。
    Store,
    /// 共有モードのクライアント。
    Client,
    /// クライアント `0` の出力の面。
    Render(u32),
}

/// 測ったインターフェイス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
enum Wanted {
    /// IUnknown。
    Unknown,
    /// IMMDeviceEnumerator。
    Enumerator,
    /// IMMDeviceCollection。
    Collection,
    /// IMMDevice。
    Device,
    /// IMMEndpoint。
    Endpoint,
    /// IPropertyStore。
    Store,
    /// IAudioClient。
    Client,
    /// IAudioRenderClient。
    Render,
    /// IAudioCaptureClient。
    Capture,
}

/// IID_IMMDeviceEnumerator。
const IID_ENUMERATOR: [u8; 16] = guid(0xA956_64D2, 0x9614, 0x4F35, [0xA7, 0x46, 0xDE, 0x8D, 0xB6, 0x36, 0x17, 0xE6]);
/// IID_IMMDeviceCollection。
const IID_COLLECTION: [u8; 16] = guid(0x0BD7_A1BE, 0x7A1A, 0x44DB, [0x83, 0x97, 0xCC, 0x53, 0x92, 0x38, 0x7B, 0x5E]);
/// IID_IMMDevice。
const IID_DEVICE: [u8; 16] = guid(0xD666_063F, 0x1587, 0x4E43, [0x81, 0xF1, 0xB9, 0x48, 0xE8, 0x07, 0x36, 0x3F]);
/// IID_IMMEndpoint。
const IID_ENDPOINT: [u8; 16] = guid(0x1BE0_9788, 0x6894, 0x4089, [0x85, 0x86, 0x9A, 0x2A, 0x6C, 0x26, 0x5A, 0xC5]);
/// IID_IPropertyStore。
const IID_STORE: [u8; 16] = guid(0x886D_8EEB, 0x8CF2, 0x4446, [0x8D, 0x02, 0xCD, 0xBA, 0x1D, 0xBD, 0xCF, 0x99]);
/// IID_IAudioClient。
const IID_CLIENT: [u8; 16] = guid(0x1CB9_AD4C, 0xDBFA, 0x4C32, [0xB1, 0x78, 0xC2, 0xF5, 0x68, 0xA7, 0x03, 0xB2]);
/// IID_IAudioRenderClient。
const IID_RENDER: [u8; 16] = guid(0xF294_ACFC, 0x3146, 0x4483, [0xA7, 0xBF, 0xAD, 0xDC, 0xA7, 0xC2, 0x60, 0xE2]);
/// IID_IAudioCaptureClient。
const IID_CAPTURE: [u8; 16] = guid(0xC8AD_BD64, 0xE71E, 0x48A0, [0xA4, 0xDE, 0x18, 0x5C, 0x39, 0x5C, 0xD3, 0x17]);

impl Wanted {
    /// IID `iid` のインターフェイス。
    ///
    /// # 契約
    /// - 拒む: 測っていない IID は `None`
    /// - 後: 表の IID のインターフェイス @test(sake::guests wasapidev::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: IID はどのバイト列でも (表を引くだけ)
    #[flux_rs::spec(fn(&[u8; 16]) -> Option<Wanted>)]
    const fn of(iid: &[u8; 16]) -> Option<Wanted> {
        match *iid {
            IID_IUNKNOWN => Some(Wanted::Unknown),
            IID_ENUMERATOR => Some(Wanted::Enumerator),
            IID_COLLECTION => Some(Wanted::Collection),
            IID_DEVICE => Some(Wanted::Device),
            IID_ENDPOINT => Some(Wanted::Endpoint),
            IID_STORE => Some(Wanted::Store),
            IID_CLIENT => Some(Wanted::Client),
            IID_RENDER => Some(Wanted::Render),
            IID_CAPTURE => Some(Wanted::Capture),
            _ => None,
        }
    }
}

/// 尋ねた IID へのオブジェクトの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Face {
    /// 主なポインタ。
    Main,
    /// 参照の数を分け合う、もう一つのポインタ。
    Second,
    /// 答えない。
    Refused,
}

impl Thing {
    /// 主なポインタの仮想関数の表。
    ///
    /// # 契約
    /// - 後: 種類の表 @test(sake::guests wasapidev::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> &Interface)]
    const fn interface(self) -> &'static Interface {
        match self {
            Thing::Enumerator => &vtables::IMMDEVICEENUMERATOR,
            Thing::Collection(_) => &vtables::IMMDEVICECOLLECTION,
            Thing::Device(_) => &vtables::IMMDEVICE,
            Thing::Store => &vtables::IPROPERTYSTORE,
            Thing::Client => &vtables::IAUDIOCLIENT,
            Thing::Render(_) => &vtables::IAUDIORENDERCLIENT,
        }
    }

    /// もう一つのポインタの仮想関数の表。
    ///
    /// # 契約
    /// - 後: 終端は IMMEndpoint、他は IUnknown @test(sake::guests wasapidev::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> &Interface)]
    const fn second_interface(self) -> &'static Interface {
        match self {
            Thing::Device(_) => &vtables::IMMENDPOINT,
            Thing::Enumerator | Thing::Collection(_) | Thing::Store | Thing::Client | Thing::Render(_) => &vtables::IUNKNOWN,
        }
    }

    /// `wanted` への答え (どちらのポインタに尋ねても同じ)。
    ///
    /// # 契約
    /// - 後: 自分のインターフェイスは `Main`。IUnknown は、クライアントと出力の面だけ `Second` で、他は `Main`。終端の IMMEndpoint は `Second`。他は `Refused` @kani(wasapi_faces) @test(sake::guests wasapidev::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self, Wanted) -> Face)]
    const fn face(self, wanted: Wanted) -> Face {
        match (self, wanted) {
            (Thing::Client | Thing::Render(_), Wanted::Unknown) | (Thing::Device(_), Wanted::Endpoint) => Face::Second,
            (Thing::Enumerator, Wanted::Unknown | Wanted::Enumerator)
            | (Thing::Collection(_), Wanted::Unknown | Wanted::Collection)
            | (Thing::Device(_), Wanted::Unknown | Wanted::Device)
            | (Thing::Store, Wanted::Unknown | Wanted::Store)
            | (Thing::Client, Wanted::Client)
            | (Thing::Render(_), Wanted::Render) => Face::Main,
            _ => Face::Refused,
        }
    }

    /// 消えるときに手放す、他のオブジェクトの参照。
    ///
    /// # 契約
    /// - 後: 集まりは終端、終端は使い方ごとに開いた名前の項目、出力の面はクライアント、他は無い @kani(wasapi_faces)
    ///
    /// 篩型で絞らない: 番地はどの値でも (写すだけ)
    #[flux_rs::spec(fn(Self) -> [Option<u32>; 3])]
    const fn holds(self) -> [Option<u32>; 3] {
        match self {
            Thing::Collection(held) => [held, None, None],
            Thing::Device(held) => held,
            Thing::Render(client) => [Some(client), None, None],
            Thing::Enumerator | Thing::Store | Thing::Client => [None; 3],
        }
    }
}

/// 音の終端のオブジェクトの全て。
#[derive(Debug, Default)]
pub struct Audio {
    /// 主なポインタからオブジェクトへ。
    things: Counted<Thing>,
    /// もう一つのポインタから主なポインタへ。
    seconds: BTreeMap<u32, u32>,
    /// クライアントから、用意した流れへ。
    streams: BTreeMap<u32, Stream>,
    /// プロセスに一つの、終端を列挙する物。
    enumerator: Option<u32>,
    /// 混ぜる形式を尋ねたことがあるか。
    mixed: bool,
    /// 流れを用意したことがあるか。
    prepared: bool,
    /// 区画を貸したままの Reset を断ったことがあるか。
    pending: bool,
}

impl Audio {
    /// 開いている音の流れを全て閉じる (実行の終わり)。
    ///
    /// # 契約
    /// - 後: 今までに装置が取ったフレームを渡し、用意した流れごとに閉じる知らせを出す。二度目は何もしない @test(a_step_limit_anywhere_returns_every_host_file)
    /// - 変える: self, env
    pub(in crate::win) fn close(&mut self, env: &mut Env<'_>) {
        for (client, mut stream) in core::mem::take(&mut self.streams) {
            finish(&mut stream, env, client);
        }
    }
}

/// クライアント `client` の流れ `stream` の装置を今まで進め、取ったフレームをホストへ渡す。
///
/// # 契約
/// - 後: 取ったフレームがあれば渡す @test(sake::guests wasapirender::the_default_host_matches_windows)
/// - 変える: stream, env
///
/// 篩型で絞らない: 番地はどの値でも (流れの識別に使うだけ)
#[flux_rs::spec(fn(&mut Stream, &mut Env, u32))]
fn advance(stream: &mut Stream, env: &mut Env<'_>, client: u32) {
    let now = env.kernel.now();
    if let Some(bytes) = stream.settle(now) {
        env.outputs.push(Output::Sound(Sound::Play { stream: SoundStream(client), at: now, bytes }));
    }
}

/// クライアント `client` の流れを終える。
///
/// # 契約
/// - 後: 今までに装置が取ったフレームを渡し、流れを閉じる知らせを出す @test(sake::guests wasapirender::the_default_host_matches_windows)
/// - 変える: stream, env
///
/// 篩型で絞らない: 番地はどの値でも (流れの識別に使うだけ)
#[flux_rs::spec(fn(&mut Stream, &mut Env, u32))]
fn finish(stream: &mut Stream, env: &mut Env<'_>, client: u32) {
    advance(stream, env, client);
    env.outputs.push(Output::Sound(Sound::Close { stream: SoundStream(client) }));
}

/// `this` のオブジェクトの主なポインタと種類。
///
/// # 契約
/// - 拒む: 音の終端のオブジェクトでないポインタなら `api` の `End`
/// - 後: 主なポインタと種類 @test(sake::guests wasapidev::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Winmm>, &str, u32) -> Result<(u32, Thing), End>)]
fn thing(ctx: &Ctx<'_, '_, Winmm>, api: &'static str, this: u32) -> Result<(u32, Thing), End> {
    let audio = &ctx.dll().audio;
    let main = audio.seconds.get(&this).copied().unwrap_or(this);
    audio.things.counted_value(main).map(|thing| (main, thing)).ok_or(unsupported(api, WinmmCase::AudioNotObject))
}

/// 参照 1 の新しいオブジェクト。
///
/// # 契約
/// - 拒む: 区画を作れなければ `End`
/// - 後: 新しい区画のポインタ @test(sake::guests wasapidev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表に載せるだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, Thing) -> Result<u32, End>)]
fn make(ctx: &mut Ctx<'_, '_, Winmm>, thing: Thing) -> Result<u32, End> {
    let addr = ctx.com_object(thing.interface())?;
    ctx.dll_mut().audio.things.counted_insert(addr, thing);
    Ok(addr)
}

/// `api` の出力先 `out` へ `bytes` を書く。
///
/// # 契約
/// - 拒む: 書けなければ `End` (Windows で測っていない)
/// - 後: `out` へ `bytes` を書いた @test(sake::guests wasapidev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32, &[u8]) -> Result<(), End>)]
fn put(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, out: u32, bytes: &[u8]) -> Result<(), End> {
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(out), bytes).or_unsupported(api, WinmmCase::UnwritableAudioOut)
}

/// ポインタの出力先 `out` へ NULL を書いて、失敗 `answer` を答える。
///
/// # 契約
/// - 拒む: 書けなければ `End`
/// - 後: `out` は NULL で、答えは `answer` @test(sake::guests wasapidev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地と答えはどの値でも (書いて返すだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32, u32) -> Result<Reply, End>)]
fn refuse(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, out: u32, answer: u32) -> Result<Reply, End> {
    put(ctx, api, out, &0u32.to_le_bytes())?;
    Ok(Reply::Return(answer))
}

/// ゲストのメモリの GUID の 16 バイト。
///
/// # 契約
/// - 拒む: 読めない番地は `End`
/// - 後: `addr` からの 16 バイト @test(sake::guests wasapidev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32) -> Result<Wanted, End>)]
fn wanted(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, addr: u32) -> Result<Wanted, End> {
    let mut iid = [0u8; 16];
    abi::read_into(ctx.process(), ctx.env(), Va::new(addr), &mut iid).or_unsupported(api, WinmmCase::UnreadableAudioArgument)?;
    Wanted::of(&iid).ok_or(unsupported(api, WinmmCase::AudioInterface))
}

/// `main` のオブジェクト `thing` の、もう一つのポインタ (無ければ作る)。
///
/// # 契約
/// - 拒む: 区画を作れなければ `End`
/// - 後: オブジェクトが生きている間は同じポインタ @test(sake::guests wasapiface::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表に載せるだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, Thing) -> Result<u32, End>)]
fn second(ctx: &mut Ctx<'_, '_, Winmm>, main: u32, thing: Thing) -> Result<u32, End> {
    if let Some(second) = second_of(&ctx.dll().audio.seconds, main) {
        return Ok(second);
    }
    let second = ctx.com_object(thing.second_interface())?;
    ctx.dll_mut().audio.seconds.insert(second, main);
    Ok(second)
}

/// 主なポインタ `main` の、もう一つのポインタ。
///
/// # 契約
/// - 拒む: 作っていなければ `None`
/// - 後: 作ったポインタ @test(sake::guests wasapiface::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&BTreeMap<u32, u32>, u32) -> Option<u32>)]
fn second_of(seconds: &BTreeMap<u32, u32>, main: u32) -> Option<u32> {
    seconds.iter().find(|(_, held)| **held == main).map(|(second, _)| *second)
}

/// 終端を列挙する物の `iid` のポインタを引く (CoCreateInstance の作り手)。
///
/// # 契約
/// - 拒む: 測っていない IID、区画を作れなければ `End`
/// - 後: 答えない IID なら `None`。他はプロセスに一つの物で、参照を一つ増やす @test(sake::guests wasapidev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: IID はどのバイト列でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, [u8; 16]) -> Result<Option<u32>, End>)]
pub(in crate::win) fn activate(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, iid: [u8; 16]) -> Result<Option<u32>, End> {
    let wanted = Wanted::of(&iid).ok_or(unsupported(api, WinmmCase::AudioInterface))?;
    if Thing::Enumerator.face(wanted) != Face::Main {
        return Ok(None);
    }
    let enumerator = match ctx.dll().audio.enumerator {
        Some(enumerator) => enumerator,
        None => {
            // 初めの参照は Windows が持ち続ける。
            let enumerator = make(ctx, Thing::Enumerator)?;
            ctx.dll_mut().audio.enumerator = Some(enumerator);
            enumerator
        }
    };
    ctx.dll_mut().audio.things.counted_add(enumerator)?;
    Ok(Some(enumerator))
}

/// IUnknown::QueryInterface。
///
/// # 契約
/// - 拒む: 音の終端のオブジェクトでないポインタ、読めないか測っていない IID、書けない出力先なら `End`
/// - 後: 答える IID なら [`Thing::face`] のポインタを書いて参照を増やし S_OK。答えなければ NULL を書いて E_NOINTERFACE。最後のエラーは変えない @test(sake::guests wasapidev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, u32, u32)) -> Result<Reply, End>)]
fn query_interface(ctx: &mut Ctx<'_, '_, Winmm>, (this, iid, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IMMDeviceEnumerator::QueryInterface";
    let (main, thing) = thing(ctx, API, this)?;
    let wanted = wanted(ctx, API, iid)?;
    let found = match thing.face(wanted) {
        Face::Main => main,
        Face::Second => second(ctx, main, thing)?,
        Face::Refused => return refuse(ctx, API, out, E_NOINTERFACE),
    };
    ctx.dll_mut().audio.things.counted_add(main)?;
    put(ctx, API, out, &found.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// IUnknown::AddRef。
///
/// # 契約
/// - 拒む: 音の終端のオブジェクトでないポインタなら `End`
/// - 後: 参照を一つ増やし、増やした後の数。最後のエラーは変えない @test(sake::guests wasapidev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32,)) -> Result<Reply, End>)]
fn add_ref(ctx: &mut Ctx<'_, '_, Winmm>, (this,): (u32,)) -> Result<Reply, End> {
    let (main, _) = thing(ctx, "IMMDeviceEnumerator::AddRef", this)?;
    Ok(Reply::Return(ctx.dll_mut().audio.things.counted_add(main)?))
}

/// IUnknown::Release。
///
/// # 契約
/// - 拒む: 音の終端のオブジェクトでないポインタなら `End`
/// - 後: 参照を一つ減らして残りの数。0 になれば消し、持っていた参照も減らす。最後のエラーは変えない @test(sake::guests wasapidev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 忘れた後で区画を空ける途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32,)) -> Result<Reply, End>)]
fn release(ctx: &mut Ctx<'_, '_, Winmm>, (this,): (u32,)) -> Result<Reply, End> {
    let (main, _) = thing(ctx, "IMMDeviceEnumerator::Release", this)?;
    let (refs, removed) = ctx.dll_mut().audio.things.counted_release(main)?;
    let mut gone: Vec<(u32, Thing)> = removed.map(|thing| (main, thing)).into_iter().collect();
    while let Some((addr, thing)) = gone.pop() {
        forget(ctx, addr, thing)?;
        for held in thing.holds().into_iter().flatten() {
            gone.extend(ctx.dll_mut().audio.things.counted_release(held)?.1.map(|thing| (held, thing)));
        }
    }
    Ok(Reply::Return(refs))
}

/// 参照の無くなったオブジェクト `thing` の、流れともう一つのポインタと区画を片付ける。
///
/// # 契約
/// - 前: `main` は表から外したばかりのオブジェクトの主なポインタ @caller
/// - 拒む: 区画を空けられなければ `End`
/// - 後: 区画が空きに戻る。クライアントなら流れを閉じ、出力の面ならクライアントがそれを忘れる @test(sake::guests wasapirender::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 片付ける途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表から外すだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, Thing) -> Result<(), End>)]
fn forget(ctx: &mut Ctx<'_, '_, Winmm>, main: u32, thing: Thing) -> Result<(), End> {
    let (winmm, _, env) = ctx.parts();
    let audio = &mut winmm.audio;
    let mut lent = None;
    match thing {
        Thing::Enumerator => audio.enumerator = None,
        Thing::Render(client) => audio.streams.get_mut(&client).ok_or(state("出力の面のクライアントの流れが無い"))?.render = None,
        Thing::Client => {
            if let Some(mut stream) = audio.streams.remove(&main) {
                finish(&mut stream, env, main);
                lent = Some(stream.base);
            }
        }
        Thing::Collection(_) | Thing::Device(_) | Thing::Store => {}
    }
    let second = second_of(&audio.seconds, main);
    if let Some(second) = second {
        audio.seconds.remove(&second);
        ctx.free_com_object(second)?;
    }
    if let Some(base) = lent {
        super::needs::release_sound(ctx, base)?;
    }
    ctx.free_com_object(main)
}
