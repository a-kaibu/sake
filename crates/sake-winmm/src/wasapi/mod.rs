//! 音の終端 (MMDevice API) と WASAPI: 終端を列挙する物 (IMMDeviceEnumerator)・終端の集まり・終端・終端の名前の項目 ([`device`])、
//! 共有モードのクライアントとその出力の面 ([`client`])。
//!
//! 出力の終端は、仮想の音の装置があれば一つ、無ければ無い ([`Speakers`](sake::run::Speakers))。入力の終端は無い (waveInGetNumDevs も 0)。
//!
//! 全て Windows 実機 (guest/wasapidev.golden・guest/wasapiclient.golden・guest/wasapirender.golden) で測った。
//! - 列挙する物はプロセスに一つで、Windows が一つの参照を持ち続ける。
//! - 終端の IMMEndpoint と、クライアント・出力の面の IUnknown は、参照の数を分け合う別のポインタ。
//! - 集まりは終端の、終端は開いた名前の項目の、出力の面はクライアントの参照を一つ持つ。

mod objects;
use self::objects::{thing, make, put, refuse, wanted, second, second_of};
mod unknown;
use self::unknown::{query_interface, add_ref, release};
mod client;
pub(crate) mod pacer;
mod device;
#[cfg(kani)]
mod proofs;
pub mod vtables;

use kome::ThreadId;
use sake_save::Save;
use sake_ordered::BTreeMap;

use sake_winmm_core::wasapi::stream::Stream;
use super::Winmm;
use sake::end::End;
use sake::host::{Output, Sound, SoundStream};
use sake::win::api::unsupported;
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Counted, IID_IUNKNOWN, Interface, guid};
use sake::win::{Env, state};

/// E_POINTER。
const E_POINTER: u32 = 0x8000_4003;
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;

/// 音の終端のオブジェクト。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
enum Thing {
    /// 終端を列挙する物。
    #[save(1)]
    Enumerator,
    /// 終端の集まり (一つの終端か、空)。
    #[save(2)]
    Collection(#[save(1)] Option<u32>),
    /// 出力の終端 (読む・書く・読み書きの使い方ごとの、開いた名前の項目)。
    #[save(3)]
    Device(#[save(1)] [Option<u32>; 3]),
    /// 終端の名前の項目。
    #[save(4)]
    Store,
    /// 共有モードのクライアント。
    #[save(5)]
    Client,
    /// クライアント `0` の出力の面。
    #[save(6)]
    Render(#[save(1)] u32),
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
const IID_ENUMERATOR: [u8; 16] = guid(0xA95664D2_9614_4F35_A746_DE8DB63617E6);
/// IID_IMMDeviceCollection。
const IID_COLLECTION: [u8; 16] = guid(0x0BD7A1BE_7A1A_44DB_8397_CC5392387B5E);
/// IID_IMMDevice。
const IID_DEVICE: [u8; 16] = guid(0xD666063F_1587_4E43_81F1_B948E807363F);
/// IID_IMMEndpoint。
const IID_ENDPOINT: [u8; 16] = guid(0x1BE09788_6894_4089_8586_9A2A6C265AC5);
/// IID_IPropertyStore。
const IID_STORE: [u8; 16] = guid(0x886D8EEB_8CF2_4446_8D02_CDBA1DBDCF99);
/// IID_IAudioClient。
const IID_CLIENT: [u8; 16] = guid(0x1CB9AD4C_DBFA_4C32_B178_C2F568A703B2);
/// IID_IAudioRenderClient。
const IID_RENDER: [u8; 16] = guid(0xF294ACFC_3146_4483_A7BF_ADDCA7C260E2);
/// IID_IAudioCaptureClient。
const IID_CAPTURE: [u8; 16] = guid(0xC8ADBD64_E71E_48A0_A4DE_185C395CD317);

impl Wanted {
    /// IID `iid` のインターフェイス。
    ///
    /// # 契約
    /// - 拒む: 測っていない IID は `None`
    /// - 後: 表の IID のインターフェイス @test(sake::guests wasapidev::the_default_host_matches_windows)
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
#[derive(Debug, Default, Save)]
pub struct Audio {
    /// 主なポインタからオブジェクトへ。
    #[save(1)]
    things: Counted<Thing>,
    /// もう一つのポインタから主なポインタへ。
    #[save(2)]
    seconds: BTreeMap<u32, u32>,
    /// クライアントから、用意した流れへ。
    #[save(3)]
    streams: BTreeMap<u32, Stream>,
    /// 知らせのスレッドから、その知らせへ。
    #[save(8)]
    pacers: BTreeMap<ThreadId, pacer::Pacer>,
    /// プロセスに一つの、終端を列挙する物。
    #[save(4)]
    enumerator: Option<u32>,
    /// 混ぜる形式を尋ねたことがあるか。
    #[save(5)]
    mixed: bool,
    /// 流れを用意したことがあるか。
    #[save(6)]
    prepared: bool,
    /// 区画を貸したままの Reset を断ったことがあるか。
    #[save(7)]
    pending: bool,
}

impl Audio {
    /// `thread` が知らせのスレッドか。
    pub(crate) fn paces(&self, thread: ThreadId) -> bool {
        self.pacers.contains_key(&thread)
    }

    /// 開いている音の流れを全て閉じる (実行の終わり)。
    ///
    /// # 契約
    /// - 後: 今までに装置が取ったフレームを渡し、用意した流れごとに閉じる知らせを出す。二度目は何もしない @test(a_step_limit_anywhere_returns_every_host_file)
    pub(crate) fn close(&mut self, env: &mut Env<'_>) {
        for (client, mut stream) in core::mem::take(&mut self.streams) {
            finish(&mut stream, env, client);
        }
    }
}

/// クライアント `client` の流れ `stream` の装置を今まで進め、取ったフレームをホストへ渡す。
///
/// # 契約
/// - 後: 取ったフレームがあれば渡す @test(sake::guests wasapirender::the_default_host_matches_windows)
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
#[flux_rs::spec(fn(&mut Stream, &mut Env, u32))]
fn finish(stream: &mut Stream, env: &mut Env<'_>, client: u32) {
    advance(stream, env, client);
    env.outputs.push(Output::Sound(Sound::Close { stream: SoundStream(client) }));
}

/// 終端を列挙する物の `iid` のポインタを引く (CoCreateInstance の作り手)。
///
/// # 契約
/// - 拒む: 測っていない IID、区画を作れなければ `End`
/// - 後: 答えない IID なら `None`。他はプロセスに一つの物で、参照を一つ増やす @test(sake::guests wasapidev::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, [u8; 16]) -> Result<Option<u32>, End>)]
pub(crate) fn activate(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, iid: [u8; 16]) -> Result<Option<u32>, End> {
    let wanted = Wanted::of(&iid).ok_or(unsupported(api, WinmmCase::AudioInterface))?;
    if Thing::Enumerator.face(wanted) != Face::Main {
        return Ok(None);
    }
    if ctx.dll().audio.enumerator.is_none() {
        // 初めの参照は Windows が持ち続ける。
        let made = make(ctx, Thing::Enumerator)?;
        ctx.dll_mut().audio.enumerator = Some(made);
    }
    let enumerator = ctx.dll().audio.enumerator.ok_or(state("作ったばかりの装置の列挙の物が無い"))?;
    ctx.dll_mut().audio.things.counted_add(enumerator)?;
    Ok(Some(enumerator))
}
