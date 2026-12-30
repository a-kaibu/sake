//! IUnknown の方法 (QueryInterface・AddRef・Release) と参照の数 — 実機の規則は guest/dsound.golden と guest/dsound8.golden。

use kome::{ObjectId, Resource};
use sake_num::guid;
use sake_ordered::BTreeMap;
use sake_winapi::step::Ask;

use crate::cases::DsoundCase;
use crate::object::{Kind, Object, Version};
use sake_winapi::step::Halt;

pub mod query;
pub mod release;
#[cfg(test)]
mod tests;

/// IID_IUnknown。
pub const IID_IUNKNOWN: [u8; 16] = guid(0x0000_0000_0000_0000_C000_0000_0000_0046);
/// IID_IDirectSound。
pub const IID_IDIRECTSOUND: [u8; 16] = guid(0x279A_FA83_4981_11CE_A521_0020_AF0B_E560);
/// IID_IDirectSound8。
pub const IID_IDIRECTSOUND8: [u8; 16] = guid(0xC50A_7E93_F395_4834_9EF6_7FA9_9DE5_0966);
/// IID_IDirectSoundBuffer8。
pub const IID_IDIRECTSOUNDBUFFER8: [u8; 16] = guid(0x6825_A449_7524_4D82_920F_50E3_6AB3_AB1E);
/// IID_IDirectSoundBuffer。
pub const IID_IDIRECTSOUNDBUFFER: [u8; 16] = guid(0x279A_FA85_4981_11CE_A521_0020_AF0B_E560);
/// IID_IDirectSoundNotify。
pub const IID_IDIRECTSOUNDNOTIFY: [u8; 16] = guid(0xB021_0783_89CD_11D0_AF08_00A0_C925_CD16);
/// HRESULT の E_NOINTERFACE。
pub const E_NOINTERFACE: u32 = 0x8000_4002;

/// 仮想関数の表。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    /// IDirectSound。
    Device7,
    /// IDirectSound8。
    Device8,
    /// IDirectSoundBuffer。
    Buffer,
    /// IDirectSoundBuffer8。
    Buffer8,
    /// 装置の IUnknown。
    DeviceUnknown,
    /// バッファの IUnknown。
    BufferUnknown,
    /// IDirectSoundNotify。
    Notify,
    /// 通知の IUnknown。
    NotifyUnknown,
}

/// IUnknown の方法がホストに頼むこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lifecycle {
    /// 表 `Face` の COM の区画を作り、番地を返す。
    New(Face),
    /// 長さ (バイト) のデータの領域をゲストのメモリに確保し、番地を返す。
    Allocate(u32),
    /// 番地のバッファの出力を今の時刻まで進める。
    Advance(u32),
    /// 番地のバッファの出力を閉じる。
    Close(u32),
    /// 起こす印を立てて、通知のスレッドを終わらせる。
    Signal(ObjectId),
    /// 番地からの、バッファのデータの領域を返す。
    FreePages(u32),
    /// 番地の COM の区画を返す。
    FreeObject(u32),
}

impl Ask for Lifecycle {
    /// `New` と `Allocate` は作った番地、他は 0。
    type Reply = u32;
}

/// 扱わない使い方の失敗。
fn refused(case: DsoundCase) -> Halt {
    Halt::Refused(case.into())
}

/// 版 `version` の装置が `iid` の照会に自身を返すか。
///
/// # 契約
/// - 後: IID_IDirectSound はどちらの版も、IID_IDirectSound8 は 8 の装置だけ (Windows 実機 guest/dsound.golden の qi-ds8、guest/dsound8.golden の qi-ds8-same・qi-ds-same) @test(sake::guests dsound8::the_default_host_matches_windows) @kani(dsound_device_query)
#[must_use]
pub fn device_answers(version: Version, iid: [u8; 16]) -> bool {
    match version {
        Version::Seven => iid == IID_IDIRECTSOUND,
        Version::Eight => iid == IID_IDIRECTSOUND || iid == IID_IDIRECTSOUND8,
    }
}

/// `this` の参照を一つ増やし、増やした後の数を返す。
///
/// # Errors
///
/// DirectSound のオブジェクトでなければ拒み、数があふれれば資源の上限。
///
/// # 契約
/// - 後: 参照は一つ多い @test(prop_references_count_up_and_down)
pub fn retain(objects: &mut BTreeMap<u32, Object>, this: u32) -> Result<u32, Halt> {
    let object = objects.get_mut(&this).ok_or(refused(DsoundCase::NotDirectSoundObject))?;
    object.refs = object.refs.checked_add(1).ok_or(Halt::Exhausted(Resource::Objects))?;
    Ok(object.refs)
}

/// `this` の種類。
///
/// # Errors
///
/// DirectSound のオブジェクトでなければ拒む。
///
/// # 契約
/// - 後: 持つオブジェクトの種類 @test(prop_references_count_up_and_down)
pub fn kind_of(objects: &BTreeMap<u32, Object>, this: u32) -> Result<&Kind, Halt> {
    objects.get(&this).map(|object| &object.kind).ok_or(refused(DsoundCase::NotDirectSoundObject))
}
