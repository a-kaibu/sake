//! 描くもの一つの四角形の頂点。
//!
//! 頂点は左上、左下、右上、右下の順で、一つが位置、色、テクスチャの座標の 6 語。スプライトの行列は単位行列でないときだけ
//! D3DXVec3TransformCoord と同じ計算で掛け、ビルボードは位置だけを行列で移して、行の長さで伸ばした軸に平行な四角形を置く。

use sake_num::{Absent, OrAbsent as _};
use sake_float::{Floats, Single};
use sake_save::Save;

use super::{IDENTITY, Modes, Words, WorldView};
use crate::matrix::{self, Matrix};
use crate::vector::{Route, coord3};

/// 四角形一つの語数。
pub const QUAD_WORDS: usize = 24;

/// テクスチャの中の範囲 (RECT の左、上、右、下)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Source {
    /// 左。
    #[save(1)]
    pub left: i32,
    /// 上。
    #[save(2)]
    pub top: i32,
    /// 右。
    #[save(3)]
    pub right: i32,
    /// 下。
    #[save(4)]
    pub bottom: i32,
}

/// まだ描いていない一つ。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Quad {
    /// テクスチャ。
    #[save(1)]
    pub texture: u32,
    /// テクスチャの幅と高さ。
    #[save(2)]
    pub size: [u32; 2],
    /// 範囲 (無ければ全体)。
    #[save(3)]
    pub source: Option<Source>,
    /// 中心の単精度のビット。
    #[save(4)]
    pub center: [u32; 3],
    /// 位置の単精度のビット。
    #[save(5)]
    pub position: [u32; 3],
    /// D3DCOLOR。
    #[save(6)]
    pub color: u32,
    /// Draw のときのスプライトの行列 (単位行列なら `None`)。
    #[save(7)]
    pub transform: Option<Words>,
}

/// 四角形を置くときの、呼んだときの旗と SetWorldView の値。
#[derive(Clone, Copy, Debug)]
pub struct Placing {
    /// 計算の環境。
    pub floats: Floats,
    /// Begin の旗。
    pub modes: Modes,
    /// SetWorldViewLH・RH の値。
    pub world_view: Option<WorldView>,
    /// SetTransform か SetWorldViewLH・RH を呼んだか。呼ぶまでビルボードの軸は長さが 0。
    pub sized: bool,
}

/// 置いた四角形。
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    /// 頂点。
    pub words: [u32; QUAD_WORDS],
    /// 深さで並べるときの値。
    pub depth: Single,
}

/// 整数の座標の単精度の値。
fn signed(floats: Floats, value: i32) -> Single {
    let size = floats.count(value.unsigned_abs());
    if value < 0 { -size } else { size }
}

/// 掛ける行列 (単位行列なら `None`)。
///
/// # 契約
/// - 後: 単位行列の語は `None`
#[must_use]
pub fn effective(words: Words) -> Option<Words> {
    (words != IDENTITY).then_some(words)
}

/// ビルボードの位置と軸の伸び。
struct Billboard {
    anchor: [Single; 3],
    stretch: [Single; 3],
}

impl Billboard {
    fn new(quad: &Quad, placing: Placing) -> Self {
        let floats = placing.floats;
        let own = matrix::read(floats, quad.transform.absent(Absent::Unset, IDENTITY));
        let position = floats.singles(quad.position);
        let product = placing.world_view.map(|known| known.product).absent(Absent::Unset, IDENTITY);
        let whole: Matrix = matrix::multiply(&own, &matrix::read(floats, product));
        let [first, second, third, _] = whole;
        let length = |[x, y, z, _]: [Single; 4]| (x.wide() * x.wide() + y.wide() * y.wide() + z.wide() * z.wide()).root().single();
        let stretch = if placing.sized { [length(first), length(second), length(third)] } else { [floats.zero(); 3] };
        Self { anchor: coord3(position, &whole, Route::Aligned), stretch }
    }
}

/// `quad` の頂点と深さ。
///
/// # 契約
/// - 後: 左上、左下、右上、右下の頂点
#[must_use]
pub fn place(quad: &Quad, placing: Placing) -> Placed {
    let floats = placing.floats;
    let [width, height] = quad.size;
    let whole = Source { left: 0, top: 0, right: width.cast_signed(), bottom: height.cast_signed() };
    let source = quad.source.absent(Absent::Omitted, whole);
    let [cx, cy, cz] = floats.singles(quad.center);
    let [px, py, pz] = floats.singles(quad.position);
    let across = signed(floats, source.right.wrapping_sub(source.left));
    let down = signed(floats, source.bottom.wrapping_sub(source.top));
    // 座標は、単精度にした辺の逆数を掛ける (辺で割るのとは、2 の冪でない辺で最後のビットが違う)。
    let [per_width, per_height] = [width, height].map(|side| floats.one() / floats.count(side));
    let u = [source.left, source.right].map(|edge| signed(floats, edge) * per_width);
    let v = [source.top, source.bottom].map(|edge| signed(floats, edge) * per_height);
    let billboard = placing.modes.any(Modes::BILLBOARD).then(|| Billboard::new(quad, placing));
    let own = quad.transform.map(|words| matrix::read(floats, words));
    let corner = |right: bool, low: bool| -> [Single; 3] {
        let along = if right { across } else { floats.zero() };
        let under = if low { down } else { floats.zero() };
        if let Some(Billboard { anchor: [x, y, z], stretch: [sx, sy, sz] }) = &billboard {
            [along * *sx + (*x - cx * *sx), under * *sy + (*y - cy * *sy), *z - cz * *sz]
        } else {
            let flat = [along - cx + px, under - cy + py, pz - cz];
            own.as_ref().map(|own| coord3(flat, own, Route::Aligned)).absent(Absent::Unset, flat)
        }
    };
    let corners = [(false, false), (false, true), (true, false), (true, true)];
    let mut words = [0; QUAD_WORDS];
    for (to, (right, low)) in words.as_chunks_mut::<6>().0.iter_mut().zip(corners) {
        let [x, y, z] = corner(right, low);
        let [from_left, from_right] = u;
        let [from_top, from_bottom] = v;
        let tu = if right { from_right } else { from_left };
        let tv = if low { from_bottom } else { from_top };
        *to = [x.bits(), y.bits(), z.bits(), quad.color, tu.bits(), tv.bits()];
    }
    let first = corner(false, false);
    let [_, _, depth] = match placing.world_view.filter(|_| placing.modes.any(Modes::OBJECT_SPACE) && billboard.is_none()) {
        Some(world_view) => coord3(first, &matrix::read(floats, world_view.product), Route::Aligned),
        None => first,
    };
    Placed { words, depth }
}
