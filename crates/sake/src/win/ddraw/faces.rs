//! 一つのオブジェクトが持つ、版ごとのインターフェイス。
//!
//! 実機の DirectDraw と面は、版ごとに別の番地のインターフェイスを持ち、参照を別々に数える。どの版の参照も尽きたときに本体が消える。
//! 番地は、その版の参照が尽きても本体がある間は変わらない (guest/ddfaces.golden)。sake は、作ったときの版の番地に本体の状態を置き、
//! ほかの版は本体を指す [`super::Kind::DrawFace`]・[`super::Kind::SurfaceFace`] にする。

use super::query::DescForm;
use super::vtables::{IDIRECT3D, IDIRECT3D2, IDIRECT3D3, IDIRECT3D7, IDIRECT3DTEXTURE, IDIRECT3DTEXTURE2, IDIRECTDRAW, IDIRECTDRAW2, IDIRECTDRAW4, IDIRECTDRAW7, IDIRECTDRAWSURFACE1, IDIRECTDRAWSURFACE2, IDIRECTDRAWSURFACE3, IDIRECTDRAWSURFACE4, IDIRECTDRAWSURFACE7};
use crate::end::End;
use crate::win::ole32::com::{IID_IUNKNOWN, Interface, guid};
use crate::win::state;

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

/// 表 `rows` の、IID `iid` の行の値。
///
/// # 契約
/// - 拒む: どの行とも違えば `None`
/// - 後: 同じ IID の行の値 @test(sake::guests ddfaces::the_default_host_matches_windows)
///
/// 篩型で絞らない: IID はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&[(V, [u8; 16])], &[u8; 16]) -> Option<V>)]
fn named<V: Copy>(rows: &[(V, [u8; 16])], iid: &[u8; 16]) -> Option<V> {
    for (version, known) in rows {
        if known == iid {
            return Some(*version);
        }
    }
    None
}

/// 面のインターフェイスの IID。IUnknown は IDirectDrawSurface。
const SURFACES: [(SurfaceVersion, [u8; 16]); 6] = [
    (SurfaceVersion::First, IID_IUNKNOWN),
    (SurfaceVersion::First, guid(0x6C14_DB81, 0xA733, 0x11CE, [0xA5, 0x21, 0x00, 0x20, 0xAF, 0x0B, 0xE5, 0x60])),
    (SurfaceVersion::Second, guid(0x5780_5885, 0x6EEC, 0x11CF, [0x94, 0x41, 0xA8, 0x23, 0x03, 0xC1, 0x0E, 0x27])),
    (SurfaceVersion::Third, guid(0xDA04_4E00, 0x69B2, 0x11D0, [0xA1, 0xD5, 0x00, 0xAA, 0x00, 0xB8, 0xDF, 0xBB])),
    (SurfaceVersion::Fourth, guid(0x0B2B_8630, 0xAD35, 0x11D0, [0x8E, 0xA6, 0x00, 0x60, 0x97, 0x97, 0xEA, 0x5B])),
    (SurfaceVersion::Seventh, guid(0x0667_5A80, 0x3B9B, 0x11D2, [0xB9, 0x2F, 0x00, 0x60, 0x97, 0x97, 0xEA, 0x5B])),
];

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
        named(&SURFACES, iid)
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
    /// - 後: IDirectDrawSurface4 からは DDSURFACEDESC2、前は DDSURFACEDESC @kani(ddraw_faces_join)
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
    /// - 後: DDSCAPS2 の版は 4、DDSCAPS の版は 1 @kani(ddraw_faces_join) @test(sake::guests ddfaces::the_default_host_matches_windows)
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
    /// - 後: IDirectDrawSurface4 と 7 は同じ版、前は IDirectDrawSurface @kani(ddraw_faces_join) @test(sake::guests ddrefs::the_default_host_matches_windows)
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

