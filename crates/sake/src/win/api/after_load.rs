//! 互換層の DLL を名前だけで初めて読み込んだ後の最後のエラー (kernel32 の `LoadLibraryA`)。

use super::Dll;
use crate::win::error::WinError;

/// 読み込んでいない DLL を名前だけで読み込んだ後の最後のエラー ([`Dll::error_after_load`])。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum AfterLoad {
    /// 変えない。
    Kept,
    /// この値にする。
    Set(WinError),
    /// user32 を一緒に読み込む DLL: user32 がまだなら ERROR_SXS_KEY_NOT_FOUND、読み込んであれば変えない。
    WithUser32,
}

impl AfterLoad {
    /// 読み込む前に user32 を読み込んであるか `user32` からの、書く最後のエラー (書かなければ `None`)。
    ///
    /// # 契約
    /// - 拒む: 変えないなら `None`
    /// - 後: 決まった値か、user32 がまだの `WithUser32` なら ERROR_SXS_KEY_NOT_FOUND @kani(load_error_with_user32) @test(sake::guests loaddx43::the_default_host_matches_windows) @test(sake::guests loaddx43u::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(Self, bool) -> Option<WinError>)]
    pub(in crate::win) const fn error(self, user32: bool) -> Option<WinError> {
        match self {
            AfterLoad::Kept => None,
            AfterLoad::Set(error) => Some(error),
            AfterLoad::WithUser32 => if user32 { None } else { Some(WinError::SXS_KEY_NOT_FOUND) },
        }
    }
}

impl Dll {
    /// 読み込んでいないこの DLL を名前だけで読み込んだ後の最後のエラー。Windows の msdmo と wtsapi32 は初期化の途中で
    /// ERROR_FILE_NOT_FOUND を、xinput1_4 は ERROR_SXS_KEY_NOT_FOUND を、dwrite は ERROR_INSUFFICIENT_BUFFER を残し (guest/smallload.golden、guest/wtsnotif.golden の load.error、guest/xinput.golden、guest/loaddw.golden・loaddwu.golden)、rpcrt4 と usp10 と
    /// xinput9_1_0 は変えず (guest/loadusp.golden の bare、guest/xinputoff.golden)、d3dx9 は
    /// 一緒に読み込む user32 がまだなら ERROR_SXS_KEY_NOT_FOUND (guest/loaddx35.golden・loaddx35u.golden)、他は 0 (guest/dynamic.golden)。
    ///
    /// # 契約
    /// - 後: rpcrt4 と usp10 と xinput9_1_0 は変えず、msdmo と wtsapi32 は ERROR_FILE_NOT_FOUND、xinput1_4 は ERROR_SXS_KEY_NOT_FOUND、dwrite は ERROR_INSUFFICIENT_BUFFER、d3dx9 は user32 しだい、他は ERROR_SUCCESS @test(sake::guests smallload::the_default_host_matches_windows) @test(sake::guests loaddw::the_default_host_matches_windows) @test(sake::guests loaddwu::the_default_host_matches_windows) @test(sake::guests xinput::the_default_host_matches_windows) @test(sake::guests xinputoff::the_default_host_matches_windows) @test(sake::guests loaddx35::the_default_host_matches_windows) @test(sake::guests loaddx35u::the_default_host_matches_windows) @test(sake::guests loadusp::the_default_host_matches_windows) @test(sake::guests wtsnotif::the_default_host_matches_windows) @test(sake::guests dynamic::the_default_host_matches_windows) @test(sake::guests d2dload::the_default_host_matches_windows)
    #[must_use]
    pub(in crate::win) const fn error_after_load(self) -> AfterLoad {
        match self {
            Dll::Rpcrt4 | Dll::Usp10 | Dll::Xinput9_1_0 => AfterLoad::Kept,
            Dll::Xinput1_4 => AfterLoad::Set(WinError::SXS_KEY_NOT_FOUND),
            Dll::D3dx9 => AfterLoad::WithUser32,
            Dll::Dwrite => AfterLoad::Set(WinError::INSUFFICIENT_BUFFER),
            Dll::Msdmo | Dll::Wtsapi32 => AfterLoad::Set(WinError::FILE_NOT_FOUND),
            Dll::Advapi32 | Dll::Appcore | Dll::Comctl32 | Dll::Crypt32 | Dll::D2d1 | Dll::D3d8 | Dll::D3d9 | Dll::Ddraw | Dll::Dinput | Dll::Dinput8 | Dll::Dnsapi | Dll::Dsound | Dll::Gdi32 | Dll::Gdiplus | Dll::Imagehlp | Dll::Imm32 | Dll::Kernel32 | Dll::Mpr | Dll::Msacm32 | Dll::Msvfw32 | Dll::Ole32
            | Dll::Oleaut32 | Dll::Quartz | Dll::Sake | Dll::Shell32 | Dll::Shlwapi | Dll::User32 | Dll::Uxtheme | Dll::Version | Dll::Winmm | Dll::Ws2_32 | Dll::Xinput1_3 => AfterLoad::Set(WinError::SUCCESS),
        }
    }

    /// 最後の読み込みを放したこの DLL が、終わりの処理で残す最後のエラー (変わらなければ `None`)。Windows の crypt32 は
    /// ERROR_INVALID_HANDLE を (guest/cryptload.golden の free.last)、msdmo と imagehlp は 0 を残し (guest/smallload.golden)、他は変えない
    /// (guest/dynamic.golden)。
    ///
    /// # 契約
    /// - 拒む: 最後のエラーを変えない DLL は `None`
    /// - 後: crypt32 は ERROR_INVALID_HANDLE、msdmo と imagehlp は ERROR_SUCCESS @test(sake::guests smallload::the_default_host_matches_windows) @test(sake::guests cryptload::the_default_host_matches_windows) @test(sake::guests dynamic::the_default_host_matches_windows)
    #[must_use]
    pub(in crate::win) const fn error_after_unload(self) -> Option<WinError> {
        if matches!(self, Dll::Crypt32) {
            Some(WinError::INVALID_HANDLE)
        } else if matches!(self, Dll::Imagehlp | Dll::Msdmo) {
            Some(WinError::SUCCESS)
        } else {
            None
        }
    }
}
