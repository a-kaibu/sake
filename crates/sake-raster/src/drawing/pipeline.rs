//! 固定の機能の描き方: 装置の状態の語から、三角形の画素の元の色と混ぜ方を決める。装置にも状態の持ち方にも依らない。
//!
//! 実機 (guest/d3d9draw.golden・guest/d3d9shade.golden・guest/d3d9alpha.golden・guest/d3d9pal.golden): 色もアルファも、テクスチャの値に掛けて足す一つの式になる。画素を
//! 測った組だけを持ち、他の組は拒む。

use super::{Address, Blend, Channels, Corner, Dye, Filter, Shade, Sheet};

/// D3DTA_DIFFUSE。
const DIFFUSE: u32 = 0;
/// D3DTA_CURRENT (0 番の段では頂点の色)。
const CURRENT: u32 = 1;
/// D3DTA_TEXTURE。
const TEXTURE: u32 = 2;

/// 描き方を決める状態の語 (番号は D3DRENDERSTATETYPE・D3DTEXTURESTAGESTATETYPE・D3DSAMPLERSTATETYPE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrawWords {
    /// CULLMODE。
    pub cull: u32,
    /// ALPHABLENDENABLE・SRCBLEND・DESTBLEND。
    pub blend: [u32; 3],
    /// ALPHATESTENABLE・ALPHAREF・ALPHAFUNC。
    pub test: [u32; 3],
    /// SPECULARENABLE が 0 でないか。
    pub specular: bool,
    /// 0 番の段の COLOROP・COLORARG1・COLORARG2。
    pub color: [u32; 3],
    /// 0 番の段の ALPHAOP・ALPHAARG1・ALPHAARG2。
    pub alpha: [u32; 3],
    /// ADDRESSU・ADDRESSV。
    pub address: [u32; 2],
    /// MAGFILTER・MINFILTER。
    pub filter: [u32; 2],
}

/// 0 番の段の、テクスチャの色の使い方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// テクスチャの色をそのまま。
    Plain,
    /// 頂点の色を掛ける。
    Modulate,
}

/// 0 番の段の、混ぜるときのアルファの元。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Opacity {
    /// テクスチャのアルファ。
    Texture,
    /// 頂点の一つ目の色のアルファ。
    Vertex,
    /// 二つの積。
    Product,
    /// 1 で止めた二つの和。
    Sum,
}

/// 描画の状態を読んだもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pipeline {
    /// 裏向きの三角形も描くか。
    pub back: bool,
    /// 描く先との混ぜ方。
    pub blend: Blend,
    /// テクスチャの色の使い方。
    stage: Stage,
    /// アルファの元。
    opacity: Opacity,
    /// 描く画素のアルファの下限 (アルファの試験、D3DCMP_GREATEREQUAL)。
    pub floor: Option<u8>,
    /// 頂点の二つ目の色を足すか。
    pub specular: bool,
    /// 横と縦の、テクスチャの外の扱い。
    pub address: [Address; 2],
    /// 標本の取り方。
    pub filter: Filter,
}

impl Pipeline {
    /// 状態の語 `words` の描き方。
    ///
    /// # 契約
    /// - 拒む: 画素を測っていない組なら `None`
    /// - 後: 語の値の描き方 @test(sake::guests d3d9draw::the_default_host_matches_windows) @test(sake::guests d3d9alpha::the_default_host_matches_windows)
    #[must_use]
    pub fn of(words: &DrawWords) -> Option<Self> {
        let back = match words.cull {
            1 => true,
            3 => false,
            _ => return None,
        };
        let blend = match words.blend {
            [0, _, _] => Blend::Replace,
            [1, 2, 2] => Blend::Sum,
            [1, 5, 6] => Blend::Over,
            [1, 5, 2] => Blend::Glow,
            [1, 6, 5] => Blend::Veil,
            _ => return None,
        };
        let color = match words.color {
            [2, TEXTURE, _] => Stage::Plain,
            [4, TEXTURE, DIFFUSE | CURRENT] => Stage::Modulate,
            _ => return None,
        };
        let opacity = match words.alpha {
            [2, TEXTURE, _] => Opacity::Texture,
            [2, DIFFUSE, _] => Opacity::Vertex,
            [4, TEXTURE, DIFFUSE | CURRENT] | [4, DIFFUSE, TEXTURE] => Opacity::Product,
            [7, TEXTURE, DIFFUSE | CURRENT] => Opacity::Sum,
            _ => return None,
        };
        let floor = match words.test {
            [0, _, _] => None,
            [1, least, 7] => Some(u8::try_from(least).ok()?),
            _ => return None,
        };
        let address = |word: u32| match word {
            1 => Some(Address::Wrap),
            3 => Some(Address::Clamp),
            _ => None,
        };
        let [across, down] = words.address;
        let filter = match words.filter {
            [1, 1] => Filter::Point,
            [2, 2] => Filter::Linear,
            _ => return None,
        };
        Some(Pipeline { back, blend, stage: color, opacity, floor, specular: words.specular, address: [address(across)?, address(down)?], filter })
    }

