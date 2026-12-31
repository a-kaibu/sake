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
use sake::win::ole32::com::{Counted, Interface};
use sake_winmm_core::wasapi::objects::{Face, Thing, Wanted};
use sake::win::{Env, state};

/// E_POINTER。
const E_POINTER: u32 = 0x8000_4003;
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// E_OUTOFMEMORY。
const E_OUTOFMEMORY: u32 = 0x8007_000e;
/// 掛け算の溢れ (HRESULT_FROM_WIN32(ERROR_ARITHMETIC_OVERFLOW))。
const ARITHMETIC_OVERFLOW: u32 = 0x8007_0216;

/// 種類ごとの、主なポインタの仮想関数の表。
const fn interface_of(thing: Thing) -> &'static Interface {
    match thing {
        Thing::Enumerator => &vtables::IMMDEVICEENUMERATOR,
        Thing::Collection(_) => &vtables::IMMDEVICECOLLECTION,
        Thing::Device(_) => &vtables::IMMDEVICE,
        Thing::Store => &vtables::IPROPERTYSTORE,
        Thing::Client => &vtables::IAUDIOCLIENT,
        Thing::Render(_) => &vtables::IAUDIORENDERCLIENT,
    }
}

/// 種類ごとの、もう一つのポインタの仮想関数の表 (終端は IMMEndpoint、他は IUnknown)。
const fn second_interface_of(thing: Thing) -> &'static Interface {
    match thing {
        Thing::Device(_) => &vtables::IMMENDPOINT,
        Thing::Enumerator | Thing::Collection(_) | Thing::Store | Thing::Client | Thing::Render(_) => &vtables::IUNKNOWN,
    }
}

/// 音の終端のオブジェクトの全て。
#[derive(Debug, Default, Save)]
pub struct Audio {
    /// 主なポインタからオブジェクトへ。
    things: Counted<Thing>,
    /// もう一つのポインタから主なポインタへ。
    seconds: BTreeMap<u32, u32>,
    /// クライアントから、用意した流れへ。
    streams: BTreeMap<u32, Stream>,
    /// 知らせのスレッドから、その知らせへ。
    pacers: BTreeMap<ThreadId, pacer::Pacer>,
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
