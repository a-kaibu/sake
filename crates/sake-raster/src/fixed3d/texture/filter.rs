//! 標本の取り方と、Direct3D 8 の状態の番号。

/// 標本の取り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    /// 一番近いテクセル。
    Point,
    /// 隣り合う四つのテクセルの混ぜ。
    Linear,
    /// 足跡の長い方に並べた線形の標本の平均。中は D3DTSS_MAXANISOTROPY。
    Anisotropic(u32),
}

/// Direct3D 8 の標本の取り方の状態の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FilterCodes {
    /// D3DTSS_MAGFILTER。
    pub mag: u32,
    /// D3DTSS_MINFILTER。
    pub min: u32,
    /// D3DTSS_MAXANISOTROPY。
    pub most: u32,
}

impl Filter {
    /// Direct3D 8 の状態の番号の、縮めない画素の取り方。小さい段を読まないなら縮める画素も。
    ///
    /// # 契約
    /// - 後: `min` が異方性なら異方性、点と線形でなければ点。残りは `mag` で決まり、点・線形・異方性でなければ点 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[must_use]
    pub const fn eight(FilterCodes { mag, min, most }: FilterCodes) -> Self {
        match (mag, min) {
            (_, 3) | (3, 1 | 2) => Filter::Anisotropic(most),
            (2, 1 | 2) => Filter::Linear,
            _ => Filter::Point,
        }
    }
}
