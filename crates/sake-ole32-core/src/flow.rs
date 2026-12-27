//! 流れの位置。

use sake_save::Save;

/// 流れの位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Spot<T> {
    /// 先頭からのバイト数。
    At(T),
    /// 番号の読み手が Windows で読み終えた所。どこまで読んだかは測っていない。先頭か終わりからの Seek で決まる。
    Adrift(u32),
}

impl<T: Copy> Spot<T> {
    /// 決まっている位置。
    ///
    /// # 契約
    /// - 拒む: 読み手だけが知る位置は `None`
    /// - 後: 先頭からのバイト数 @test(sake::guests wicframe::the_default_host_matches_windows)
    pub const fn known(self) -> Option<T> {
        match self {
            Spot::At(at) => Some(at),
            Spot::Adrift(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::Spot;

    proptest! {
        #[test]
        fn only_a_counted_place_is_known(at in any::<u32>()) {
            prop_assert_eq!(Spot::At(at).known(), Some(at));
            prop_assert_eq!(Spot::<u32>::Adrift(at).known(), None);
        }
    }
}
