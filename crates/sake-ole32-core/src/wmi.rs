//! WMI: 場所を探す物 (IWbemLocator)・名前の空間への接続 (IWbemServices)・クラスのインスタンスの列挙 (IEnumWbemClassObject)・
//! インスタンス (IWbemClassObject) の状態と方法。答える機械の姿は [`machine`]。仮想関数の表は `sake-ole32`。
//!
//! 全て Windows 実機 (guest/wmi.golden) で測った。
//! - 接続と列挙は WMI のサービスの代理で、参照の数え方と主な面の答えは他と同じだが、IUnknown は別のポインタになる。
//! - 場所を探す物を作るごと、つなぐごと、列挙するごとに新しいオブジェクトになる。
//! - 列挙の Next は、プロセスで最初に渡したインスタンスのときだけ最後のエラーを ERROR_SXS_KEY_NOT_FOUND にする (二つ目からは
//!   変えない)。終わりは WBEM_S_FALSE で、渡した数に 0 を書き、インスタンスの出力先には書かない。

use core::num::NonZeroU32;

use sake_num::guid;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::step::Halt;

use crate::cases::Ole32Case;
use crate::guid::Clsid;
use crate::refs::{Released, added, released};

pub mod calls;
mod machine;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// IID_IUnknown。
const IID_UNKNOWN: Clsid = guid(0x00000000_0000_0000_C000_000000000046);
/// IID_IWbemLocator。
const IID_LOCATOR: Clsid = guid(0xDC12A687_737F_11CF_884D_00AA004B2E24);
/// IID_IWbemServices。
const IID_SERVICES: Clsid = guid(0x9556DC99_828C_11CF_A37E_00AA003240C7);
/// IID_IEnumWbemClassObject。
const IID_ROWS: Clsid = guid(0x027947E1_D731_11CE_A357_000000000001);
/// IID_IWbemClassObject。
const IID_ROW: Clsid = guid(0xDC12A681_737F_11CF_884D_00AA004B2E24);

/// WMI のオブジェクト。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Thing {
    /// 場所を探す物。
    Locator,
    /// root\cimv2 への接続。
    Services,
    /// クラスのインスタンスの列挙。
    Rows {
        /// クラス。
        class: Class,
        /// 一つだけのインスタンスを渡したか。
        passed: bool,
    },
    /// インスタンス。
    Row(Class),
}

/// インスタンスを一つ持つクラス。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Class {
    /// Win32_VideoController。
    VideoController,
    /// Win32_BaseBoard。
    BaseBoard,
    /// Win32_BIOS。
    Bios,
    /// Win32_OperatingSystem。
    OperatingSystem,
    /// Win32_ComputerSystem。
    ComputerSystem,
}

/// 尋ねた IID へのオブジェクトの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Face {
    /// 自分のポインタ。
    Itself,
    /// 答えない。
    Refused,
    /// 測っていない IID か、代理の IUnknown (別のポインタ)。
    Unmeasured,
}

/// 主なインターフェイスの IID。
///
/// # 契約
/// - 後: 種類の IID @kani(ole32_wmi_faces)
const fn own(thing: Thing) -> Clsid {
    match thing {
        Thing::Locator => IID_LOCATOR,
        Thing::Services => IID_SERVICES,
        Thing::Rows { .. } => IID_ROWS,
        Thing::Row(_) => IID_ROW,
    }
}

/// `iid` への答え。
///
/// # 契約
/// - 拒む: WMI の四つと IUnknown の他の IID、代理 (接続と列挙) の IUnknown は `Unmeasured`
/// - 後: 自分の IID と、代理でない物の IUnknown は `Itself`。WMI の他の三つは `Refused` @test(sake::guests wmi::the_default_host_matches_windows) @kani(ole32_wmi_faces)
fn face(thing: Thing, iid: Clsid) -> Face {
    if iid == own(thing) {
        return Face::Itself;
    }
    match (thing, iid) {
        (Thing::Locator | Thing::Row(_), IID_UNKNOWN) => Face::Itself,
        (_, IID_LOCATOR | IID_SERVICES | IID_ROWS | IID_ROW) => Face::Refused,
        _ => Face::Unmeasured,
    }
}

/// CoCreateInstance が場所を探す物に `iid` を尋ねたとき、作るか。
///
/// # 契約
/// - 拒む: 測っていない IID は `WmiInterface`
/// - 後: 場所を探す物の IID と IUnknown は真、WMI の他の三つは偽 @test(only_the_locator_is_made)
///
/// # Errors
///
/// 上の拒むもの。
pub fn wanted(iid: Clsid) -> Result<bool, Ole32Case> {
    match face(Thing::Locator, iid) {
        Face::Itself => Ok(true),
        Face::Refused => Ok(false),
        Face::Unmeasured => Err(Ole32Case::WmiInterface),
    }
}

/// WMI のオブジェクトの全て。
#[derive(Debug, Default, Save)]
pub struct Wmi {
    /// 区画の番地から、参照の数とオブジェクトへ。
    things: BTreeMap<u32, (NonZeroU32, Thing)>,
    /// インスタンスを渡したことがあるか。
    passed_any: bool,
}

impl Wmi {
    /// 参照の残るオブジェクトが無いか。
    ///
    /// # 契約
    /// - 後: 全てのオブジェクトを放してあれば真 @test(sake::guests wmimods::the_default_host_matches_windows) @test(a_thing_lives_until_its_last_release)
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.things.is_empty()
    }

    /// 区画 `this` に作った `thing` を、参照 1 で覚える。
    ///
    /// # 契約
    /// - 後: `this` は `thing` @test(a_thing_lives_until_its_last_release)
    pub fn insert(&mut self, this: u32, thing: Thing) {
        self.things.insert(this, (NonZeroU32::MIN, thing));
    }

    /// `this` の WMI のオブジェクト。
    ///
    /// # 契約
    /// - 拒む: WMI のオブジェクトでないポインタは `WmiNotObject`
    /// - 後: その種類と状態 @test(a_thing_lives_until_its_last_release)
    ///
    /// # Errors
    ///
    /// 上の拒むもの。
    pub fn thing(&self, this: u32) -> Result<Thing, Ole32Case> {
        self.things.get(&this).map(|(_, thing)| *thing).ok_or(Ole32Case::WmiNotObject)
    }

    /// 参照を一つ増やし、増やした後の数。
    fn retain(&mut self, this: u32) -> Result<u32, Halt> {
        let (refs, _) = self.things.get_mut(&this).ok_or(Halt::Refused(Ole32Case::WmiNotObject.into()))?;
        *refs = added(refs.get()).and_then(NonZeroU32::new).ok_or(Halt::Exhausted(kome::Resource::Objects))?;
        Ok(refs.get())
    }

    /// 参照を一つ減らした残り。最後の参照なら忘れて `None`。
    fn drop_one(&mut self, this: u32) -> Result<Option<NonZeroU32>, Ole32Case> {
        let (refs, _) = self.things.get_mut(&this).ok_or(Ole32Case::WmiNotObject)?;
        Ok(match released(refs.get()) {
            Some(Released::Left(left)) => {
                *refs = left;
                Some(left)
            }
            Some(Released::Last) | None => {
                self.things.remove(&this);
                None
            }
        })
    }

    /// 列挙 `this` のクラスのインスタンスを渡したことにする。プロセスで初めて渡すなら真。
    fn pass(&mut self, this: u32, class: Class) -> bool {
        if let Some((_, thing)) = self.things.get_mut(&this) {
            *thing = Thing::Rows { class, passed: true };
        }
        !core::mem::replace(&mut self.passed_any, true)
    }
}
