//! 特別なフォルダーの番号と道筋の表と、尋ねた後の最後のエラーの覚え (Windows 実機 guest/folderw.golden・guest/oncefolder*.golden・
//! guest/oncepairs.golden・guest/oncemarks.golden で測った)。

use sake_save::Save;

/// 尋ねた後の最後のエラー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    /// ERROR_SUCCESS。
    Success,
    /// ERROR_ALREADY_EXISTS。
    AlreadyExists,
    /// ERROR_NO_TOKEN。
    NoToken,
}

/// 道筋の分かっている特別なフォルダー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Folder {
    /// 文書。
    Documents,
    /// 機械をまたぐ利用者のデータ。
    Roaming,
    /// この機械の利用者のデータ。
    Local,
    /// 権限の低いプロセスの利用者のデータ。
    LocalLow,
    /// 利用者のフォルダー。
    Profile,
    /// 全員のデータ。
    ProgramData,
    /// Windows のフォルダー。
    Windows,
    /// Windows のシステムのフォルダー。
    System,
    /// Windows の 32 ビットのシステムのフォルダー。
    SystemX86,
    /// フォント。
    Fonts,
    /// 利用者のスタート メニュー。
    StartMenu,
    /// 利用者のスタート メニューのプログラム。
    Programs,
    /// 利用者のデスクトップ。
    Desktop,
    /// 全員のスタート メニュー。
    CommonStartMenu,
    /// 全員のスタート メニューのプログラム。
    CommonPrograms,
    /// 全員のスタートアップ。
    CommonStartup,
    /// 全員のデスクトップ。
    CommonDesktop,
    /// 全員のひな形。
    CommonTemplates,
    /// 全員の文書。
    CommonDocuments,
    /// アプリを入れる所 (このプロセスのビット数)。
    ProgramFiles,
    /// 32 ビットのアプリを入れる所。
    ProgramFilesX86,
    /// アプリが分け合うファイルの所 (このプロセスのビット数)。
    CommonFiles,
    /// 32 ビットのアプリが分け合うファイルの所。
    CommonFilesX86,
}

impl Folder {
    /// CSIDL の番号 (旗を除く) のフォルダー。
    ///
    /// # 契約
    /// - 拒む: 道筋を測っていない番号は `None`
    /// - 後: 番号のフォルダー @kani(shell32_folder_numbers) @test(sake::guests folderw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[must_use]
    pub const fn of_csidl(csidl: u32) -> Option<Folder> {
        match csidl {
            0x02 => Some(Folder::Programs),
            0x05 => Some(Folder::Documents),
            0x0B => Some(Folder::StartMenu),
            0x10 => Some(Folder::Desktop),
            0x14 => Some(Folder::Fonts),
            0x16 => Some(Folder::CommonStartMenu),
            0x17 => Some(Folder::CommonPrograms),
            0x18 => Some(Folder::CommonStartup),
            0x19 => Some(Folder::CommonDesktop),
            0x1A => Some(Folder::Roaming),
            0x1C => Some(Folder::Local),
            0x23 => Some(Folder::ProgramData),
            0x24 => Some(Folder::Windows),
            0x25 => Some(Folder::System),
            0x26 => Some(Folder::ProgramFiles),
            0x28 => Some(Folder::Profile),
            0x29 => Some(Folder::SystemX86),
            0x2A => Some(Folder::ProgramFilesX86),
            0x2B => Some(Folder::CommonFiles),
            0x2C => Some(Folder::CommonFilesX86),
            0x2D => Some(Folder::CommonTemplates),
            0x2E => Some(Folder::CommonDocuments),
            _ => None,
        }
    }

    /// FOLDERID の GUID (四つの語) のフォルダー。
    ///
    /// # 契約
    /// - 拒む: 道筋を測っていない GUID は `None`
    /// - 後: GUID のフォルダー @test(sake::guests folderw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: GUID はどの値でも (表を引くだけ)
    #[must_use]
    pub const fn of_id(id: [u32; 4]) -> Option<Folder> {
        match id {
            [0xA520_A1A4, 0x4FF6_1780, 0x7316_18BD, 0x16AF_C543] => Some(Folder::LocalLow),
            [0xFDD3_9AD0, 0x46AF_238F, 0x856C_B4AD, 0xC769_0348] => Some(Folder::Documents),
            [0x3EB6_85DB, 0x4CF6_65F9, 0xEFE3_3AA0, 0x3D9F_7265] => Some(Folder::Roaming),
            [0xF1B3_2785, 0x4FCF_6FBA, 0x8E7B_559D, 0x9170_157F] => Some(Folder::Local),
            _ => None,
        }
    }