/// DirectDraw のインターフェイスの IID。IUnknown は IDirectDraw。
const DRAWS: [(DrawVersion, [u8; 16]); 5] = [
    (DrawVersion::First, IID_IUNKNOWN),
    (DrawVersion::First, guid(0x6C14_DB80, 0xA733, 0x11CE, [0xA5, 0x21, 0x00, 0x20, 0xAF, 0x0B, 0xE5, 0x60])),
    (DrawVersion::Second, guid(0xB3A6_F3E0, 0x2B43, 0x11CF, [0xA2, 0xDE, 0x00, 0xAA, 0x00, 0xB9, 0x33, 0x56])),
    (DrawVersion::Fourth, guid(0x9C59_509A, 0x39BD, 0x11D1, [0x8C, 0x4A, 0x00, 0xC0, 0x4F, 0xD9, 0x30, 0xC5])),
    (DrawVersion::Seventh, guid(0x15E6_5EC0, 0x3B9C, 0x11D2, [0xB9, 0x2F, 0x00, 0x60, 0x97, 0x97, 0xEA, 0x5B])),
];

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
        named(&DRAWS, iid)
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
    /// - 後: IDirectDraw4 と 7 は同じ番号の版、前は IDirectDrawSurface @kani(ddraw_faces_join) @test(sake::guests ddfaces::the_default_host_matches_windows)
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
    pub(super) const fn of_dc_surface(self) -> SurfaceVersion {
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
/// (guest/ddshare.golden・guest/ddfaces.golden)。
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

/// IDirect3D の版。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
const DIRECT3DS: [((Maker, Direct3dVersion), [u8; 16]); 4] = [
    ((Maker::Old, Direct3dVersion::First), guid(0x3BBA_0080, 0x2421, 0x11CF, [0xA3, 0x1A, 0x00, 0xAA, 0x00, 0xB9, 0x33, 0x56])),
    ((Maker::Old, Direct3dVersion::Second), guid(0x6AAE_1EC1, 0x662A, 0x11D0, [0x88, 0x9D, 0x00, 0xAA, 0x00, 0xBB, 0xB7, 0x6A])),
    ((Maker::Old, Direct3dVersion::Third), guid(0xBB22_3240, 0xE72B, 0x11D0, [0xA9, 0xB4, 0x00, 0xAA, 0x00, 0xC0, 0x99, 0x3E])),
    ((Maker::Ex, Direct3dVersion::Seventh), guid(0xF504_9E77, 0x4861, 0x11D2, [0xA4, 0x07, 0x00, 0xA0, 0xC9, 0x06, 0x29, 0xA8])),
];

impl Direct3dVersion {
    /// `maker` で作った DirectDraw が、IID `iid` で渡す版。
    ///
    /// # 契約
    /// - 拒む: ほかの IID か、`maker` で作った DirectDraw の渡さない版は `None`
    /// - 後: DirectDrawCreate の DirectDraw なら 1・2・3、DirectDrawCreateEx の DirectDraw なら 7 だけ @test(sake::guests ddshare::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: IID はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&[u8; 16], Maker) -> Option<Direct3dVersion>)]
    pub(super) fn of_iid(iid: &[u8; 16], maker: Maker) -> Option<Self> {
        named(&DIRECT3DS, iid).and_then(|(by, version)| (by == maker).then_some(version))
    }

    /// 仮想関数の表。
    ///
    /// # 契約
    /// - 後: 版のインターフェイス
    ///
    /// 篩型で絞らない: 列挙子を見るだけ
    #[flux_rs::spec(fn(Self) -> &Interface)]
    pub(super) const fn interface(self) -> &'static Interface {
        match self {
            Self::First => &IDIRECT3D,
            Self::Second => &IDIRECT3D2,
            Self::Third => &IDIRECT3D3,
            Self::Seventh => &IDIRECT3D7,
        }
    }
}

/// 面から得る Direct3D のテクスチャの版。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TextureVersion {
    /// IDirect3DTexture。
    First,
    /// IDirect3DTexture2。
    Second,
}

/// IDirect3DTexture の版の IID と、それを渡す面の DirectDraw の作り方。
const TEXTURES: [((Maker, TextureVersion), [u8; 16]); 2] = [
    ((Maker::Old, TextureVersion::First), guid(0x2CDC_D9E0, 0x25A0, 0x11CF, [0xA3, 0x1A, 0x00, 0xAA, 0x00, 0xB9, 0x33, 0x56])),
    ((Maker::Old, TextureVersion::Second), guid(0x9328_1502, 0x8CF8, 0x11D0, [0x89, 0xAB, 0x00, 0xA0, 0xC9, 0x05, 0x41, 0x29])),
];

impl TextureVersion {
    /// `maker` で作った DirectDraw の面が、IID `iid` で渡す版。
    ///
    /// # 契約
    /// - 拒む: ほかの IID か、DirectDrawCreateEx で作った DirectDraw の面は `None`
    /// - 後: DirectDrawCreate の DirectDraw の面なら 1 と 2 @test(sake::guests ddfaces::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: IID はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&[u8; 16], Maker) -> Option<TextureVersion>)]
    pub(super) fn of_iid(iid: &[u8; 16], maker: Maker) -> Option<Self> {
        named(&TEXTURES, iid).and_then(|(by, version)| (by == maker).then_some(version))
    }

