//! どのオブジェクトにもある方法: IUnknown と、持ち主の装置の取り出しと、付けるデータ。
//!
//! 実機 (guest/d3d11device.golden・d3d11make.golden・d3d11tags.golden): データはオブジェクトに一つで、どの面から付けても同じ。
//! ゲストのオブジェクトも付けられる: 付けると新しい物の AddRef、置き換えた古い物の Release の順に呼び、取り出すたびに AddRef を呼ぶ。

use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use super::Kind;
use crate::cases::D3d11CoreCase;
use crate::lives::{Id, Objects};

pub(super) mod counting;
mod data;
mod device;
mod owners;
mod buffer;
mod surface;
pub use buffer::GetSwapChainBuffer;
pub use surface::{GetSurfaceResource, Surfaced};
pub use counting::{AddRef, QueryInterface, Querying, Release, Releasing, Released};
pub use data::{GetPrivateData, Owed, SetPrivateData, SetPrivateDataInterface};
pub use device::{GetDevice, GetDevice10, GetImmediateContext, Handed};
pub use owners::{GetClassLinkage, GetOwner, GetParent};
#[cfg(test)]
mod tests;

/// どのオブジェクトにもある方法が見る、オブジェクトの表と、後で手放すものとゲストのメモリ。
pub struct Unknown<'a> {
    /// オブジェクトの表。
    pub objects: &'a mut Objects<Kind>,
    /// 消えたオブジェクトや外したデータの、呼び出しの終わりに Release を呼ぶゲストのオブジェクト。
    pub farewells: &'a mut Vec<u32>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 面 `this` の番号。
fn face_of(objects: &Objects<Kind>, this: u32) -> Result<Id, Halt> {
    objects.id(this).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))
}
