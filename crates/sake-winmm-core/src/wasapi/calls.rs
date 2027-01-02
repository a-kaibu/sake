//! 音の終端の COM の関数: IUnknown と終端の列挙。区画の確保・後片付け・ゲストのヒープは呼ぶ側に頼む。

pub mod control;
pub mod endpoint;
pub mod enumeration;
pub mod events;
pub mod formats;
pub mod listeners;
pub mod pending;
pub mod prepare;
pub mod properties;
pub mod render;
pub mod services;
pub mod shared;
pub mod streaming;
pub mod unknown;
pub mod values;
pub mod volumes;

use kome::{Instant, ObjectId};
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::invoke::Invoke;
use sake_winapi::step::{Ask, Halt, refuse_fault};

use super::audio::Audio;
use super::objects::{Face, Thing};
use super::stream::Stream;

sake_core::cases! {
    /// 音の終端の関数の、扱わない使い方。
    AudioCase {
        NotObject = "音の終端のオブジェクトでないポインタ",
        Interface = "測っていない音の終端のインターフェイス",
        UnreadableArgument = "読めない音の終端の引数",
        UnwritableOut = "書けない音の終端の出力先",
        States = "測っていない終端の状態の組",
        EndpointName = "終端の番号の形でない、波括弧で始まる名前",
        Property = "測っていない音の終端の項目",
        ReleaseFlags = "測っていない旗の IAudioRenderClient::ReleaseBuffer",
        Initialize = "測っていない旗の組み合わせ・周期・長さの IAudioClient::Initialize",
        Event = "イベントでないハンドルか、知らせを使わないクライアントへの無いハンドルの IAudioClient::SetEventHandle",
        Exclusive = "排他モードの音の流れ",
        DevicePosition = "周波数を変換する流れの IAudioClock2::GetDevicePosition",
        Format = "測っていない形の WAVEFORMATEX",
        Activation = "CLSCTX_INPROC_SERVER・CLSCTX_LOCAL_SERVER・CLSCTX_ALL の他の文脈か、引数の付いた IMMDevice::Activate",
    }
}

/// E_POINTER。
pub const E_POINTER: u32 = 0x8000_4003;
/// E_NOINTERFACE。
pub const E_NOINTERFACE: u32 = 0x8000_4002;
/// E_INVALIDARG。
pub const E_INVALIDARG: u32 = 0x8007_0057;
/// S_OK。
pub const S_OK: u32 = 0;

/// 音の終端の関数の借りるもの。
pub struct Endpoints<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 音の終端の状態。
    pub audio: &'a mut Audio,
    /// 仮想の音の装置があるか。
    pub speakers: bool,
    /// 今の時刻。
    pub now: Instant,
}

/// 参照の無くなった物一つの後片付け。
#[derive(Debug)]
pub struct Gone {
    /// 起こす知らせのスレッドの印。
    pub wake: Option<ObjectId>,
    /// 終える流れと、そのクライアント。
    pub stream: Option<(u32, Stream)>,
    /// 空ける、主なポインタの他の区画。
    pub others: Vec<u32>,
    /// 空ける区画。
    pub main: u32,
}

/// 外へ頼むこと。答えは番地 (後片付けは 0)。
#[derive(Debug)]
pub enum Wanting {
    /// `thing` の主なポインタの区画を作る。
    Make(Thing),
    /// `thing` の主なポインタの他の面 `face` の区画を作る。
    MakeFace {
        /// オブジェクト。
        thing: Thing,
        /// 面。
        face: Face,
    },
    /// CoTaskMemAlloc の新しいブロックに `bytes` を入れる。
    Block {
        /// 中身。
        bytes: Vec<u8>,
        /// 何のブロックか (ヒープから取れない時の訳を言う関数の名前を決める)。
        of: Block,
    },
    /// 参照の無くなった物を片付ける。
    Dispose(Vec<Gone>),
    /// 音の区画を `len` バイトの領域に確保する (取れなければ答えは 0)。
    Pages(u32),
    /// クライアント `client` の流れをホストに開く (16 ビット)。
    Open {
        /// クライアント。
        client: u32,
        /// 周波数。
        rate: u32,
        /// チャンネルの数。
        channels: u16,
    },
    /// クライアント `client` の知らせのスレッドを作り、イベントを持つ。
    Pace {
        /// クライアント。
        client: u32,
        /// イベントの資源。
        event: ObjectId,
    },
    /// 知らせのスレッドを起こす。
    Wake(ObjectId),
    /// ゲストの関数を呼ぶ (通知の相手の AddRef・Release)。
    Call(Invoke),
    /// 音量の通知のスレッドを作る。
    Notifier,
    /// ホストへ、全ての流れに掛ける左右の振幅の倍率 (f32 のビット) を伝える。
    Loudness([u32; 2]),
    /// クライアント `client` の流れから装置が取ったフレームをホストへ渡す。
    Play {
        /// クライアント。
        client: u32,
        /// 取った時刻。
        at: Instant,
        /// PCM のバイト。
        bytes: Vec<u8>,
    },
}

/// ゲストのヒープに作るブロックの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    /// IMMDevice::GetId の文字列。
    Id,
    /// IPropertyStore::GetValue の文字列。
    Value,
    /// IAudioClient::GetMixFormat の形式。
    Mix,
    /// IAudioClient::IsFormatSupported の近い形式。
    Closest,
}

impl Ask for Wanting {
    type Reply = u32;
}

/// `this` のオブジェクトの主なポインタと種類。
///
/// # 契約
/// - 後: 主なポインタと種類 @test(prop_the_unknown_counts)
///
/// # Errors
///
/// 音の終端のオブジェクトでなければ [`Halt::Refused`]。
pub fn thing(audio: &Audio, this: u32) -> Result<(u32, Thing), Halt> {
    let main = audio.seconds.get(&this).map(|(main, _)| *main).absent(Absent::NotFound, this);
    audio.things.value(main).map(|thing| (main, thing)).ok_or(Halt::Refused(AudioCase::NotObject.into()))
}

/// 出力先 `out` へ `bytes` を書く。
///
/// # 契約
/// - 後: 書いた @test(prop_the_unknown_counts)
///
/// # Errors
///
/// 書けなければ [`Halt::Refused`] (Windows で測っていない)。
pub fn put(guest: &mut Guest<'_>, out: Va, bytes: &[u8]) -> Result<(), Halt> {
    refuse_fault(guest.write(out, bytes), AudioCase::UnwritableOut)
}

/// ポインタの出力先 `out` へ番地 `address` をプログラムの番地の幅で書く。
///
/// # 契約
/// - 後: 幅ごとのバイトを書いた @test(prop_the_unknown_counts)
///
/// # Errors
///
/// 書けなければ [`Halt::Refused`]。
pub fn give(guest: &mut Guest<'_>, out: WordOut, address: u32) -> Result<(), Halt> {
    put(guest, out.at(), &out.encoded(address))
}

/// 出力先 `out` へ NULL を書いて、失敗 `answer` を答える。
fn refused(guest: &mut Guest<'_>, out: WordOut, answer: u32) -> Result<u32, Halt> {
    give(guest, out, 0)?;
    Ok(answer)
}

/// 出力先を持つ続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Handing {
    /// 出力先。
    pub out: u32,
}

#[cfg(test)]
mod tests;
