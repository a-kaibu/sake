//! 一つのオブジェクトが持つ、版ごとのインターフェイス。
//!
//! 実機の DirectDraw と面は、版ごとに別の番地のインターフェイスを持ち、参照を別々に数える。どの版の参照も尽きたときに本体が消える。
//! 番地は、その版の参照が尽きても本体がある間は変わらない (guest/ddfaces.golden)。sake は、作ったときの版の番地に本体の状態を置き、
//! ほかの版は本体を指す [`super::Kind::DrawFace`]・[`super::Kind::SurfaceFace`] にする。

mod direct;
mod draw;
pub(crate) use direct::{Maker, Direct3dVersion, TextureVersion};
pub(crate) use draw::DrawVersion;

use sake_save::Save;
use super::query::DescForm;
use super::vtables::{IDIRECT3D, IDIRECT3D2, IDIRECT3D3, IDIRECT3D7, IDIRECT3DTEXTURE, IDIRECT3DTEXTURE2, IDIRECTDRAW, IDIRECTDRAW2, IDIRECTDRAW4, IDIRECTDRAW7, IDIRECTDRAWSURFACE1, IDIRECTDRAWSURFACE2, IDIRECTDRAWSURFACE3, IDIRECTDRAWSURFACE4, IDIRECTDRAWSURFACE7};
use sake::end::End;
use sake::win::ole32::com::{IID_IUNKNOWN, Interface, guid};
use sake::win::state;

/// 面のインターフェイスの版。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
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
    (SurfaceVersion::First, guid(0x6C14DB81_A733_11CE_A521_0020AF0BE560)),
    (SurfaceVersion::Second, guid(0x57805885_6EEC_11CF_9441_A82303C10E27)),
    (SurfaceVersion::Third, guid(0xDA044E00_69B2_11D0_A1D5_00AA00B8DFBB)),
    (SurfaceVersion::Fourth, guid(0x0B2B8630_AD35_11D0_8EA6_00609797EA5B)),
    (SurfaceVersion::Seventh, guid(0x06675A80_3B9B_11D2_B92F_00609797EA5B)),
];

impl SurfaceVersion {
    /// 問い合わせの IID の版。
    ///
    /// # 契約
    /// - 拒む: 面のインターフェイスでなければ `None`
    /// - 後: IID の版。IUnknown は IDirectDrawSurface @test(sake::guests ddfaces::the_default_host_matches_windows)
    pub(super) fn of_iid(iid: &[u8; 16]) -> Option<Self> {
        named(&SURFACES, iid)
    }

    /// 仮想関数の表。
    ///
    /// # 契約
    /// - 後: その版の表 @test(sake::guests ddfaces::the_default_host_matches_windows)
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
    pub(super) const fn attached(self) -> Self {
        match self {
            Self::First | Self::Second | Self::Third => Self::First,
            Self::Fourth => Self::Fourth,
            Self::Seventh => Self::Seventh,
        }
    }
}

/// 一つの本体が、作った版のほかに持つ版の数の上限。面の五つの版から作った版を除いた数で、IDirect3D の版の数。
const OTHERS: usize = 4;

/// 版ごとに一度だけ作ったインターフェイスの番地。
#[derive(Clone, Debug, Save)]
pub(crate) struct Known<V>([Option<(V, u32)>; OTHERS]);

impl<V: Copy + PartialEq> Known<V> {
    /// 一つも作っていない。
    pub(super) const fn new() -> Self {
        Self([None; OTHERS])
    }

    /// `version` の番地。
    ///
    /// # 契約
    /// - 拒む: 作っていなければ `None`
    /// - 後: 作った番地 @kani(ddraw_older_faces_are_apart) @test(sake::guests ddfaces::the_default_host_matches_windows)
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
    #[flux_rs::spec(fn(&mut Self, V, u32) -> Result<(), End>)]
    pub(super) fn add(&mut self, version: V, at: u32) -> Result<(), End> {
        let place = self.0.iter_mut().find(|place| place.is_none()).ok_or(state("一つの本体の版が多すぎる"))?;
        *place = Some((version, at));
        Ok(())
    }

    /// 作った番地の全て。
    pub(super) fn all(&self) -> [Option<u32>; OTHERS] {
        self.0.map(|known| known.map(|(_, at)| at))
    }
}

/// 一つの本体の、版ごとのインターフェイスの番地。作った版は本体の番地そのもの。
#[derive(Clone, Debug, Save)]
pub(crate) struct Faces<V> {
    made: V,
    others: Known<V>,
}

impl<V: Copy + PartialEq> Faces<V> {
    /// 作ったばかりの本体。
    ///
    /// # 契約
    /// - 後: `made` の版だけを持つ @test(sake::guests ddfaces::the_default_host_matches_windows)
    pub(super) const fn new(made: V) -> Self {
        Self { made, others: Known::new() }
    }

    /// 作った版。
    pub(super) const fn made(&self) -> V {
        self.made
    }

    /// 本体 `core` の `version` のインターフェイスの番地。
    ///
    /// # 契約
    /// - 拒む: まだ渡していない版なら `None`
    /// - 後: 作った版なら `core`、ほかは [`Faces::add`] した番地 @kani(ddraw_older_faces_are_apart) @test(sake::guests ddfaces::the_default_host_matches_windows)
    pub(super) fn find(&self, core: u32, version: V) -> Option<u32> {
        if version == self.made {
            return Some(core);
        }
        self.others.find(version)
    }

    /// 作った版でないインターフェイスの番地を覚える。
    #[flux_rs::spec(fn(&mut Self, V, u32) -> Result<(), End>)]
    pub(super) fn add(&mut self, version: V, at: u32) -> Result<(), End> {
        self.others.add(version, at)
    }

    /// 作った版でないインターフェイスの番地の並び。
    pub(super) fn others(&self) -> [Option<u32>; OTHERS] {
        self.others.all()
    }
}
