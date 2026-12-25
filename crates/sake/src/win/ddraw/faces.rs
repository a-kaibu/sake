//! ゲストに渡した面のインターフェイスの版。
//!
//! Windows の面は IDirectDrawSurface と IDirectDrawSurface7 で別のインターフェイスの番地を持ち、GetCaps は前者が DDSCAPS
//! (4 バイト)、後者が DDSCAPS2 (16 バイト) を書く (guest/ddtexmem.golden の second と他の行)。sake の面は番地が一つなので、
//! 渡した版を覚え、両方を渡した面の GetCaps は書く大きさを決められないので止める。

/// ゲストに渡した面のインターフェイスの版。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Faces {
    /// IDirectDrawSurface だけ (IDirectDraw・IDirectDraw2 の作った面)。
    First,
    /// IDirectDrawSurface7 だけ。
    Seventh,
    /// QueryInterface で両方。
    Both,
}

impl Faces {
    /// `other` の版も渡した後の版。
    ///
    /// # 契約
    /// - 後: 同じ版なら同じ、違えば [`Faces::Both`] @kani(ddraw_faces_join)
    ///
    /// 篩型で絞らない: 列挙子を比べるだけ
    #[flux_rs::spec(fn(Self, Self) -> Self)]
    pub(super) const fn with(self, other: Self) -> Self {
        match (self, other) {
            (Self::First, Self::First) => Self::First,
            (Self::Seventh, Self::Seventh) => Self::Seventh,
            (Self::First | Self::Seventh | Self::Both, Self::First | Self::Seventh | Self::Both) => Self::Both,
        }
    }

    /// GetCaps の書く 32 ビットの語の数。
    ///
    /// # 契約
    /// - 拒む: 両方の版を渡した面なら `None`
    /// - 後: IDirectDrawSurface は 1、IDirectDrawSurface7 は 4 @kani(ddraw_faces_join) @test(sake::guests ddtexmem::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙子を見るだけ
    #[flux_rs::spec(fn(Self) -> Option<usize>)]
    pub(super) const fn caps_words(self) -> Option<usize> {
        match self {
            Self::First => Some(1),
            Self::Seventh => Some(4),
            Self::Both => None,
        }
    }
}
