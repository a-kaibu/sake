//! 一つのオブジェクトが持つ、版ごとのインターフェイス。
//!
//! 実機の DirectDraw と面は、版ごとに別の番地のインターフェイスを持ち、参照を別々に数える。どの版の参照も尽きたときに本体が消える。
//! 番地は、その版の参照が尽きても本体がある間は変わらない (guest/ddfaces.golden)。sake は、作ったときの版の番地に本体の状態を置き、
//! ほかの版は本体を指す [`super::Kind::DrawFace`]・[`super::Kind::SurfaceFace`] にする。

use super::query::DescForm;
use super::vtables::{IDIRECTDRAW, IDIRECTDRAW2, IDIRECTDRAW4, IDIRECTDRAW7, IDIRECTDRAWSURFACE1, IDIRECTDRAWSURFACE2, IDIRECTDRAWSURFACE3, IDIRECTDRAWSURFACE4, IDIRECTDRAWSURFACE7};
use crate::win::ole32::com::{IID_IUNKNOWN, Interface, guid};

/// 面のインターフェイスの版。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum SurfaceVersion {
    /// IDirectDrawSurface。
    First,
    /// IDirectDrawSurface2。
    Second,
    /// IDirectDrawSurface3。
    Third,
    /// IDirectDrawSurface4。
    Fourth,
    /// IDirectDrawSurface7。
    Seventh,
}

impl SurfaceVersion {
    /// 問い合わせの IID の版。
    ///
    /// # 契約
    /// - 拒む: 面のインターフェイスでなければ `None`
    /// - 後: IID の版。IUnknown は IDirectDrawSurface @test(sake::guests ddfaces::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: IID はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&[u8; 16]) -> Option<SurfaceVersion>)]
    pub(super) fn of_iid(iid: &[u8; 16]) -> Option<Self> {
        const FIRST: [u8; 16] = guid(0x6C14_DB81, 0xA733, 0x11CE, [0xA5, 0x21, 0x00, 0x20, 0xAF, 0x0B, 0xE5, 0x60]);
        const SECOND: [u8; 16] = guid(0x5780_5885, 0x6EEC, 0x11CF, [0x94, 0x41, 0xA8, 0x23, 0x03, 0xC1, 0x0E, 0x27]);
        const THIRD: [u8; 16] = guid(0xDA04_4E00, 0x69B2, 0x11D0, [0xA1, 0xD5, 0x00, 0xAA, 0x00, 0xB8, 0xDF, 0xBB]);
        const FOURTH: [u8; 16] = guid(0x0B2B_8630, 0xAD35, 0x11D0, [0x8E, 0xA6, 0x00, 0x60, 0x97, 0x97, 0xEA, 0x5B]);
        const SEVENTH: [u8; 16] = guid(0x0667_5A80, 0x3B9B, 0x11D2, [0xB9, 0x2F, 0x00, 0x60, 0x97, 0x97, 0xEA, 0x5B]);
        match *iid {
            IID_IUNKNOWN | FIRST => Some(Self::First),
            SECOND => Some(Self::Second),
            THIRD => Some(Self::Third),
            FOURTH => Some(Self::Fourth),
            SEVENTH => Some(Self::Seventh),
            _ => None,
        }
    }

    /// 仮想関数の表。
    ///
    /// # 契約
    /// - 後: その版の表 @test(sake::guests ddfaces::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙子を見るだけ
    #[flux_rs::spec(fn(Self) -> &Interface)]
    pub(super) const fn interface(self) -> &'static Interface {
        match self {
            Self::First => &IDIRECTDRAWSURFACE1,
            Self::Second => &IDIRECTDRAWSURFACE2,
            Self::Third => &IDIRECTDRAWSURFACE3,
            Self::Fourth => &IDIRECTDRAWSURFACE4,
            Self::Seventh => &IDIRECTDRAWSURFACE7,
        }
    }

    /// 面の記述の形。
    ///
    /// # 契約
    /// - 後: IDirectDrawSurface4 からは DDSURFACEDESC2、前は DDSURFACEDESC @kani(ddraw_versions_agree_on_their_records)
    ///
    /// 篩型で絞らない: 列挙子を見るだけ
    #[flux_rs::spec(fn(Self) -> DescForm)]
    pub(super) const fn form(self) -> DescForm {
        match self {
            Self::First | Self::Second | Self::Third => DescForm::First,
            Self::Fourth | Self::Seventh => DescForm::Second,
        }
    }

    /// GetCaps の書く 32 ビットの語の数。
    ///
    /// # 契約
    /// - 後: DDSCAPS2 の版は 4、DDSCAPS の版は 1 @kani(ddraw_versions_agree_on_their_records) @test(sake::guests ddfaces::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙子を見るだけ
    #[flux_rs::spec(fn(Self) -> usize)]
    pub(super) const fn caps_words(self) -> usize {
        match self.form() {
            DescForm::First => 1,
            DescForm::Second => 4,
        }
    }

    /// 付けた面と連鎖の面を渡すときの版。
    ///
    /// # 契約
    /// - 後: IDirectDrawSurface4 と 7 は同じ版、前は IDirectDrawSurface @kani(ddraw_versions_agree_on_their_records) @test(sake::guests ddrefs::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙子を見るだけ
    #[flux_rs::spec(fn(Self) -> Self)]
    pub(super) const fn attached(self) -> Self {
        match self {
            Self::First | Self::Second | Self::Third => Self::First,
            Self::Fourth => Self::Fourth,
            Self::Seventh => Self::Seventh,
        }
    }
}

/// DirectDraw のインターフェイスの版。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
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

