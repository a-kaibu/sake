//! Foundation の矩形の関数と、零の点と矩形の変数。引数は System V の呼び方で、ホストが読む。

use crate::objc::library::{Call, Code};

/// 矩形の関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Geometry {
    /// `NSEqualRects`
    EqualRects,
    /// `NSEqualSizes`
    EqualSizes,
    /// `NSIntersectsRect`
    IntersectsRect,
    /// `NSPointInRect`
    PointInRect,
    /// `NSDivideRect`
    DivideRect,
}

/// 名前と関数の表 (番号の順)。
const FUNCTIONS: [(&[u8], Geometry); 5] = [
    (b"_NSEqualRects", Geometry::EqualRects),
    (b"_NSEqualSizes", Geometry::EqualSizes),
    (b"_NSIntersectsRect", Geometry::IntersectsRect),
    (b"_NSPointInRect", Geometry::PointInRect),
    (b"_NSDivideRect", Geometry::DivideRect),
];

impl Geometry {
    /// 全て (番号の順)。
    pub fn every() -> impl Iterator<Item = Geometry> {
        FUNCTIONS.into_iter().map(|(_, geometry)| geometry)
    }
}

/// 関数の呼び口を置いて、名前と番地を返す。
pub(super) fn functions(code: &mut Code) -> impl Iterator<Item = (&'static [u8], u64)> {
    FUNCTIONS.map(|(name, geometry)| (name, code.ask(Call::Geometry(geometry)))).into_iter()
}