    /// C: の根からの部分。
    ///
    /// # 契約
    /// - 後: 根からの部分 @test(sake::guests folderw::the_default_host_matches_windows)
    #[must_use]
    pub const fn parts(self) -> &'static [&'static str] {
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
            Folder::ProgramFiles | Folder::ProgramFilesX86 => &["Program Files (x86)"],
            Folder::CommonFiles | Folder::CommonFilesX86 => &["Program Files (x86)", "Common Files"],
        }
    }

    /// ITEMIDLIST の項目の名前にする、根からの部分。システムのフォルダーは名前空間では `System32` (guest/shpaths.golden の
    /// loc.path)。
    ///
    /// # 契約
    /// - 後: [`Folder::parts`] か、システムのフォルダーの名前空間の名前 @test(sake::guests shpaths::the_default_host_matches_windows)
    #[must_use]
    pub const fn listed(self) -> &'static [&'static str] {
        match self {
            Folder::System => &["Windows", "System32"],
            Folder::Documents | Folder::Roaming | Folder::Local | Folder::LocalLow | Folder::Profile | Folder::ProgramData | Folder::Windows
            | Folder::SystemX86 | Folder::Fonts | Folder::StartMenu | Folder::Programs | Folder::Desktop | Folder::CommonStartMenu
            | Folder::CommonPrograms | Folder::CommonStartup | Folder::CommonDesktop | Folder::CommonTemplates | Folder::CommonDocuments
            | Folder::ProgramFiles | Folder::ProgramFilesX86 | Folder::CommonFiles | Folder::CommonFilesX86 => self.parts(),
        }
    }

    /// 完全な道筋 (ASCII の字だけ)。
    ///
    /// # 契約
    /// - 後: `C:` に [`Folder::parts`] を `\` で足した道筋 @test(sake::guests krkrpaths::the_default_host_matches_windows)
    #[must_use]
    pub fn path(self) -> String {
        let mut path = String::from("C:");
        for part in self.parts() {
            path.push('\\');
            path.push_str(part);
        }
        path
    }

    /// 自分の組: 初めて尋ねたかを一緒に決めるフォルダーの印。
    ///
    /// # 契約
    /// - 後: 利用者のフォルダーと、全員のスタート メニューから文書までは [`PERSONAL`]。他はフォルダーごとの、一つの印 @kani(shell32_folder_errors) @test(sake::guests oncepairs::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 組の印は型ごとに決まる値 (証明は shell32_folder_errors)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u16)]
    const fn group(self) -> u16 {
        match self {
            Folder::ProgramData => 1,
            Folder::Windows => 1 << 1,
            Folder::System => 1 << 2,
            Folder::Profile => PROFILE,
            Folder::Documents | Folder::Roaming | Folder::Local | Folder::StartMenu | Folder::Programs | Folder::Desktop
            | Folder::CommonStartMenu | Folder::CommonPrograms | Folder::CommonStartup | Folder::CommonDesktop | Folder::CommonTemplates | Folder::CommonDocuments => PERSONAL,
            Folder::LocalLow => 1 << 5,
            Folder::SystemX86 => 1 << 6,
            Folder::Fonts => 1 << 7,
            Folder::ProgramFiles => 1 << 8,
            Folder::ProgramFilesX86 => 1 << 9,
            Folder::CommonFiles => 1 << 10,
            Folder::CommonFilesX86 => 1 << 11,
        }
    }

    /// 作る指定が、自分の組の他に覚えさせる組: 道筋の始まりのフォルダーのもの。
    ///
    /// # 契約
    /// - 後: 利用者のフォルダーは [`Folder::Profile`]、全員のスタート メニューとひな形は [`Folder::ProgramData`]、フォントは [`Folder::Windows`] の組。他は無い (0) @kani(shell32_folder_errors) @test(sake::guests oncemarks::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 組の印は型ごとに決まる値 (証明は shell32_folder_errors)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u16)]
    const fn base(self) -> u16 {
        match self {
            Folder::Documents | Folder::Roaming | Folder::Local | Folder::LocalLow | Folder::StartMenu | Folder::Programs | Folder::Desktop => PROFILE,
            Folder::CommonStartMenu | Folder::CommonPrograms | Folder::CommonStartup | Folder::CommonTemplates => Folder::ProgramData.group(),
            Folder::Fonts => Folder::Windows.group(),
            Folder::ProgramData | Folder::Windows | Folder::System | Folder::Profile | Folder::SystemX86 | Folder::CommonDesktop | Folder::CommonDocuments
            | Folder::ProgramFiles | Folder::ProgramFilesX86 | Folder::CommonFiles | Folder::CommonFilesX86 => 0,
        }
    }
}

/// 利用者のフォルダーの組。
const PROFILE: u16 = 1 << 3;
/// 文書などの、利用者と全員の置き換えられるフォルダーの組。
const PERSONAL: u16 = 1 << 4;
/// 全ての組。
const EVERY: u16 = 0x0FFF;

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
#[save(transparent)]
pub struct Lookups(u16);

impl Lookups {
    /// VerQueryValueA・W が、名前を版の情報の子の名前と比べた (guest/krkrpaths.golden。比べる子が無ければ変わらない、
    /// guest/oncefolderq.golden)。
    ///
    /// # 契約
    /// - 後: 文書と利用者のデータの組を尋ねたことになる @test(sake::guests krkrpaths::the_default_host_matches_windows)
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Lookups))]
    pub const fn names_compared(&mut self) {
        self.0 |= PERSONAL;
    }

    /// 動作 `shown` をした。
    ///
    /// # 契約
    /// - 後: 文書などの組、空の名前なら利用者のフォルダーの組も、見える名前を持つフォルダーなら全ての組を尋ねたことになる @kani(shell32_folder_errors) @test(sake::guests oncemarks::the_default_host_matches_windows)
    /// - 変える: self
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
    /// - 後: 作る指定なら ERROR_ALREADY_EXISTS、既定の道筋は 0。他は、フォルダーの組の初めの問い合わせなら 0、以後は ERROR_NO_TOKEN。尋ねた組 (LocalLow は文書の組も、作る指定なら [`Folder::base`] も) を覚える。既定の道筋で覚えるのは文書の組だけ @kani(shell32_folder_errors) @test(sake::guests folderw::the_default_host_matches_windows) @test(sake::guests oncefolderd::the_default_host_matches_windows) @test(sake::guests oncepairs::the_default_host_matches_windows) @test(sake::guests oncemarks::the_default_host_matches_windows)
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Lookups, Folder, Asked) -> Told)]
    pub const fn after(&mut self, folder: Folder, asked: Asked) -> Told {
        let first = self.0 & folder.group() == 0;
        let own = folder.group() | if matches!(folder, Folder::LocalLow) { PERSONAL } else { 0 };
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

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
