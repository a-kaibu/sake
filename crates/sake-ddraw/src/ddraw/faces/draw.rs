//! IDirectDraw の版。

use super::*;

/// DirectDraw のインターフェイスの版。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub(crate) enum DrawVersion {
    /// IDirectDraw。
    First,
    /// IDirectDraw2。
    Second,
    /// IDirectDraw4。
    Fourth,
    /// IDirectDraw7。
    Seventh,
}

/// DirectDraw のインターフェイスの IID。IUnknown は IDirectDraw。
pub(in crate::ddraw) const DRAWS: [(DrawVersion, [u8; 16]); 5] = [
    (DrawVersion::First, IID_IUNKNOWN),
    (DrawVersion::First, guid(0x6C14DB80_A733_11CE_A521_0020AF0BE560)),
    (DrawVersion::Second, guid(0xB3A6F3E0_2B43_11CF_A2DE_00AA00B93356)),
    (DrawVersion::Fourth, guid(0x9C59509A_39BD_11D1_8C4A_00C04FD930C5)),
    (DrawVersion::Seventh, guid(0x15E65EC0_3B9C_11D2_B92F_00609797EA5B)),
];

impl DrawVersion {
    /// 問い合わせの IID の版。
    ///
    /// # 契約
    /// - 拒む: DirectDraw のインターフェイスでなければ `None`
    /// - 後: IID の版。IUnknown は IDirectDraw @test(sake::guests ddfaces::the_default_host_matches_windows)
    pub(in crate::ddraw) fn of_iid(iid: &[u8; 16]) -> Option<Self> {
        named(&DRAWS, iid)
    }

    /// 仮想関数の表。
    ///
    /// # 契約
    /// - 後: その版の表 @test(sake::guests ddfaces::the_default_host_matches_windows)
    pub(in crate::ddraw) const fn interface(self) -> &'static Interface {
        match self {
            Self::First => &IDIRECTDRAW,
            Self::Second => &IDIRECTDRAW2,
            Self::Fourth => &IDIRECTDRAW4,
            Self::Seventh => &IDIRECTDRAW7,
        }
    }

    /// この版が作り、列挙で渡す面の版。
    ///
    /// # 契約
    /// - 後: IDirectDraw4 と 7 は同じ番号の版、前は IDirectDrawSurface @kani(ddraw_faces_join) @test(sake::guests ddfaces::the_default_host_matches_windows)
    pub(in crate::ddraw) const fn surface(self) -> SurfaceVersion {
        match self {
            Self::First | Self::Second => SurfaceVersion::First,
            Self::Fourth => SurfaceVersion::Fourth,
            Self::Seventh => SurfaceVersion::Seventh,
        }
    }

    /// GetSurfaceFromDC の渡す面の版。
    ///
    /// # 契約
    /// - 後: IDirectDraw7 は IDirectDrawSurface7、IDirectDraw4 は (記述の版と違って) IDirectDrawSurface @test(sake::guests ddfaces::the_default_host_matches_windows)
    pub(in crate::ddraw) const fn of_dc_surface(self) -> SurfaceVersion {
        match self {
            Self::First | Self::Second | Self::Fourth => SurfaceVersion::First,
            Self::Seventh => SurfaceVersion::Seventh,
        }
    }

    /// 作ったオブジェクトが、作ったインターフェイスの参照を持つか。
    ///
    /// # 契約
    /// - 後: IDirectDraw4 からは真。前は偽で、DirectDraw が消えるとオブジェクトも消える @test(sake::guests ddrefs::the_default_host_matches_windows)
    pub(in crate::ddraw) const fn held(self) -> bool {
        match self {
            Self::First | Self::Second => false,
            Self::Fourth | Self::Seventh => true,
        }
    }
}
