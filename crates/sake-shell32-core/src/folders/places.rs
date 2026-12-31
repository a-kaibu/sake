//! フォルダーの道筋。

use sake_winapi::word::Word;

use super::Folder;

impl Folder {
    /// C: の根からの部分。このプロセスのビット数の Program Files と Common Files は `word` で決まる (guest/x64shpaths.golden)。
    ///
    /// # 契約
    /// - 後: 根からの部分 @test(sake::guests folderw::the_default_host_matches_windows) @test(sake::guests x64shpaths::the_default_host_matches_windows)
    #[must_use]
    pub const fn parts(self, word: Word) -> &'static [&'static str] {
        match self {
            Folder::Documents => &["Users", "sake", "Documents"],
            Folder::Roaming => &["Users", "sake", "AppData", "Roaming"],
            Folder::Local => &["Users", "sake", "AppData", "Local"],
            Folder::LocalLow => &["Users", "sake", "AppData", "LocalLow"],
            Folder::Profile => &["Users", "sake"],
            Folder::ProgramData => &["ProgramData"],
            Folder::Windows => &["Windows"],
            Folder::System => &["Windows", "system32"],
            Folder::SystemX86 => &["Windows", "SysWOW64"],
            Folder::Fonts => &["Windows", "Fonts"],
            Folder::StartMenu => &["Users", "sake", "AppData", "Roaming", "Microsoft", "Windows", "Start Menu"],
            Folder::Programs => &["Users", "sake", "AppData", "Roaming", "Microsoft", "Windows", "Start Menu", "Programs"],
            Folder::Desktop => &["Users", "sake", "Desktop"],
            Folder::CommonStartMenu => &["ProgramData", "Microsoft", "Windows", "Start Menu"],
            Folder::CommonPrograms => &["ProgramData", "Microsoft", "Windows", "Start Menu", "Programs"],
            Folder::CommonStartup => &["ProgramData", "Microsoft", "Windows", "Start Menu", "Programs", "Startup"],
            Folder::CommonDesktop => &["Users", "Public", "Desktop"],
            Folder::CommonTemplates => &["ProgramData", "Microsoft", "Windows", "Templates"],
            Folder::CommonDocuments => &["Users", "Public", "Documents"],
            Folder::ProgramFiles => match word {
                Word::Narrow => &["Program Files (x86)"],
                Word::Wide => &["Program Files"],
            },
            Folder::CommonFiles => match word {
                Word::Narrow => &["Program Files (x86)", "Common Files"],
                Word::Wide => &["Program Files", "Common Files"],
            },
            Folder::ProgramFilesX86 => &["Program Files (x86)"],
            Folder::CommonFilesX86 => &["Program Files (x86)", "Common Files"],
            Folder::Favorites => &["Users", "sake", "Favorites"],
            Folder::Startup => &["Users", "sake", "AppData", "Roaming", "Microsoft", "Windows", "Start Menu", "Programs", "Startup"],
            Folder::Recent => &["Users", "sake", "AppData", "Roaming", "Microsoft", "Windows", "Recent"],
            Folder::SendTo => &["Users", "sake", "AppData", "Roaming", "Microsoft", "Windows", "SendTo"],
            Folder::Music => &["Users", "sake", "Music"],
            Folder::Videos => &["Users", "sake", "Videos"],
            Folder::Pictures => &["Users", "sake", "Pictures"],
            Folder::Downloads => &["Users", "sake", "Downloads"],
            Folder::SavedGames => &["Users", "sake", "Saved Games"],
            Folder::NetworkShortcuts => &["Users", "sake", "AppData", "Roaming", "Microsoft", "Windows", "Network Shortcuts"],
            Folder::PrinterShortcuts => &["Users", "sake", "AppData", "Roaming", "Microsoft", "Windows", "Printer Shortcuts"],
            Folder::UserTemplates => &["Users", "sake", "AppData", "Roaming", "Microsoft", "Windows", "Templates"],
            Folder::InternetCache => &["Users", "sake", "AppData", "Local", "Microsoft", "Windows", "INetCache"],
            Folder::Cookies => &["Users", "sake", "AppData", "Local", "Microsoft", "Windows", "INetCookies"],
            Folder::History => &["Users", "sake", "AppData", "Local", "Microsoft", "Windows", "History"],
            Folder::AdminTools => &["Users", "sake", "AppData", "Roaming", "Microsoft", "Windows", "Start Menu", "Programs", "Administrative Tools"],
            Folder::CommonAdminTools => &["ProgramData", "Microsoft", "Windows", "Start Menu", "Programs", "Administrative Tools"],
            Folder::Burn => &["Users", "sake", "AppData", "Local", "Microsoft", "Windows", "Burn", "Burn"],
            Folder::PublicMusic => &["Users", "Public", "Music"],
            Folder::PublicPictures => &["Users", "Public", "Pictures"],
            Folder::PublicVideos => &["Users", "Public", "Videos"],
            Folder::Resources => &["Windows", "resources"],
        }
    }

    /// ITEMIDLIST の項目の名前にする、根からの部分。システムのフォルダーは名前空間では `System32` (guest/shpaths.golden の
    /// loc.path)。
    ///
    /// # 契約
    /// - 後: [`Folder::parts`] か、システムのフォルダーの名前空間の名前 @test(sake::guests shpaths::the_default_host_matches_windows)
    #[must_use]
    pub const fn listed(self, word: Word) -> &'static [&'static str] {
        match self {
            Folder::System => &["Windows", "System32"],
            _ => self.parts(word),
        }
    }

    /// 既定の道筋 (SHGFP_TYPE_DEFAULT): スタートアップの二つは最後の部分が `StartUp` で、他は [`Folder::path`]。
    ///
    /// # 契約
    /// - 後: 既定の道筋 @test(sake::guests knownfolders::the_default_host_matches_windows) @test(folders::tests::only_startup_differs_by_default)
    #[must_use]
    pub fn default_path(self, word: Word) -> String {
        let path = self.path(word);
        match self {
            Folder::Startup | Folder::CommonStartup => path.replace("\\Startup", "\\StartUp"),
            _ => path,
        }
    }

    /// 完全な道筋 (ASCII の字だけ)。
    ///
    /// # 契約
    /// - 後: `C:` に [`Folder::parts`] を `\` で足した道筋 @test(sake::guests krkrpaths::the_default_host_matches_windows)
    #[must_use]
    pub fn path(self, word: Word) -> String {
        let mut path = String::from("C:");
        for part in self.parts(word) {
            path.push('\\');
            path.push_str(part);
        }
        path
    }
}
