//! ハンドルを閉じた後も残る共有の条件: データとして読み込んだモジュールのファイル (LOAD_LIBRARY_AS_DATAFILE)。中身は写像が
//! 持つのでホストのファイルは閉じてあり、ファイルは消せる。名前が消えれば条件も忘れる (guest/datafile.golden の
//! delete_while・load_after)。

use sake_host::FoldedPath;

use super::{Access, Files, Opening, SecurityRights, Share};

/// 残る条件の開き方: 読むだけで、読むことと消すことを許し、`exclusive` でなければ書くことも許す
/// (guest/datafile.golden の write_open・delete_while)。
const fn kept(exclusive: bool) -> Opening {
    let security = SecurityRights { read_control: false, write_dac: false, write_owner: false };
    let access = Access { read: true, write: false, delete: false, attributes: false, security };
    Opening { access, share: Share { read: true, write: !exclusive, delete: true }, vanishes: false }
}

impl Files {
    /// 道筋 `path` に、データファイルの条件を番号 `pin` で残す。
    ///
    /// # 契約
    /// - 後: [`Files::unpin`] するか名前が消えるまで、ぶつかる開き方は共有の衝突になる @test(sake::guests datafile::the_default_host_matches_windows) @test(a_pinned_opening_clashes_until_unpinned_or_removed)
    pub fn pin(&mut self, pin: u32, path: FoldedPath, exclusive: bool) {
        self.pins.insert(pin, (path, exclusive));
    }

    /// 番号 `pin` の条件を外す。
    ///
    /// # 契約
    /// - 後: 番号 `pin` の条件は無い @test(a_pinned_opening_clashes_until_unpinned_or_removed)
    pub fn unpin(&mut self, pin: u32) {
        self.pins.remove(&pin);
    }

    /// 道筋 `path` のファイルに、番号 `image` の像の写像が残ると覚える。
    ///
    /// # 契約
    /// - 後: [`Files::unimage`] するまで、書く開き方は共有の衝突になり、[`Files::imaged`] は真 @test(an_image_refuses_writers_until_released)
    pub fn image(&mut self, image: u32, path: FoldedPath) {
        self.images.insert(image, path);
    }

    /// 番号 `image` の像の写像を忘れる (像でない写像の番号なら何もしない)。
    ///
    /// # 契約
    /// - 後: 番号 `image` の像は無い @test(an_image_refuses_writers_until_released)
    pub fn unimage(&mut self, image: u32) {
        self.images.remove(&image);
    }

    /// 像の写像の残るファイル `from` を `to` へ移した。
    ///
    /// # 契約
    /// - 後: `from` の像は `to` に付く @test(an_image_refuses_writers_until_released)
    pub fn image_moved(&mut self, from: &FoldedPath, to: &FoldedPath) {
        for held in self.images.values_mut().filter(|held| *held == from) {
            held.clone_from(to);
        }
    }

    /// `path` のファイルに像の写像が残るか。残る間は消せない (guest/imageview.golden の deleted)。
    #[must_use]
    pub fn imaged(&self, path: &FoldedPath) -> bool {
        self.images.values().any(|held| held == path)
    }

    /// `path` に残る条件が `opening` とぶつかるか。像の写像の残るファイルは、書くために開けない。
    pub(super) fn pinned(&self, path: &FoldedPath, opening: Opening) -> bool {
        let image = self.imaged(path) && kept(true).clashes(opening);
        image || self.pins.values().any(|(held, exclusive)| held == path && kept(*exclusive).clashes(opening))
    }

    /// 消えた名前 `path` の条件を忘れる。
    pub(super) fn forget_pins(&mut self, path: &FoldedPath) {
        self.pins.retain(|_, (held, _)| held != path);
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_host::{FoldedPath, HostPath};

    use super::super::Files;
    use super::kept;
    use crate::stamps::Entry;

    #[test]
    fn a_pinned_opening_clashes_until_unpinned_or_removed() {
        let path: FoldedPath = HostPath::new(vec!["data.bin".into()]).folded();
        let mut files = Files::default();
        let mut writer = kept(false);
        writer.access.write = true;
        files.pin(1, path.clone(), true);
        assert!(files.name_obstacle(&path, writer).is_some());
        assert!(files.name_obstacle(&path, kept(false)).is_none());
        files.unpin(1);
        assert!(files.name_obstacle(&path, writer).is_none());
        files.pin(2, path.clone(), true);
        files.removed(&path, Entry::File, 1);
        assert!(files.name_obstacle(&path, writer).is_none());
    }

    proptest! {
        #[test]
        fn an_image_refuses_writers_until_released(image in any::<u32>(), exclusive: bool) {
            let path: FoldedPath = HostPath::new(vec!["a.dll".into()]).folded();
            let moved: FoldedPath = HostPath::new(vec!["b.dll".into()]).folded();
            let mut files = Files::default();
            let mut writer = kept(exclusive);
            writer.access.write = true;
            files.image(image, path.clone());
            prop_assert!(files.imaged(&path));
            prop_assert!(files.name_obstacle(&path, writer).is_some());
            prop_assert!(files.name_obstacle(&path, kept(false)).is_none());
            files.image_moved(&path, &moved);
            prop_assert!(files.imaged(&moved) && !files.imaged(&path));
            files.unimage(image);
            prop_assert!(!files.imaged(&moved));
        }
    }
}
