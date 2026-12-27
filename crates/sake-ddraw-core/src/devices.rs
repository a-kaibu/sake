//! Direct3D の装置を作るときと問い合わせるときの判定: 装置の GUID、描く仕組み、装置のインターフェイス。

use sake_num::{Absent, OrAbsent as _};
use sake_num::guid;
use sake_save::Save;

/// 装置の描く仕組み。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Rasterizer {
    /// RGB Emulation (ソフトウェア)。
    #[save(1)]
    Rgb,
    /// MMX Emulation (ソフトウェア)。
    #[save(2)]
    Mmx,
    /// Direct3D HAL。
    #[save(3)]
    Hal,
    /// Direct3D T&L HAL。
    #[save(4)]
    Tnl,
    /// Ramp Emulation (明るさだけで描くソフトウェア。Direct3D 5 まで)。
    #[save(5)]
    Ramp,
}

impl Rasterizer {
    /// ソフトウェアで描くか。
    /// RGB Emulation と MMX Emulation は同じ画素を描く (kikizake の D3D7.TRI.WALK・D3D7.LINE、guest/d3d7mmx.golden)。Ramp の描き方は違う。
    #[must_use]
    pub const fn draws_in_software(self) -> bool {
        match self {
            Self::Rgb | Self::Mmx => true,
            Self::Hal | Self::Tnl | Self::Ramp => false,
        }
    }

    /// 装置が IDirect3D7 の持ち主の DirectDraw のインターフェイスに持つ参照の数。
    ///
    /// # 契約
    /// - 後: ソフトウェアの装置は 6、HAL の装置は 7 @kani(ddraw_device_holds) @test(sake::guests ddshare::the_default_host_matches_windows)
    #[must_use]
    pub const fn holds(self) -> u32 {
        match self {
            Self::Rgb | Self::Mmx | Self::Ramp => 6,
            Self::Hal | Self::Tnl => 7,
        }
    }
}

/// 装置の GUID が指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Named {
    /// 描く仕組み。
    Drawing(Rasterizer),
    /// 参照の装置。
    Reference,
    /// NULL の装置。
    Null,
    /// 知らない GUID。
    Unknown,
}

/// 装置の GUID。
pub const DEVICES: [([u8; 16], Named); 7] = [
    (guid(0xF2086B20_259F_11CF_A31A_00AA00B93356), Named::Drawing(Rasterizer::Ramp)),
    (guid(0xA4665C60_2673_11CF_A31A_00AA00B93356), Named::Drawing(Rasterizer::Rgb)),
    (guid(0x881949A1_D6F3_11D0_89AB_00A0C9054129), Named::Drawing(Rasterizer::Mmx)),
    (guid(0x84E63DE0_46AA_11CF_816F_0000C020156E), Named::Drawing(Rasterizer::Hal)),
    (guid(0xF5049E78_4861_11D2_A407_00A0C90629A8), Named::Drawing(Rasterizer::Tnl)),
    (guid(0x50936643_13E9_11D1_89AA_00A0C9054129), Named::Reference),
    (guid(0x8767DF22_BACC_11D1_8969_00A0C90629A8), Named::Null),
];

impl Named {
    /// GUID の 16 バイトが指すもの。
    #[must_use]
    pub fn of(wanted: &[u8]) -> Self {
        DEVICES.iter().find(|(known, _)| known.as_slice() == wanted).map(|(_, named)| *named).absent(Absent::NotFound, Self::Unknown)
    }
}

/// 装置を作る入口。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    /// IDirect3DDevice (面の QueryInterface) と IDirect3D2。Ramp を作れる。
    Early,
    /// IDirect3D3。
    Third,
    /// IDirect3D7。
    Seventh,
}

/// 装置を作れない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 参照の装置と NULL の装置 (E_NOINTERFACE)。
    NoInterface,
    /// その入口では作れない GUID (E_INVALIDARG)。
    Invalid,
}

/// 入口 `entry` で GUID の指すものが作る描く仕組み。
///
/// T&L HAL は Direct3D 7 だけ、Ramp は Direct3D 5 までで、MMX はどの版でも作れる (guest/d3d6make.golden)。
///
/// # Errors
///
/// 参照の装置と NULL の装置は [`Refusal::NoInterface`]、ほかの作れない GUID は [`Refusal::Invalid`]。
pub const fn rasterizer_of(named: Named, entry: Entry) -> Result<Rasterizer, Refusal> {
    match (named, entry) {
        (Named::Drawing(rasterizer @ (Rasterizer::Rgb | Rasterizer::Mmx | Rasterizer::Hal)), _) => Ok(rasterizer),
        (Named::Drawing(Rasterizer::Tnl), Entry::Seventh) => Ok(Rasterizer::Tnl),
        (Named::Drawing(Rasterizer::Ramp), Entry::Early) => Ok(Rasterizer::Ramp),
        (Named::Reference | Named::Null, _) => Err(Refusal::NoInterface),
        (Named::Drawing(Rasterizer::Tnl | Rasterizer::Ramp) | Named::Unknown, _) => Err(Refusal::Invalid),
    }
}

/// Direct3D 6 までの装置のインターフェイス。並びは古い順。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum DeviceFace {
    /// IUnknown。
    #[save(1)]
    Unknown,
    /// IDirect3DDevice。
    #[save(2)]
    First,
    /// IDirect3DDevice2。
    #[save(3)]
    Second,
    /// IDirect3DDevice3。
    #[save(4)]
    Third,
}

/// 装置のインターフェイスの IID。
pub const FACES: [(DeviceFace, [u8; 16]); 4] = [
    (DeviceFace::Unknown, guid(0x00000000_0000_0000_C000_000000000046)),
    (DeviceFace::First, guid(0x64108800_957D_11D0_89AB_00A0C9054129)),
    (DeviceFace::Second, guid(0x93281501_8CF8_11D0_89AB_00A0C9054129)),
    (DeviceFace::Third, guid(0xB0AB3B60_33D7_11D1_A981_00C04FD7B174)),
];

impl DeviceFace {
    /// 版 `newest` の装置が IID `iid` で渡すインターフェイス。装置の版より新しいものと、装置のインターフェイスでないものは無い。
    #[must_use]
    pub fn of_iid(iid: &[u8; 16], newest: Self) -> Option<Self> {
        FACES.iter().find(|(face, known)| known == iid && *face <= newest).map(|(face, _)| *face)
    }
}

/// 装置を作った版。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Edition {
    /// Direct3D 2 (面の QueryInterface)。参照は、問い合わせた面のインターフェイス `counts` が数える。
    #[save(1)]
    First {
        /// 面のインターフェイス。
        #[save(1)]
        counts: u32,
    },
    /// Direct3D 5 (IDirect3D2::CreateDevice)。
    #[save(2)]
    Second,
    /// Direct3D 6 (IDirect3D3::CreateDevice)。
    #[save(3)]
    Third,
}

impl Edition {
    /// 作ったときに渡すインターフェイス。
    #[must_use]
    pub const fn face(self) -> DeviceFace {
        match self {
            Self::First { .. } => DeviceFace::First,
            Self::Second => DeviceFace::Second,
            Self::Third => DeviceFace::Third,
        }
    }

    /// 装置を作る入口。
    #[must_use]
    pub const fn entry(self) -> Entry {
        match self {
            Self::First { .. } | Self::Second => Entry::Early,
            Self::Third => Entry::Third,
        }
    }
}

#[cfg(test)]
mod tests;
