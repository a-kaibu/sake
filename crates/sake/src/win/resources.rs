//! 読み込んだモジュールの資源のディレクトリ。引くのは kernel32 の FindResource・FindActCtx と、user32 の LoadIcon・LoadString など。

use sake_save::Save;

/// モジュール (実行ファイルかゲストの DLL) の資源のディレクトリ。中身を引けるのは [`crate::win::Core::resources_of`]
/// だけ (欄はこの module の外から見えない)。資源の関数がそれぞれ実行ファイルと DLL の資源を引き分けると、
/// hInstance の扱い (NULL は実行ファイル、どのモジュールでもないハンドル) が関数ごとにずれる。
#[derive(Debug, Save)]
#[save(transparent)]
pub(in crate::win) struct ModuleResources(Option<crate::pe::Resources>);

impl ModuleResources {
    /// イメージから取り出した資源のディレクトリを持つ。
    pub(in crate::win) const fn hold_resources(resources: Option<crate::pe::Resources>) -> Self {
        Self(resources)
    }
}

/// そのハンドルは実行ファイルとゲストの DLL のどちらの基底でもない (資源を問う操作が拒んだ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotModule;

impl crate::win::Core {
    /// 実行ファイルの資源。
    ///
    /// # 契約
    /// - 拒む: 資源のディレクトリが無ければ `None`
    /// - 後: [`Core::image_base`](crate::win::Core::image_base) のモジュールの資源 @test(sake::guests krkrpaths::the_default_host_matches_windows)
    #[must_use]
    pub const fn own_resources(&self) -> Option<&crate::pe::Resources> {
        self.image_resources.0.as_ref()
    }

    /// モジュールのハンドル `hinst` (実行ファイルかゲストの DLL の基底) の資源のディレクトリ。
    ///
    /// # 契約
    /// - 拒む: 実行ファイルとゲストの DLL のどちらの基底でもなければ `NotModule`
    /// - 後: そのモジュールの資源のディレクトリ (無ければ `None`) @test(sake::guests image::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    pub fn resources_of(&self, hinst: u32) -> Result<Option<&crate::pe::Resources>, NotModule> {
        if hinst == self.image_base {
            return Ok(self.image_resources.0.as_ref());
        }
        self.modules.iter().find(|loaded| loaded.base == hinst).map(|loaded| loaded.resources.0.as_ref()).ok_or(NotModule)
    }
}
