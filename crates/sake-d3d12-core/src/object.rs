//! 入口が返す COM のオブジェクトの表。
//!
//! 一つのオブジェクトの全てのポインタは参照の数を共にする。装置はアダプターごとに一つで、生きている間はそれを返す。

use core::num::NonZeroU32;

use sake_core::end::Broken;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::adapters::DisplayAdapter;
use sake_winapi::step::Halt;

use crate::cases::D3d12Case;
use crate::root::Version;

mod kind;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

pub use kind::{Edition, Face, Kind, Plain, Pointer};
pub(crate) use kind::{class_kind, debug_kind};

/// 一つのオブジェクトが持つポインタの数の上限。
pub const FACES: usize = 3;

/// 読み手の持つ記述。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Described {
    /// 塊の版。
    pub own: Version,
    /// 記述を置いたヒープのブロック。
    pub block: u32,
    /// 版 1.0・1.1・1.2 の D3D12_VERSIONED_ROOT_SIGNATURE_DESC の番地。
    pub at: [u32; 3],
}

impl Described {
    /// 版 `version` の記述の番地。
    ///
    /// # 契約
    /// - 後: その版の D3D12_VERSIONED_ROOT_SIGNATURE_DESC の番地 @test(sake::guests d3d12back::the_default_host_matches_windows) @kani(d3d12_places_follow_the_version)
    #[must_use]
    pub const fn place(&self, version: Version) -> u32 {
        let [first, second, third] = self.at;
        match version {
            Version::V10 => first,
            Version::V11 => second,
            Version::V12 => third,
        }
    }
}

/// 装置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Device {
    /// 装置を作ったアダプター。
    pub adapter: DisplayAdapter,
    /// 実験の機能の切り替えで外れたか。
    pub removed: bool,
}

/// オブジェクトの中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Body {
    /// 自分の状態を持たないもの。
    Plain(Plain),
    /// 装置。
    Device(Device),
    /// 根の署名の読み手。
    Reader(Edition, Described),
}

impl Body {
    /// 種類。
    #[must_use]
    pub const fn kind(self) -> Kind {
        match self {
            Self::Plain(plain) => Kind::Plain(plain),
            Self::Device(_) => Kind::Device,
            Self::Reader(edition, _) => Kind::Reader(edition),
        }
    }
}

/// 生きているオブジェクト。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Object {
    /// 参照の数。
    refs: NonZeroU32,
    /// ポインタの番地 ([`Kind::faces`] の順、無い所は 0)。
    faces: [u32; FACES],
    /// 中身。
    body: Body,
}

impl Object {
    /// 中身。
    #[must_use]
    pub const fn body(&self) -> Body {
        self.body
    }

    /// 参照を一つ増やした後の数。
    ///
    /// # Errors
    /// 数があふれる。
    pub fn retain(&mut self) -> Result<u32, Halt> {
        self.refs = self.refs.checked_add(1).ok_or(Halt::Exhausted(kome::Resource::Objects))?;
        Ok(self.refs.get())
    }

    /// `iid` を答えるポインタ。
    #[must_use]
    pub fn answering(&self, iid: &[u8; 16]) -> Option<u32> {
        self.body.kind().answering(iid).and_then(|face| self.faces.get(face).copied())
    }
}

/// 消えたオブジェクトの、返すもの。
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Remains {
    /// 空ける区画 (無い所は 0)。
    pub faces: [u32; FACES],
    /// 空けるヒープのブロック。
    pub block: Option<u32>,
}

/// 参照を一つ減らした結果。
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Released {
    /// 残りの数。
    Left(u32),
    /// 消えた。
    Gone {
        /// 返すもの。
        remains: Remains,
        /// 生きている最後の装置だったか。
        last_device: bool,
    },
}

/// d3d12.dll の状態。
#[derive(Debug, Default, Save)]
pub struct Runtime {
    /// 生きているオブジェクト (始めのポインタの番地から)。
    objects: BTreeMap<u32, Object>,
    /// ポインタの番地から、そのオブジェクトの始めのポインタの番地。
    faces: BTreeMap<u32, u32>,
    /// D3D12CreateDevice を呼んだことがあるか。
    visited: bool,
    /// 実験の機能 D3D12TiledResourceTier4 を入れてあるか。
    tiled: bool,
}

