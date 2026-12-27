//! IDirect3D とテクスチャの版。

use super::*;

/// DirectDraw を作った関数。実機は、どちらで作ったかで Direct3D のインターフェイスと面のテクスチャのインターフェイスが違う
/// (guest/ddshare.golden・guest/ddfaces.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum Maker {
    /// DirectDrawCreate。Direct3D は IDirect3D・2・3 で、IDirect3D7 は無い。
    Old,
    /// DirectDrawCreateEx。Direct3D は IDirect3D7 だけ。
    Ex,
}

impl Maker {
    /// 知らない IID の問い合わせの答え。
    ///
    /// # 契約
    /// - 後: DirectDrawCreate で作った面は E_INVALIDARG、DirectDrawCreateEx で作った面は E_NOINTERFACE @test(sake::guests ddfaces::the_default_host_matches_windows)
    pub(in crate::ddraw) const fn no_surface_interface(self) -> u32 {
        match self {
            Self::Old => 0x8007_0057,
            Self::Ex => 0x8000_4002,
        }
    }
}

/// IDirect3D の版。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum Direct3dVersion {
    /// IDirect3D。
    First,
    /// IDirect3D2。
    Second,
    /// IDirect3D3。
    Third,
    /// IDirect3D7。
    Seventh,
}

/// IDirect3D の版の IID と、それを渡す DirectDraw の作り方。
pub(in crate::ddraw) const DIRECT3DS: [((Maker, Direct3dVersion), [u8; 16]); 4] = [
    ((Maker::Old, Direct3dVersion::First), guid(0x3BBA0080_2421_11CF_A31A_00AA00B93356)),
    ((Maker::Old, Direct3dVersion::Second), guid(0x6AAE1EC1_662A_11D0_889D_00AA00BBB76A)),
    ((Maker::Old, Direct3dVersion::Third), guid(0xBB223240_E72B_11D0_A9B4_00AA00C0993E)),
    ((Maker::Ex, Direct3dVersion::Seventh), guid(0xF5049E77_4861_11D2_A407_00A0C90629A8)),
];

impl Direct3dVersion {
    /// `maker` で作った DirectDraw が、IID `iid` で渡す版。
    ///
    /// # 契約
    /// - 拒む: ほかの IID か、`maker` で作った DirectDraw の渡さない版は `None`
    /// - 後: DirectDrawCreate の DirectDraw なら 1・2・3、DirectDrawCreateEx の DirectDraw なら 7 だけ @test(sake::guests ddshare::the_default_host_matches_windows)
    pub(in crate::ddraw) fn of_iid(iid: &[u8; 16], maker: Maker) -> Option<Self> {
        named(&DIRECT3DS, iid).and_then(|(by, version)| (by == maker).then_some(version))
    }

    /// 仮想関数の表。
    pub(in crate::ddraw) const fn interface(self) -> &'static Interface {
        match self {
            Self::First => &IDIRECT3D,
            Self::Second => &IDIRECT3D2,
            Self::Third => &IDIRECT3D3,
            Self::Seventh => &IDIRECT3D7,
        }
    }
}

/// 面から得る Direct3D のテクスチャの版。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum TextureVersion {
    /// IDirect3DTexture。
    First,
    /// IDirect3DTexture2。
    Second,
}

/// IDirect3DTexture の版の IID と、それを渡す面の DirectDraw の作り方。
pub(in crate::ddraw) const TEXTURES: [((Maker, TextureVersion), [u8; 16]); 2] = [
    ((Maker::Old, TextureVersion::First), guid(0x2CDCD9E0_25A0_11CF_A31A_00AA00B93356)),
    ((Maker::Old, TextureVersion::Second), guid(0x93281502_8CF8_11D0_89AB_00A0C9054129)),
];

impl TextureVersion {
    /// `maker` で作った DirectDraw の面が、IID `iid` で渡す版。
    ///
    /// # 契約
    /// - 拒む: ほかの IID か、DirectDrawCreateEx で作った DirectDraw の面は `None`
    /// - 後: DirectDrawCreate の DirectDraw の面なら 1 と 2 @test(sake::guests ddfaces::the_default_host_matches_windows)
    pub(in crate::ddraw) fn of_iid(iid: &[u8; 16], maker: Maker) -> Option<Self> {
        named(&TEXTURES, iid).and_then(|(by, version)| (by == maker).then_some(version))
    }

    /// 仮想関数の表。
    pub(in crate::ddraw) const fn interface(self) -> &'static Interface {
        match self {
            Self::First => &IDIRECT3DTEXTURE,
            Self::Second => &IDIRECT3DTEXTURE2,
        }
    }
}
