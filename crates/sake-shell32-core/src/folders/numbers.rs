//! CSIDL の番号と FOLDERID の GUID のフォルダー。

use super::Folder;

impl Folder {
    /// CSIDL の番号 (旗を除く) のフォルダー。
    ///
    /// # 契約
    /// - 拒む: 道筋を測っていない番号は `None`
    /// - 後: 番号のフォルダー @kani(shell32_folder_numbers) @test(sake::guests folderw::the_default_host_matches_windows) @test(sake::guests knownfolders::the_default_host_matches_windows)
    #[must_use]
    pub const fn of_csidl(csidl: u32) -> Option<Folder> {
        match csidl {
            0x00 | 0x10 => Some(Folder::Desktop),
            0x02 => Some(Folder::Programs),
            0x05 => Some(Folder::Documents),
            0x0B => Some(Folder::StartMenu),
            0x06 | 0x1F => Some(Folder::Favorites),
            0x07 | 0x1D => Some(Folder::Startup),
            0x08 => Some(Folder::Recent),
            0x09 => Some(Folder::SendTo),
            0x0D => Some(Folder::Music),
            0x0E => Some(Folder::Videos),
            0x13 => Some(Folder::NetworkShortcuts),
            0x14 => Some(Folder::Fonts),
            0x15 => Some(Folder::UserTemplates),
            0x16 => Some(Folder::CommonStartMenu),
            0x17 => Some(Folder::CommonPrograms),
            0x18 | 0x1E => Some(Folder::CommonStartup),
            0x19 => Some(Folder::CommonDesktop),
            0x1A => Some(Folder::Roaming),
            0x1B => Some(Folder::PrinterShortcuts),
            0x1C => Some(Folder::Local),
            0x20 => Some(Folder::InternetCache),
            0x21 => Some(Folder::Cookies),
            0x22 => Some(Folder::History),
            0x23 => Some(Folder::ProgramData),
            0x24 => Some(Folder::Windows),
            0x25 => Some(Folder::System),
            0x26 => Some(Folder::ProgramFiles),
            0x27 => Some(Folder::Pictures),
            0x28 => Some(Folder::Profile),
            0x29 => Some(Folder::SystemX86),
            0x2A => Some(Folder::ProgramFilesX86),
            0x2B => Some(Folder::CommonFiles),
            0x2C => Some(Folder::CommonFilesX86),
            0x2D => Some(Folder::CommonTemplates),
            0x2E => Some(Folder::CommonDocuments),
            0x2F => Some(Folder::CommonAdminTools),
            0x30 => Some(Folder::AdminTools),
            0x35 => Some(Folder::PublicMusic),
            0x36 => Some(Folder::PublicPictures),
            0x37 => Some(Folder::PublicVideos),
            0x38 => Some(Folder::Resources),
            0x3B => Some(Folder::Burn),
            _ => None,
        }
    }

    /// FOLDERID の GUID (四つの語) のフォルダー。
    ///
    /// # 契約
    /// - 拒む: 道筋を測っていない GUID は `None`
    /// - 後: GUID のフォルダー @test(sake::guests folderw::the_default_host_matches_windows) @test(sake::guests knownfolders::the_default_host_matches_windows)
    #[must_use]
    pub const fn of_id(id: [u32; 4]) -> Option<Folder> {
        match id {
            [0xA520_A1A4, 0x4FF6_1780, 0x7316_18BD, 0x16AF_C543] => Some(Folder::LocalLow),
            [0xFDD3_9AD0, 0x46AF_238F, 0x856C_B4AD, 0xC769_0348] => Some(Folder::Documents),
            [0x3EB6_85DB, 0x4CF6_65F9, 0xEFE3_3AA0, 0x3D9F_7265] => Some(Folder::Roaming),
            [0xF1B3_2785, 0x4FCF_6FBA, 0x8E7B_559D, 0x9170_157F] => Some(Folder::Local),
            [0x374D_E290, 0x4565_123F, 0xC439_6491, 0x7B46_5E92] => Some(Folder::Downloads),
            [0x4C5C_32FF, 0x43B0_BB9D, 0x722D_B4B5, 0xA4AA_4EE5] => Some(Folder::SavedGames),
            [0x33E2_8130, 0x4676_4E1E, 0x3998_5A83, 0xBBC3_3B5C] => Some(Folder::Pictures),
            [0x4BD8_D571, 0x48D3_6D19, 0x2242_97BE, 0x430E_0820] => Some(Folder::Music),
            [0x1898_9B1D, 0x455B_99B5, 0x7CAB_1C84, 0xFCDD_E474] => Some(Folder::Videos),
            [0xB4BF_CC3A, 0x424C_DB2C, 0xE97F_29B0, 0x41C6_879A] => Some(Folder::Desktop),
            [0x62AB_5D82, 0x4DC3_FDC1, 0x0D07_DDA9, 0x975D_491D] => Some(Folder::ProgramData),
            [0x5E6C_858F, 0x4760_0E22, 0x33EA_FE9A, 0x7371_B617] => Some(Folder::Profile),
            [0xF38B_F404, 0x42F2_1D43, 0xDE67_0593, 0x23FC_280B] => Some(Folder::Windows),
            [0xED48_24AF, 0x45A8_DCE4, 0x79FC_E281, 0x3436_0865] => Some(Folder::CommonDocuments),
            [0xFD22_8CB7, 0x4AE3_AE11, 0xF316_4C86, 0xFEB8_0A91] => Some(Folder::Fonts),
            [0x905E_63B6, 0x494E_C1BF, 0xB765_9CB2, 0x1AD2_D332] => Some(Folder::ProgramFiles),
            _ => None,
        }
    }

    /// 道筋の無い仮想のフォルダーの、ITEMIDLIST の項目の数: インターネット 1、コントロール パネル 2、プリンター 2、ごみ箱 1、近くの
    /// コンピューター 1。
    ///
    /// # 契約
    /// - 拒む: 仮想のフォルダーでない番号は `None`
    /// - 後: Windows が返す項目の数 @test(sake::guests knownfolders::the_default_host_matches_windows) @test(folders::tests::virtual_folders_have_no_path)
    #[must_use]
    pub const fn virtual_items(csidl: u32) -> Option<u8> {
        match csidl {
            0x01 | 0x0A | 0x3D => Some(1),
            0x03 | 0x04 => Some(2),
            _ => None,
        }
    }
}
