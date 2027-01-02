//! 動作ごとに読み込まれる DLL の表。

use super::Deed;

impl Deed {
    /// 動作の後に読み込まれている DLL。
    ///
    /// # 契約
    /// - 後: 808 で測った集まり @test(sake::guests procmods::the_default_host_matches_windows) @test(sake::guests deedmods::the_default_host_matches_windows) @test(sake::guests spimods::the_default_host_matches_windows) @test(sake::guests delaymods::the_default_host_matches_windows)
    #[must_use]
    pub const fn loads(self) -> &'static [&'static str] {
        match self {
            Deed::Window => &["combase", "msctf", "msvcrt", "rpcrt4", "ucrtbase", "uxtheme"],
            Deed::Show => &["bcryptprimitives", "kernel.appcore", "oleacc", "oleaut32", "sechost", "textinputframework"],
            Deed::SingleApartment => &["bcryptprimitives", "kernel.appcore", "msvcrt", "uxtheme"],
            Deed::MultiApartment => &["bcryptprimitives", "kernel.appcore", "msvcrt"],
            Deed::Factory => &["bcryptprimitives", "cfgmgr32", "combase", "crypt32", "directxdatabasehelper", "dxcore", "kernel.appcore", "msvcrt"],
            Deed::Device => &[
                "bcryptprimitives", "cfgmgr32", "combase", "crypt32", "d3d10warp", "directxdatabasehelper", "dxcore", "kernel.appcore", "msvcrt",
                "uxtheme",
            ],
            Deed::Socket => &["mswsock"],
            Deed::Metrics => &["combase", "rpcrt4", "uxtheme"],
            Deed::Notice => &["cfgmgr32", "sechost"],
            Deed::FolderPath => &["advapi32", "combase", "msvcrt", "rpcrt4", "sechost", "shcore", "shlwapi", "windows.storage"],
            Deed::FolderList => &[
                "advapi32", "bcryptprimitives", "cfgmgr32", "clbcatq", "combase", "kernel.appcore", "msvcrt", "ole32", "oleaut32",
                "profapi", "propsys", "rpcrt4", "sechost", "shcore", "shlwapi", "sspicli", "uxtheme", "virtdisk", "windows.storage",
            ],
            Deed::ShellMalloc => &["advapi32", "combase", "msvcrt", "rpcrt4", "sechost", "windows.storage"],
            Deed::CommandLine => &["shcore"],
            Deed::UserName => &["sspicli"],
            Deed::Guid | Deed::RandomProvider => &["bcryptprimitives"],
            Deed::Proxy => &["dhcpcsvc", "dhcpcsvc6", "iphlpapi", "nsi", "rpcrt4"],
            Deed::WaveDevices => &[
                "audioses", "avrt", "bcryptprimitives", "cfgmgr32", "combase", "devobj", "midimap", "mmdevapi", "msacm32", "msacm32.drv",
                "msvcp_win", "rpcrt4", "sechost", "shcore", "wdmaud.drv", "wdmaud2.drv", "winmmbase",
            ],
            Deed::Joystick => &[
                "advapi32", "bcryptprimitives", "cfgmgr32", "combase", "coremessaging", "crypt32", "cryptbase", "devobj", "dinput",
                "gdi32", "gdi32full", "hid", "imm32", "inputhost", "kernel.appcore", "msasn1", "msvcp_win", "msvcrt", "rpcrt4", "sechost",
                "setupapi", "user32", "uxtheme", "win32u", "wintrust",
            ],
            Deed::ClassSearch => &["clbcatq", "combase", "msvcrt", "rpcrt4", "ucrtbase"],
            Deed::WmiLocator => &["msvcrt", "wbemcomn", "wbemprox"],
            Deed::WmiConnection => &["combase", "fastprox", "msvcrt", "rpcrt4", "ucrtbase", "wbemcomn", "wbemsvc"],
            Deed::Antimalware => &["amsi", "msvcrt", "rpcrt4"],
            Deed::SoundEnumerator => &["cfgmgr32", "devobj", "mmdevapi"],
            Deed::SoundClient => &["audioses", "sechost", "shcore"],
            Deed::SoundMix => &["resourcepolicyclient"],
            Deed::SoundPrepare => &["powrprof", "umpdc"],
            Deed::CryptProvider => &["bcryptprimitives", "cryptbase", "cryptsp", "rsaenh"],
            Deed::SoundClass => &[
                "advapi32", "cfgmgr32", "combase", "dsound", "msdmo", "msvcp_win", "msvcrt", "oleaut32", "powrprof", "resampledmo", "rpcrt4",
                "sechost", "shcore", "ucrtbase", "umpdc", "winmmbase",
            ],
            Deed::GraphClass => &[
                "advapi32", "bcrypt", "combase", "gdi32", "gdi32full", "imm32", "mfperfhelper", "msctf", "msvcp_win", "msvcrt", "ole32",
                "oleaut32", "quartz", "rpcrt4", "sechost", "shcore", "shlwapi", "ucrtbase", "user32", "win32u", "winmm", "ws2_32",
            ],
            Deed::SoundDevice => &[
                "advapi32", "audioses", "bcryptprimitives", "cfgmgr32", "clbcatq", "combase", "devobj", "dsound", "gdi32", "gdi32full",
                "imm32", "kernel.appcore", "mmdevapi", "msdmo", "msvcp_win", "msvcrt", "oleaut32", "powrprof", "resampledmo",
                "resourcepolicyclient", "rpcrt4", "sechost", "shcore", "ucrtbase", "umpdc", "user32", "win32u", "winmmbase",
            ],
            Deed::CharacterWalk | Deed::ImagingBitmap => &["gdi32", "gdi32full", "imm32", "msvcp_win", "ucrtbase", "user32", "win32u"],
            Deed::MemoryStream => &["combase", "rpcrt4", "shcore", "ucrtbase"],
            Deed::FileTitle => &["ole32", "oleaut32", "propsys", "windows.storage"],
            Deed::ImagingClass => &["combase", "rpcrt4", "ucrtbase", "windowscodecs"],
            Deed::ImagingGif | Deed::ImagingBlock => &["combase", "msvcp_win", "oleaut32", "rpcrt4", "ucrtbase"],
            Deed::ImagingExtension => &["combase", "msvcp_win", "oleaut32", "rpcrt4", "ucrtbase", "windowscodecs", "windowscodecsext"],
            Deed::ImagingPhoto => &["combase", "msvcp_win", "photometadatahandler", "propsys", "rpcrt4", "shcore", "ucrtbase", "windowscodecs"],
            Deed::ImagingInk => &[
                "combase", "icm32", "mscms", "msvcp_win", "msvcrt", "oleaut32", "rpcrt4", "ucrtbase", "windowscodecs", "windowscodecsext",
            ],
            Deed::XaudioClass => &[
                "advapi32", "combase", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "ole32", "rpcrt4", "sechost", "ucrtbase", "user32",
                "win32u", "winmm", "xaudio2_7",
            ],
            Deed::TrustUnsigned => &["bcryptprimitives", "cryptbase", "cryptsp", "imagehlp", "rsaenh"],
            Deed::TrustSigned => &[
                "advapi32", "bcrypt", "bcryptprimitives", "cryptbase", "cryptnet", "cryptsp", "gdi32", "imagehlp", "ole32",
                "rsaenh", "sechost", "user32",
            ],
            Deed::TrustAccepted => &[
                "advapi32", "bcrypt", "bcryptprimitives", "cryptbase", "cryptnet", "cryptsp", "imagehlp", "rsaenh", "sechost",
            ],
            Deed::ManifestClass => &[
                "advapi32", "comctl32", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "rpcrt4", "sechost", "ucrtbase", "user32", "win32u",
            ],
            Deed::Unmeasured => &[],
        }
    }
}