/// 生きているオブジェクトのポインタでない。
fn foreign() -> Halt {
    Halt::Refused(D3d12Case::NotDirect3dObject.into())
}

impl Runtime {
    /// 作ったポインタ `faces` を持つ、参照 1 のオブジェクトを覚える。
    ///
    /// # Errors
    /// 始めのポインタが無い。
    pub fn adopt(&mut self, faces: [u32; FACES], body: Body) -> Result<&mut Object, Halt> {
        let [first, ..] = faces;
        for at in faces.into_iter().filter(|at| *at != 0) {
            self.faces.insert(at, first);
        }
        self.objects.insert(first, Object { refs: NonZeroU32::MIN, faces, body });
        self.object(first)
    }

    /// `this` を持つオブジェクト。
    ///
    /// # Errors
    /// 生きているオブジェクトのポインタでない。
    pub fn object(&mut self, this: u32) -> Result<&mut Object, Halt> {
        let first = self.faces.get(&this).ok_or_else(foreign)?;
        self.objects.get_mut(first).ok_or(Halt::Broken(Broken::State("Direct3D 12 のポインタの指すオブジェクトが無い")))
    }

    /// `this` を持つ装置。
    ///
    /// # Errors
    /// 生きている装置のポインタでない。
    pub fn as_device(&mut self, this: u32) -> Result<Device, Halt> {
        match self.object(this)?.body {
            Body::Device(device) => Ok(device),
            Body::Plain(_) | Body::Reader(..) => Err(foreign()),
        }
    }

    /// `this` を持つ読み手の記述。
    ///
    /// # Errors
    /// 生きている読み手のポインタでない。
    pub fn as_reader(&mut self, this: u32) -> Result<Described, Halt> {
        match self.object(this)?.body {
            Body::Reader(_, described) => Ok(described),
            Body::Plain(_) | Body::Device(_) => Err(foreign()),
        }
    }

    /// `this` を持つオブジェクトの参照を一つ減らし、0 になれば表から消す。
    ///
    /// # Errors
    /// 生きているオブジェクトのポインタでない。
    pub fn release(&mut self, this: u32) -> Result<Released, Halt> {
        let object = self.object(this)?;
        if let Some(left) = object.refs.get().checked_sub(1).and_then(NonZeroU32::new) {
            object.refs = left;
            return Ok(Released::Left(left.get()));
        }
        let Object { faces, body, .. } = *object;
        let [first, ..] = faces;
        self.objects.remove(&first);
        for at in faces {
            self.faces.remove(&at);
        }
        let (block, device) = match body {
            Body::Plain(_) => (None, false),
            Body::Device(_) => (None, true),
            Body::Reader(_, described) => (Some(described.block), false),
        };
        Ok(Released::Gone { remains: Remains { faces, block }, last_device: device && !self.has_device() })
    }

    /// 生きている装置があるか。
    #[must_use]
    pub fn has_device(&self) -> bool {
        self.objects.values().any(|object| matches!(object.body, Body::Device(_)))
    }

    /// アダプター `adapter` の生きている装置。
    #[must_use]
    pub fn device_on(&mut self, adapter: DisplayAdapter) -> Option<(&mut Object, Device)> {
        for object in self.objects.values_mut() {
            if let Body::Device(device) = object.body
                && device.adapter == adapter
            {
                return Some((object, device));
            }
        }
        None
    }

    /// 実験の機能を入れてあるかを `tiled` にする。
    ///
    /// # 契約
    /// - 後: 変わったなら生きている装置は全て外れる。同じなら何も変えない @test(sake::guests d3d12rest::the_default_host_matches_windows)
    pub fn switch(&mut self, tiled: bool) {
        if core::mem::replace(&mut self.tiled, tiled) == tiled {
            return;
        }
        for object in self.objects.values_mut() {
            if let Body::Device(device) = object.body {
                object.body = Body::Device(Device { removed: true, ..device });
            }
        }
    }

    /// D3D12CreateDevice を呼んだと覚え、前にも呼んでいたかを返す。
    pub const fn visit(&mut self) -> bool {
        core::mem::replace(&mut self.visited, true)
    }
}