    /// 三角形 `corners` の画素の元の色。
    ///
    /// # 契約
    /// - 拒む: 画素を測っていない頂点の組なら `None`
    /// - 後: テクスチャが無ければ頂点の色、在ればその標本と頂点の二つの色 @test(sake::guests d3d9draw::the_default_host_matches_windows)
    #[must_use]
    pub fn shade(self, corners: &[Corner; 3], sheet: Option<&Sheet>) -> Option<Shade> {
        let [Corner { color, glow, .. }, ..] = corners;
        let (color, glow): (Channels<u8>, Channels<u8>) = (*color, if self.specular { *glow } else { [0; 4] });
        let same = corners.iter().all(|corner| corner.color == color);
        // 頂点ごとに違う二つ目の色と、テクスチャの無い面に足すことは測っていない。
        if self.specular && (sheet.is_none() || !corners.iter().all(|corner| corner.glow == glow)) {
            return None;
        }
        // テクスチャの無い面の、テクスチャのアルファとの積と和は測っていない。
        if sheet.is_none() && matches!(self.opacity, Opacity::Product | Opacity::Sum) {
            return None;
        }
        match (sheet, same) {
            (None, true) => Some(Shade::Flat(color)),
            (None, false) if exact(corners) => Some(Shade::Diffuse),
            (Some(sheet), _) if same || (self.stage, self.opacity) == (Stage::Plain, Opacity::Texture) => {
                let ([blue, green, red, own], [glow_blue, glow_green, glow_red, _]) = (color, glow);
                let [blue, green, red] = match self.stage {
                    Stage::Plain => [u8::MAX; 3],
                    Stage::Modulate => [blue, green, red],
                };
                let (kept, added) = match self.opacity {
                    Opacity::Texture => (u8::MAX, 0),
                    Opacity::Vertex => (0, own),
                    Opacity::Product => (own, 0),
                    Opacity::Sum => (u8::MAX, own),
                };
                Some(Shade::Texture { sheet: sheet.clone(), dye: Dye { tint: [blue, green, red, kept], glow: [glow_blue, glow_green, glow_red, added] } })
            }
            (None | Some(_), _) => None,
        }
    }

    /// 頂点 `ends` を結ぶ線の画素を測った組か。
    ///
    /// # 契約
    /// - 後: テクスチャ無しで、混ぜもアルファの試験も二つ目の色も無く、色が同じか位置が 1/256 画素の格子の上なら真 @test(sake::guests d3d9line::the_default_host_matches_windows)
    #[must_use]
    pub fn traces(self, ends: &[Corner; 2]) -> bool {
        let [from, to] = ends;
        self.blend == Blend::Replace
            && self.floor.is_none()
            && !self.specular
            && !matches!(self.opacity, Opacity::Product | Opacity::Sum)
            && (from.color == to.color || exact(ends))
    }
}

/// 位置がどれも 1/256 画素の格子の上に在るか。
fn exact(corners: &[Corner]) -> bool {
    corners.iter().flat_map(|corner| corner.place).all(|at| (at * 256.0).fract() == 0.0)
}
