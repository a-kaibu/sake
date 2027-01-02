//! 音の終端の COM の物の種類と、答えるインターフェイス。

use sake_num::guid;
use sake_save::Save;

/// IID_IUnknown。
const IID_IUNKNOWN: [u8; 16] = guid(0x0000_0000_0000_0000_C000_0000_0000_0046);

/// 音の終端のオブジェクト。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Thing {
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
    /// クライアント `0` の時計。
    Clock(u32),
    /// クライアント `0` のセッションの音量。
    Simple(u32),
    /// クライアント `0` の流れの音量。
    Levels(u32),
    /// 出力の終端の音量。
    Volume,
}

/// 測ったインターフェイス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Wanted {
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
    /// IAudioClient・IAudioClient2・IAudioClient3 (同じポインタ)。
    Client,
    /// IAudioClient2。
    Client2,
    /// IAudioClient3。
    Client3,
    /// IAudioRenderClient。
    Render,
    /// IAudioCaptureClient。
    Capture,
    /// IAudioClock。
    Clock,
    /// IAudioClock2。
    Clock2,
    /// ISimpleAudioVolume。
    Simple,
    /// IAudioStreamVolume。
    Levels,
    /// IAudioEndpointVolume。
    Volume,
    /// IAudioEndpointVolumeEx。
    VolumeEx,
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
/// IID_IAudioClient2。
const IID_CLIENT2: [u8; 16] = guid(0x726778CD_F60A_4EDA_82DE_E47610CD78AA);
/// IID_IAudioClient3。
const IID_CLIENT3: [u8; 16] = guid(0x7ED4EE07_8E67_4CD4_8C1A_2B7A5987AD42);
/// IID_IAudioRenderClient。
pub(super) const IID_RENDER: [u8; 16] = guid(0xF294ACFC_3146_4483_A7BF_ADDCA7C260E2);
/// IID_IAudioCaptureClient。
const IID_CAPTURE: [u8; 16] = guid(0xC8ADBD64_E71E_48A0_A4DE_185C395CD317);

/// IID_IAudioClock。
const IID_CLOCK: [u8; 16] = guid(0xCD63314F_3FBA_4A1B_812C_EF96358728E7);
/// IID_IAudioClock2。
const IID_CLOCK2: [u8; 16] = guid(0x6F49FF73_6727_49AC_A008_D98CF5E70048);
/// IID_ISimpleAudioVolume。
const IID_SIMPLE: [u8; 16] = guid(0x87CE5498_68D6_44E5_9215_6DA47EF883D8);
/// IID_IAudioStreamVolume。
const IID_LEVELS: [u8; 16] = guid(0x93014887_242D_4068_8A15_CF5E93B90FE3);
/// IID_IAudioEndpointVolume。
const IID_VOLUME: [u8; 16] = guid(0x5CDF2C82_841E_4546_9722_0CF74078229A);
/// IID_IAudioEndpointVolumeEx。
const IID_VOLUME_EX: [u8; 16] = guid(0x66E11784_F695_4F28_A505_A7080081A78F);

impl Wanted {
    /// IID `iid` のインターフェイス。
    ///
    /// # 契約
    /// - 拒む: 測っていない IID は `None`
    /// - 後: 表の IID のインターフェイス @test(prop_things_answer_their_faces)
    #[must_use]
    pub const fn of(iid: &[u8; 16]) -> Option<Wanted> {
        match *iid {
            IID_IUNKNOWN => Some(Wanted::Unknown),
            IID_ENUMERATOR => Some(Wanted::Enumerator),
            IID_COLLECTION => Some(Wanted::Collection),
            IID_DEVICE => Some(Wanted::Device),
            IID_ENDPOINT => Some(Wanted::Endpoint),
            IID_STORE => Some(Wanted::Store),
            IID_CLIENT => Some(Wanted::Client),
            IID_CLIENT2 => Some(Wanted::Client2),
            IID_CLIENT3 => Some(Wanted::Client3),
            IID_RENDER => Some(Wanted::Render),
            IID_CAPTURE => Some(Wanted::Capture),
            IID_CLOCK => Some(Wanted::Clock),
            IID_CLOCK2 => Some(Wanted::Clock2),
            IID_SIMPLE => Some(Wanted::Simple),
            IID_LEVELS => Some(Wanted::Levels),
            IID_VOLUME => Some(Wanted::Volume),
            IID_VOLUME_EX => Some(Wanted::VolumeEx),
            _ => None,
        }
    }
}

/// 尋ねた IID へのオブジェクトの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Face {
    /// 主なポインタ。
    Main,
    /// 参照の数を分け合う、もう一つのポインタ。
    Second,
    /// 参照の数を分け合う、三つ目のポインタ (IAudioClock の IAudioClock2)。
    Third,
    /// 答えない。
    Refused,
}

impl Thing {
    /// `wanted` への答え (どちらのポインタに尋ねても同じ)。
    ///
    /// # 契約
    /// - 後: 自分のインターフェイスは `Main`。IUnknown は、クライアントとそのサービスだけ `Second` で、他は `Main`。終端の IMMEndpoint は `Second`、時計の IAudioClock2 は `Third`。他は `Refused` @kani(wasapi_faces) @test(prop_things_answer_their_faces)
    #[must_use]
    pub const fn face(self, wanted: Wanted) -> Face {
        match (self, wanted) {
            (Thing::Client | Thing::Render(_) | Thing::Clock(_) | Thing::Simple(_) | Thing::Levels(_), Wanted::Unknown) | (Thing::Device(_), Wanted::Endpoint) => Face::Second,
            (Thing::Enumerator, Wanted::Unknown | Wanted::Enumerator)
            | (Thing::Collection(_), Wanted::Unknown | Wanted::Collection)
            | (Thing::Device(_), Wanted::Unknown | Wanted::Device)
            | (Thing::Store, Wanted::Unknown | Wanted::Store)
            | (Thing::Client, Wanted::Client | Wanted::Client2 | Wanted::Client3)
            | (Thing::Render(_), Wanted::Render)
            | (Thing::Clock(_), Wanted::Clock)
            | (Thing::Simple(_), Wanted::Simple)
            | (Thing::Levels(_), Wanted::Levels)
            | (Thing::Volume, Wanted::Unknown | Wanted::Volume | Wanted::VolumeEx) => Face::Main,
            (Thing::Clock(_), Wanted::Clock2) => Face::Third,
            _ => Face::Refused,
        }
    }

    /// 消えるときに手放す、他のオブジェクトの参照。
    ///
    /// # 契約
    /// - 後: 集まりは終端、終端は使い方ごとに開いた名前の項目、クライアントのサービスはクライアント、他は無い @kani(wasapi_faces)
    #[must_use]
    pub const fn holds(self) -> [Option<u32>; 3] {
        match self {
            Thing::Collection(held) => [held, None, None],
            Thing::Device(held) => held,
            Thing::Render(client) | Thing::Clock(client) | Thing::Simple(client) | Thing::Levels(client) => [Some(client), None, None],
            Thing::Enumerator | Thing::Store | Thing::Client | Thing::Volume => [None; 3],
        }
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