    /// 仮想関数の表。
    ///
    /// # 契約
    /// - 後: 版のインターフェイス
    ///
    /// 篩型で絞らない: 列挙子を見るだけ
    #[flux_rs::spec(fn(Self) -> &Interface)]
    pub(super) const fn interface(self) -> &'static Interface {
        match self {
            Self::First => &IDIRECT3DTEXTURE,
            Self::Second => &IDIRECT3DTEXTURE2,
        }
    }
}

/// 一つの本体が、作った版のほかに持つ版の数の上限。面の五つの版から作った版を除いた数で、IDirect3D の版の数。
const OTHERS: usize = 4;

/// 版ごとに一度だけ作ったインターフェイスの番地。
#[derive(Clone, Debug)]
pub(crate) struct Known<V>([Option<(V, u32)>; OTHERS]);

impl<V: Copy + PartialEq> Known<V> {
    /// 一つも作っていない。
    ///
    /// # 契約
    /// - 後: 空
    ///
    /// 篩型で絞らない: 値を置くだけ
    #[flux_rs::spec(fn() -> Known<V>)]
    pub(super) const fn new() -> Self {
        Self([None; OTHERS])
    }

    /// `version` の番地。
    ///
    /// # 契約
    /// - 拒む: 作っていなければ `None`
    /// - 後: 作った番地 @kani(ddraw_older_faces_are_apart) @test(sake::guests ddfaces::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 版はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, V) -> Option<u32>)]
    pub(super) fn find(&self, version: V) -> Option<u32> {
        for (known, at) in self.0.iter().flatten() {
            if *known == version {
                return Some(*at);
            }
        }
        None
    }

    /// `version` の番地 `at` を覚える。
    ///
    /// # 契約
    /// - 前: `version` はまだ作っていない
    /// - 拒む: もう [`OTHERS`] の版を覚えていれば `End` (内部の不変条件の違反)
    /// - 後: [`Known::find`] が `at` を返す @kani(ddraw_older_faces_are_apart) @test(sake::guests ddfaces::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, V, u32) -> Result<(), End>)]
    pub(super) fn add(&mut self, version: V, at: u32) -> Result<(), End> {
        for place in &mut self.0 {
            if place.is_none() {
                *place = Some((version, at));
                return Ok(());
            }
        }
        Err(state("一つの本体の版が多すぎる"))
    }

    /// 作った番地の全て。
    ///
    /// # 契約
    /// - 後: 作った順の番地で、残りは `None`
    ///
    /// 篩型で絞らない: 値を写すだけ
    #[flux_rs::spec(fn(&Self) -> [Option<u32>; _])]
    pub(super) fn all(&self) -> [Option<u32>; OTHERS] {
        self.0.map(|known| known.map(|(_, at)| at))
    }
}

/// 一つの本体の、版ごとのインターフェイスの番地。作った版は本体の番地そのもの。
#[derive(Clone, Debug)]
pub(crate) struct Faces<V> {
    made: V,
    others: Known<V>,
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
        Self { made, others: Known::new() }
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
    /// - 後: 作った版なら `core`、ほかは [`Faces::add`] した番地 @kani(ddraw_older_faces_are_apart) @test(sake::guests ddfaces::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (返すだけ)
    #[flux_rs::spec(fn(&Self, u32, V) -> Option<u32>)]
    pub(super) fn find(&self, core: u32, version: V) -> Option<u32> {
        if version == self.made {
            return Some(core);
        }
        self.others.find(version)
    }

    /// 作った版でないインターフェイスの番地を覚える。
    ///
    /// # 契約
    /// - 前: `version` はまだ持っていない版 @caller
    /// - 拒む: [`Known::add`] に従う
    /// - 後: [`Faces::find`] が `at` を返す
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (置くだけ)
    #[flux_rs::spec(fn(&mut Self, V, u32) -> Result<(), End>)]
    pub(super) fn add(&mut self, version: V, at: u32) -> Result<(), End> {
        self.others.add(version, at)
    }

    /// 作った版でないインターフェイスの番地の並び。
    ///
    /// # 契約
    /// - 後: [`Faces::add`] した番地
    ///
    /// 篩型で絞らない: 番地はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&Self) -> [Option<u32>; _])]
    pub(super) fn others(&self) -> [Option<u32>; OTHERS] {
        self.others.all()
    }
}
