//! 尋ねた後の最後のエラーを決める、フォルダーの組。

use super::Folder;

/// 利用者のフォルダーの組。
pub(super) const PROFILE: u16 = 1 << 3;
/// 文書などの、利用者と全員の置き換えられるフォルダーの組。
pub(super) const PERSONAL: u16 = 1 << 4;
/// 全ての組。
pub(super) const EVERY: u16 = 0x3FFF;

impl Folder {
    /// 自分の組: 初めて尋ねたかを一緒に決めるフォルダーの印。
    ///
    /// # 契約
    /// - 後: 利用者のフォルダーと、全員のスタート メニューから文書までは [`PERSONAL`]。他はフォルダーごとの、一つの印 @kani(shell32_folder_errors) @test(sake::guests oncepairs::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u16)]
    pub(super) const fn group(self) -> u16 {
        match self {
            Folder::ProgramData => 1,
            Folder::Windows => 1 << 1,
            Folder::System => 1 << 2,
            Folder::Profile => PROFILE,
            Folder::Documents | Folder::Roaming | Folder::Local | Folder::StartMenu | Folder::Programs | Folder::Desktop
            | Folder::CommonStartMenu | Folder::CommonPrograms | Folder::CommonStartup | Folder::CommonDesktop | Folder::CommonTemplates | Folder::CommonDocuments | Folder::Favorites | Folder::Startup | Folder::Recent | Folder::SendTo | Folder::Music | Folder::Videos | Folder::Pictures | Folder::Downloads | Folder::NetworkShortcuts | Folder::PrinterShortcuts | Folder::UserTemplates | Folder::InternetCache | Folder::Cookies | Folder::History | Folder::AdminTools | Folder::CommonAdminTools | Folder::Burn | Folder::PublicMusic | Folder::PublicPictures | Folder::PublicVideos => PERSONAL,
            Folder::LocalLow => 1 << 5,
            Folder::SystemX86 => 1 << 6,
            Folder::Fonts => 1 << 7,
            Folder::ProgramFiles => 1 << 8,
            Folder::ProgramFilesX86 => 1 << 9,
            Folder::CommonFiles => 1 << 10,
            Folder::CommonFilesX86 => 1 << 11,
            Folder::Resources => 1 << 12,
            Folder::SavedGames => 1 << 13,
        }
    }

    /// 作る指定が、自分の組の他に覚えさせる組: 道筋の始まりのフォルダーのもの。
    ///
    /// # 契約
    /// - 後: 利用者のフォルダーは [`Folder::Profile`]、全員のスタート メニューとひな形と管理ツールは [`Folder::ProgramData`]、フォントは [`Folder::Windows`] の組。他は無い (0) @kani(shell32_folder_errors) @test(sake::guests oncemarks::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u16)]
    pub(super) const fn base(self) -> u16 {
        match self {
            Folder::Documents | Folder::Roaming | Folder::Local | Folder::LocalLow | Folder::StartMenu | Folder::Programs | Folder::Desktop | Folder::Favorites | Folder::Startup | Folder::Recent | Folder::SendTo | Folder::Music | Folder::Videos | Folder::Pictures | Folder::Downloads | Folder::SavedGames | Folder::NetworkShortcuts | Folder::PrinterShortcuts | Folder::UserTemplates | Folder::InternetCache | Folder::Cookies | Folder::History | Folder::AdminTools | Folder::Burn => PROFILE,
            Folder::CommonStartMenu | Folder::CommonPrograms | Folder::CommonStartup | Folder::CommonTemplates | Folder::CommonAdminTools => Folder::ProgramData.group(),
            Folder::Fonts => Folder::Windows.group(),
            Folder::ProgramData | Folder::Windows | Folder::System | Folder::Profile | Folder::SystemX86 | Folder::CommonDesktop | Folder::CommonDocuments
            | Folder::ProgramFiles | Folder::ProgramFilesX86 | Folder::CommonFiles | Folder::CommonFilesX86 | Folder::PublicMusic | Folder::PublicPictures | Folder::PublicVideos | Folder::Resources => 0,
        }
    }

    /// 尋ねる中で、先に同じ組のフォルダーを引くので、今の道筋の問い合わせが初めでも ERROR_NO_TOKEN になるフォルダー。
    ///
    /// # 契約
    /// - 後: 管理ツールと [`Folder::Burn`] だけが真 @test(sake::guests knownfolders::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn nested(self) -> bool {
        matches!(self, Folder::AdminTools | Folder::CommonAdminTools | Folder::Burn)
    }

    /// 道筋を尋ねると覚える組: 自分の組と、[`Folder::LocalLow`] と [`Folder::SavedGames`] は文書の組。
    ///
    /// # 契約
    /// - 後: [`Folder::group`] か、それに [`PERSONAL`] を足したもの @kani(shell32_folder_errors) @test(sake::guests knownfolders::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u16)]
    pub(super) const fn marks(self) -> u16 {
        match self {
            Folder::LocalLow | Folder::SavedGames => self.group() | PERSONAL,
            _ => self.group(),
        }
    }
}
