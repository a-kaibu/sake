//! 領域の矩形の並び。一つまではヒープを使わない (描く範囲のほとんどは矩形一つ)。

use sake_save::Save;

use super::Area;

/// 矩形の並び。二つ以上のときだけ [`Vec`] に置く。
#[derive(Clone, Debug, Default, Save)]
pub(super) enum Areas {
    /// 矩形が無い。
    #[default]
    None,
    /// 矩形一つ。
    One(Area),
    /// 二つ以上。
    Many(Vec<Area>),
}

impl Areas {
    /// 並びの矩形。
    pub(super) fn as_slice(&self) -> &[Area] {
        match self {
            Areas::None => &[],
            Areas::One(area) => std::slice::from_ref(area),
            Areas::Many(areas) => areas,
        }
    }
}

impl core::ops::Deref for Areas {
    type Target = [Area];

    fn deref(&self) -> &[Area] {
        self.as_slice()
    }
}

impl PartialEq for Areas {
    fn eq(&self, other: &Areas) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl Eq for Areas {}

impl FromIterator<Area> for Areas {
    fn from_iter<I: IntoIterator<Item = Area>>(areas: I) -> Areas {
        let mut areas = areas.into_iter();
        let Some(first) = areas.next() else { return Areas::None };
        let Some(second) = areas.next() else { return Areas::One(first) };
        Areas::Many([first, second].into_iter().chain(areas).collect())
    }
}
