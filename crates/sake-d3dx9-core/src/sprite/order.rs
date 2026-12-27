//! 描く順の並べ替え。

use core::cmp::Ordering;

use sake_num::{Absent, OrAbsent as _};

use super::{Modes, WorldView};

/// 並べ替える一つの鍵。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    /// 深さの単精度のビット。
    pub depth: u32,
    /// テクスチャ。
    pub texture: u32,
}

/// 深さを比べる向き。
///
/// 画面の座標では手前から奥が大きい順で、OBJECTSPACE では SetWorldView の手系による。
///
/// # 契約
/// - 後: 深さで並べないなら `None`。奥から手前は手前から奥の逆
#[must_use]
pub fn descending(modes: Modes, world_view: Option<WorldView>) -> Option<bool> {
    let right_handed = !modes.any(Modes::OBJECT_SPACE) || modes.any(Modes::BILLBOARD) || world_view.is_none_or(|known| known.right_handed);
    if modes.any(Modes::FRONT_TO_BACK) {
        Some(right_handed)
    } else {
        modes.any(Modes::BACK_TO_FRONT).then_some(!right_handed)
    }
}

/// 二つの深さの大小。比べられない値 (NaN) は等しいとする。
fn compare(left: u32, right: u32) -> Ordering {
    f32::from_bits(left).partial_cmp(&f32::from_bits(right)).absent(Absent::Declined, Ordering::Equal)
}

/// 描く順の番号。深さが先で、テクスチャは番地の大きい順。等しいものは呼んだ順のまま。
///
/// # 契約
/// - 後: 0 から `keys` の長さ未満の番号の並べ替え
#[must_use]
pub fn order(keys: &[Key], modes: Modes, world_view: Option<WorldView>) -> Vec<usize> {
    let deep = descending(modes, world_view);
    let by_texture = modes.any(Modes::BY_TEXTURE);
    let mut numbered: Vec<(usize, Key)> = keys.iter().copied().enumerate().collect();
    numbered.sort_by(|(_, left), (_, right)| {
        let depth = match deep {
            Some(true) => compare(right.depth, left.depth),
            Some(false) => compare(left.depth, right.depth),
            None => Ordering::Equal,
        };
        depth.then(if by_texture { right.texture.cmp(&left.texture) } else { Ordering::Equal })
    });
    numbered.into_iter().map(|(number, _)| number).collect()
}
