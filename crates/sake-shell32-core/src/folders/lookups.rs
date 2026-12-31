//! フォルダーを引く問いと、覚えた答え。

use sake_save::Save;

use super::{EVERY, Folder, PERSONAL, PROFILE, Told};

/// 道筋の尋ね方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// 今の道筋。
    Current,
    /// 作る指定 (CSIDL_FLAG_CREATE・KF_FLAG_CREATE)。
    Create,
    /// 既定の道筋 (SHGFP_TYPE_DEFAULT)。
    Default,
}

/// 道筋を尋ねないのに、フォルダーの組を覚えさせる動作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// アイコンの在る所か、アイコンか、無い道筋の用意。
    Icon,
    /// 空の名前のアイコンの在る所。
    EmptyName,
    /// 見える名前を持つフォルダー (Program Files とスタート メニュー) のアイコンの在る所。
    Localized,
}

/// プロセスがこれまでに尋ねたフォルダーの組 ([`Folder::group`])。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Lookups(pub(super) u16);

impl Lookups {
    /// VerQueryValueA・W が、名前を版の情報の子の名前と比べた (guest/krkrpaths.golden。比べる子が無ければ変わらない、
    /// guest/oncefolderq.golden)。
    ///
    /// # 契約
    /// - 後: 文書と利用者のデータの組を尋ねたことになる @test(sake::guests krkrpaths::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Lookups))]
    pub const fn names_compared(&mut self) {
        self.0 |= PERSONAL;
    }

    /// 特別なフォルダーの ITEMIDLIST を引いた (どのフォルダーでも文書の組を覚えさせる、guest/knownfolders.golden)。
    ///
    /// # 契約
    /// - 後: 文書と利用者のデータの組を尋ねたことになる @test(sake::guests knownfolders::the_default_host_matches_windows) @test(folders::tests::an_item_list_marks_documents)
    #[flux_rs::spec(fn(&mut Lookups))]
    pub const fn listed(&mut self) {
        self.0 |= PERSONAL;
    }

    /// 動作 `shown` をした。
    ///
    /// # 契約
    /// - 後: 文書などの組、空の名前なら利用者のフォルダーの組も、見える名前を持つフォルダーなら全ての組を尋ねたことになる @kani(shell32_folder_errors) @test(sake::guests oncemarks::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Lookups, Shown))]
    pub const fn shown(&mut self, shown: Shown) {
        self.0 |= match shown {
            Shown::Icon => PERSONAL,
            Shown::EmptyName => PERSONAL | PROFILE,
            Shown::Localized => EVERY,
        };
    }

    /// フォルダー `folder` を `asked` で尋ねて、成功した後の最後のエラー。
    ///
    /// # 契約
    /// - 後: 作る指定なら ERROR_ALREADY_EXISTS、既定の道筋は 0。他は、[`Folder::nested`] でないフォルダーの組の初めの問い合わせなら 0、以後は ERROR_NO_TOKEN。尋ねた組 ([`Folder::marks`]、作る指定なら [`Folder::base`] も) を覚える。既定の道筋で覚えるのは文書の組だけ @kani(shell32_folder_errors) @test(sake::guests folderw::the_default_host_matches_windows) @test(sake::guests oncefolderd::the_default_host_matches_windows) @test(sake::guests oncepairs::the_default_host_matches_windows) @test(sake::guests oncemarks::the_default_host_matches_windows) @test(sake::guests knownfolders::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Lookups, Folder, Asked) -> Told)]
    pub const fn after(&mut self, folder: Folder, asked: Asked) -> Told {
        let first = !folder.nested() && self.0 & folder.group() == 0;
        let own = folder.marks();
        self.0 |= match asked {
            Asked::Current => own,
            Asked::Create => own | folder.base(),
            Asked::Default => own & PERSONAL,
        };
        match asked {
            Asked::Create => Told::AlreadyExists,
            Asked::Current if !first => Told::NoToken,
            Asked::Current | Asked::Default => Told::Success,
        }
    }
}
