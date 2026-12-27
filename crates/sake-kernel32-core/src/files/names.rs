//! A 版のファイルの関数の名前のコードページ (kernel32 の `SetFileApisToOEM`・`SetFileApisToANSI`・`AreFileApisANSI`)。
//!
//! `SetFileApisToOEM` の後は、受け取る名前だけを OEM のコードページで読む。返す名前 (`FindFirstFileA`・`GetCurrentDirectoryA`・
//! `GetFullPathNameA`・`GetModuleFileNameA`・`GetTempFileNameA`) は ANSI のまま (Windows 実機 guest/oemnames.golden と guest/oemmore.golden)。
//! 受け取る側が [`NamePage`]、返す側が [`CodePage`] を取るので、取り違えはコンパイルの誤りになる。
//! 環境変数の値・コマンド行・shell32 と winmm の名前は、いつも ANSI。

use sake_save::Save;
use crate::codepage::CodePage;
use crate::word::{FALSE, TRUE};

/// 受け取る名前を読むコードページの種類 (プロセスごと。始めは ANSI)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum NameKind {
    /// 既定の ANSI コードページ。
    #[default]
    #[save(1)]
    Ansi,
    /// 既定の OEM コードページ。
    #[save(2)]
    Oem,
}

impl NameKind {
    /// `AreFileApisANSI` の答え。
    ///
    /// # 契約
    /// - 後: ANSI なら TRUE、OEM なら FALSE @kani(file_names_stay_ansi) @test(sake::guests sysmisc::the_default_host_matches_windows) @test(sake::guests oemnames::the_default_host_matches_windows)
    #[flux_rs::sig(fn(Self) -> u32{v: v <= 1})]
    #[must_use]
    pub const fn answer(self) -> u32 {
        match self {
            NameKind::Ansi => TRUE,
            NameKind::Oem => FALSE,
        }
    }
}

/// 受け取る名前のバイトを読むコードページ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NamePage {
    /// 地域の設定の ANSI コードページ。
    pub region: CodePage,
    /// どちらで読むか。
    pub kind: NameKind,
}

impl NamePage {
    /// いつも ANSI で読む名前。
    ///
    /// # 契約
    /// - 後: 地域の設定 `region` の ANSI コードページで読む @kani(file_names_stay_ansi)
    #[must_use]
    pub const fn ansi(region: CodePage) -> NamePage {
        NamePage { region, kind: NameKind::Ansi }
    }

    /// 返す名前のコードページ。
    ///
    /// # 契約
    /// - 後: どちらで読んでも、地域の設定の ANSI コードページ @kani(file_names_stay_ansi) @test(sake::guests oemnames::the_default_host_matches_windows)
    #[must_use]
    pub const fn answers(self) -> CodePage {
        self.region
    }

    /// 名前を読む文字の表。
    ///
    /// # 契約
    /// - 後: 日本語の設定はどちらも 932、西欧の設定は ANSI が 1252、OEM が 437 @kani(file_names_stay_ansi) @test(sake::guests oemnames::the_default_host_matches_windows)
    #[must_use]
    pub const fn letters(self) -> Letters {
        match (self.region, self.kind) {
            (CodePage::Japanese, NameKind::Ansi | NameKind::Oem) => Letters::Japanese,
            (CodePage::Western, NameKind::Ansi) => Letters::Western,
            (CodePage::Western, NameKind::Oem) => Letters::Oem437,
        }
    }
}

/// 名前のバイトを読む表。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Letters {
    /// 932。
    Japanese,
    /// 1252。
    Western,
    /// 437。
    Oem437,
}

#[cfg(kani)]
mod proofs;
