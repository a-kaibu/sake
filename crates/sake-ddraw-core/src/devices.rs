//! Direct3D の装置を作るときと問い合わせるときの判定: 装置の GUID、描く仕組み、装置のインターフェイス。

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
    ///
    /// 篩型で絞らない: 列挙子を見るだけ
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

/// GUID の 16 バイト。
const fn guid(first: u32, second: u16, third: u16, rest: [u8; 8]) -> [u8; 16] {
    let [a, b, c, d] = first.to_le_bytes();
    let [e, f] = second.to_le_bytes();
    let [g, h] = third.to_le_bytes();
    let [i, j, k, l, m, n, o, p] = rest;
    [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p]
}

/// 装置の GUID。
pub const DEVICES: [([u8; 16], Named); 7] = [
    (guid(0xf208_6b20, 0x259f, 0x11cf, [0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56]), Named::Drawing(Rasterizer::Ramp)),
    (guid(0xa466_5c60, 0x2673, 0x11cf, [0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56]), Named::Drawing(Rasterizer::Rgb)),
    (guid(0x8819_49a1, 0xd6f3, 0x11d0, [0x89, 0xab, 0x00, 0xa0, 0xc9, 0x05, 0x41, 0x29]), Named::Drawing(Rasterizer::Mmx)),
    (guid(0x84e6_3de0, 0x46aa, 0x11cf, [0x81, 0x6f, 0x00, 0x00, 0xc0, 0x20, 0x15, 0x6e]), Named::Drawing(Rasterizer::Hal)),
    (guid(0xf504_9e78, 0x4861, 0x11d2, [0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8]), Named::Drawing(Rasterizer::Tnl)),
    (guid(0x5093_6643, 0x13e9, 0x11d1, [0x89, 0xaa, 0x00, 0xa0, 0xc9, 0x05, 0x41, 0x29]), Named::Reference),
    (guid(0x8767_df22, 0xbacc, 0x11d1, [0x89, 0x69, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8]), Named::Null),
];

impl Named {
    /// GUID の 16 バイトが指すもの。
    #[must_use]
    pub fn of(wanted: &[u8]) -> Self {
        DEVICES.iter().find(|(known, _)| known.as_slice() == wanted).map_or(Self::Unknown, |(_, named)| *named)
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
    (DeviceFace::Unknown, guid(0, 0, 0, [0xc0, 0, 0, 0, 0, 0, 0, 0x46])),
    (DeviceFace::First, guid(0x6410_8800, 0x957d, 0x11d0, [0x89, 0xab, 0x00, 0xa0, 0xc9, 0x05, 0x41, 0x29])),
    (DeviceFace::Second, guid(0x9328_1501, 0x8cf8, 0x11d0, [0x89, 0xab, 0x00, 0xa0, 0xc9, 0x05, 0x41, 0x29])),
    (DeviceFace::Third, guid(0xb0ab_3b60, 0x33d7, 0x11d1, [0xa9, 0x81, 0x00, 0xc0, 0x4f, 0xd7, 0xb1, 0x74])),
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