impl DrawVersion {
    /// 問い合わせの IID の版。
    ///
    /// # 契約
    /// - 拒む: DirectDraw のインターフェイスでなければ `None`
    /// - 後: IID の版。IUnknown は IDirectDraw @test(sake::guests ddfaces::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: IID はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&[u8; 16]) -> Option<DrawVersion>)]
    pub(super) fn of_iid(iid: &[u8; 16]) -> Option<Self> {
        const FIRST: [u8; 16] = guid(0x6C14_DB80, 0xA733, 0x11CE, [0xA5, 0x21, 0x00, 0x20, 0xAF, 0x0B, 0xE5, 0x60]);
        const SECOND: [u8; 16] = guid(0xB3A6_F3E0, 0x2B43, 0x11CF, [0xA2, 0xDE, 0x00, 0xAA, 0x00, 0xB9, 0x33, 0x56]);
        const FOURTH: [u8; 16] = guid(0x9C59_509A, 0x39BD, 0x11D1, [0x8C, 0x4A, 0x00, 0xC0, 0x4F, 0xD9, 0x30, 0xC5]);
        const SEVENTH: [u8; 16] = guid(0x15E6_5EC0, 0x3B9C, 0x11D2, [0xB9, 0x2F, 0x00, 0x60, 0x97, 0x97, 0xEA, 0x5B]);
        match *iid {
            IID_IUNKNOWN | FIRST => Some(Self::First),
            SECOND => Some(Self::Second),
            FOURTH => Some(Self::Fourth),
            SEVENTH => Some(Self::Seventh),
            _ => None,
        }
    }

    /// 仮想関数の表。
    ///
    /// # 契約
    /// - 後: その版の表 @test(sake::guests ddfaces::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙子を見るだけ
    #[flux_rs::spec(fn(Self) -> &Interface)]
    pub(super) const fn interface(self) -> &'static Interface {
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
    /// - 後: IDirectDraw4 と 7 は同じ番号の版、前は IDirectDrawSurface @kani(ddraw_versions_agree_on_their_records) @test(sake::guests ddfaces::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙子を見るだけ
    #[flux_rs::spec(fn(Self) -> SurfaceVersion)]
    pub(super) const fn surface(self) -> SurfaceVersion {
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
    ///
    /// 篩型で絞らない: 列挙子を見るだけ
    #[flux_rs::spec(fn(Self) -> SurfaceVersion)]
    pub(super) const fn from_dc(self) -> SurfaceVersion {
        match self {
            Self::First | Self::Second | Self::Fourth => SurfaceVersion::First,
            Self::Seventh => SurfaceVersion::Seventh,
        }
    }

    /// 作ったオブジェクトが、作ったインターフェイスの参照を持つか。
    ///
    /// # 契約
    /// - 後: IDirectDraw4 からは真。前は偽で、DirectDraw が消えるとオブジェクトも消える @test(sake::guests ddrefs::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙子を見るだけ
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn held(self) -> bool {
        match self {
            Self::First | Self::Second => false,
            Self::Fourth | Self::Seventh => true,
        }
    }
}

/// DirectDraw を作った関数。実機は、どちらで作ったかで Direct3D のインターフェイスと面のテクスチャのインターフェイスが違う
/// (guest/ddhold.golden・guest/ddfaces.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    ///
    /// 篩型で絞らない: 列挙子を見るだけ
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(super) const fn no_surface_interface(self) -> u32 {
        match self {
            Self::Old => 0x8007_0057,
            Self::Ex => 0x8000_4002,
        }
    }
}

/// 一つの本体の、版ごとのインターフェイスの番地。作った版は本体の番地そのもの。
#[derive(Clone, Debug)]
pub(crate) struct Faces<V> {
    made: V,
    others: Vec<(V, u32)>,
}

impl<V: Copy + PartialEq> Faces<V> {
    /// 作ったばかりの本体。
    ///
    /// # 契約
    /// - 後: `made` の版だけを持つ @test(sake::guests ddfaces::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 版はどの値でも (置くだけ)
    #[flux_rs::spec(fn(V) -> Faces<V>)]
    pub(super) const fn new(made: V) -> Self {
        Self { made, others: Vec::new() }
    }

    /// 作った版。
    ///
    /// # 契約
    /// - 後: 本体の番地の版
    #[flux_rs::spec(fn(&Self) -> V)]
    pub(super) const fn made(&self) -> V {
        self.made
    }

    /// 本体 `core` の `version` のインターフェイスの番地。
    ///
    /// # 契約
    /// - 拒む: まだ渡していない版なら `None`
    /// - 後: 作った版なら `core`、ほかは [`Faces::add`] した番地 @test(sake::guests ddfaces::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (返すだけ)
    #[flux_rs::spec(fn(&Self, u32, V) -> Option<u32>)]
    pub(super) fn find(&self, core: u32, version: V) -> Option<u32> {
        if version == self.made {
            return Some(core);
        }
        self.others.iter().find(|(known, _)| *known == version).map(|(_, at)| *at)
    }

    /// 作った版でないインターフェイスの番地を覚える。
    ///
    /// # 契約
    /// - 前: `version` はまだ持っていない版 @caller
    /// - 後: [`Faces::find`] が `at` を返す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地はどの値でも (置くだけ)
    #[flux_rs::spec(fn(&mut Self, V, u32))]
    pub(super) fn add(&mut self, version: V, at: u32) {
        self.others.push((version, at));
    }

    /// 作った版でないインターフェイスの番地の並び。
    ///
    /// # 契約
    /// - 後: [`Faces::add`] した番地
    #[flux_rs::spec(fn(&Self) -> Vec<u32>)]
    pub(super) fn others(&self) -> Vec<u32> {
        self.others.iter().map(|(_, at)| *at).collect()
    }
}
