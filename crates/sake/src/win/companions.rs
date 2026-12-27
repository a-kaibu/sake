//! 一緒に読み込まれる DLL: 表の DLL を読み込むか、決まった動作をした後に、Windows で読み込まれている DLL の集まり。
//!
//! 808 で、DLL を一つだけ読み込む新しいプロセスと、動作の一つずつの新しいプロセスの EnumProcessModules を測った
//! (docs/measured/psapi.md)。幾つも読み込んだプロセスの集まりは、それぞれの集まりの和だった。

use sake_kernel32_core::counts::Without;
use sake_save::Save;
use sake_ordered::BTreeSet;

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::Kernel32Case;
use crate::win::kernel32::dynamic::resident;
use crate::win::kernel32::library::module_stem;
use crate::win::{Env, Windows};

/// 一覧の、実行ファイルの次の三つ (実機でいつもこの順)。
const FIRST: [&str; 3] = ["ntdll", "kernel32", "kernelbase"];

/// 表の DLL と、それを読み込むと一緒に読み込まれる DLL (どちらも ".dll" を外した小文字。名前の順。どのプロセスにもある ntdll・kernel32・
/// kernelbase は書かない)。
static CLOSURES: &[(&str, &[&str])] = &[
    ("advapi32", &["msvcrt", "rpcrt4", "sechost"]),
    ("amstream", &[
        "advapi32", "combase", "crypt32", "dciman32", "ddraw", "dxcore", "dxgi", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt",
        "ole32", "oleaut32", "powrprof", "rpcrt4", "sechost", "ucrtbase", "umpdc", "user32", "win32u",
    ]),
    ("avifil32", &[
        "advapi32", "combase", "comctl32", "gdi32", "gdi32full", "imm32", "msacm32", "msvcp_win", "msvcrt", "msvfw32", "ole32", "rpcrt4",
        "sechost", "shell32", "ucrtbase", "user32", "win32u", "winmm",
    ]),
    ("avrt", &["sechost"]),
    ("bcrypt", &["sechost"]),
    ("bcryptprimitives", &[]),
    ("cabinet", &["ucrtbase"]),
    ("combase", &["rpcrt4", "ucrtbase"]),
    ("comctl32", &["advapi32", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "rpcrt4", "sechost", "ucrtbase", "user32", "win32u"]),
    ("comdlg32", &[
        "advapi32", "combase", "comctl32", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "rpcrt4", "sechost", "shcore", "shell32",
        "shlwapi", "ucrtbase", "user32", "win32u",
    ]),
    ("crypt32", &["ucrtbase"]),
    ("cryptbase", &[]),
    ("cryptsp", &[]),
    ("d2d1", &["msvcrt"]),
    ("d3d10", &["d3d10core", "d3d11", "dxgi", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "powrprof", "rpcrt4", "ucrtbase", "umpdc", "user32", "win32u"]),
    ("d3d10_1", &["d3d10_1core", "d3d11", "dxgi", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "powrprof", "rpcrt4", "ucrtbase", "umpdc", "user32", "win32u"]),
    ("d3d11", &["dxgi", "gdi32", "gdi32full", "imm32", "msvcp_win", "powrprof", "rpcrt4", "ucrtbase", "umpdc", "user32", "win32u"]),
    ("d3d12", &["msvcp_win", "ucrtbase"]),
    ("d3d8", &[
        "advapi32", "combase", "crypt32", "d3d8thk", "dwmapi", "dxcore", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "rpcrt4",
        "sechost", "ucrtbase", "user32", "win32u",
    ]),
    ("d3d9", &[
        "combase", "crypt32", "dwmapi", "dxcore", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "rpcrt4", "sechost", "ucrtbase",
        "user32", "version", "win32u",
    ]),
    ("d3dcompiler_47", &["cryptsp", "msvcp_win", "rpcrt4", "ucrtbase"]),
    ("d3dx9_35", &["advapi32", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "rpcrt4", "sechost", "ucrtbase", "user32", "win32u"]),
    ("d3dx9_43", &["advapi32", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "rpcrt4", "sechost", "ucrtbase", "user32", "win32u"]),
    ("dbghelp", &["combase", "msvcp_win", "oleaut32", "rpcrt4", "ucrtbase"]),
    ("ddraw", &[
        "crypt32", "dciman32", "dxcore", "dxgi", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "powrprof", "rpcrt4", "ucrtbase",
        "umpdc", "user32", "win32u",
    ]),
    ("dinput", &[
        "advapi32", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "rpcrt4", "sechost", "ucrtbase", "user32", "win32u", "winmm",
    ]),
    ("dinput8", &["advapi32", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "rpcrt4", "sechost", "ucrtbase", "user32", "win32u"]),
    ("dnsapi", &["dsparse", "iphlpapi", "msvcrt", "nsi", "rpcrt4", "sechost", "ucrtbase"]),
    ("dsound", &[
        "advapi32", "cfgmgr32", "combase", "msdmo", "msvcp_win", "msvcrt", "oleaut32", "powrprof", "resampledmo", "rpcrt4", "sechost",
        "shcore", "ucrtbase", "umpdc", "winmmbase",
    ]),
    ("dwmapi", &["combase", "gdi32", "gdi32full", "imm32", "msvcp_win", "rpcrt4", "ucrtbase", "user32", "win32u"]),
    ("dwrite", &["bcryptprimitives", "msvcp_win", "rpcrt4", "ucrtbase"]),
    ("dxgi", &["gdi32", "gdi32full", "imm32", "msvcp_win", "powrprof", "rpcrt4", "ucrtbase", "umpdc", "user32", "win32u"]),
    ("gdi32", &["gdi32full", "imm32", "msvcp_win", "ucrtbase", "user32", "win32u"]),
    ("gdiplus", &["combase", "gdi32", "gdi32full", "imm32", "msvcp_win", "rpcrt4", "ucrtbase", "user32", "win32u"]),
    ("glu32", &[
        "advapi32", "combase", "dxcore", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "opengl32", "rpcrt4", "sechost",
        "ucrtbase", "user32", "win32u",
    ]),
    ("hid", &["msvcrt"]),
    ("imagehlp", &["ucrtbase"]),
    ("imm32", &["gdi32", "gdi32full", "msvcp_win", "ucrtbase", "user32", "win32u"]),
    ("iphlpapi", &["ucrtbase"]),
    ("kernel.appcore", &["msvcrt"]),
    ("ksproxy.ax", &[
        "advapi32", "combase", "crypt32", "d3d9", "dwmapi", "dxcore", "gdi32", "gdi32full", "imm32", "ksuser", "msvcp_win", "msvcrt",
        "ole32", "oleaut32", "rpcrt4", "sechost", "setupapi", "shcore", "ucrtbase", "user32", "version", "win32u",
    ]),
    ("ksuser", &["combase", "rpcrt4", "sechost", "ucrtbase"]),
    ("mfplat", &["bcryptprimitives", "combase", "msvcp_win", "rpcrt4", "rtworkq", "shcore", "ucrtbase"]),
    ("mpr", &[]),
    ("msacm32", &["ucrtbase"]),
    ("msdmo", &["advapi32", "combase", "msvcrt", "rpcrt4", "sechost", "ucrtbase"]),
    ("msimg32", &["gdi32", "gdi32full", "imm32", "msvcp_win", "ucrtbase", "user32", "win32u"]),
    ("msvcrt", &[]),
    ("msvfw32", &[
        "advapi32", "comctl32", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "rpcrt4", "sechost", "shell32", "ucrtbase",
        "user32", "win32u", "winmm",
    ]),
    ("mswsock", &["rpcrt4", "ucrtbase", "ws2_32"]),
    ("ncrypt", &["ntasn1", "sechost"]),
    ("netapi32", &["msvcrt"]),
    ("ole32", &["combase", "gdi32", "gdi32full", "imm32", "msvcp_win", "rpcrt4", "ucrtbase", "user32", "win32u"]),
    ("oleaut32", &["combase", "msvcp_win", "rpcrt4", "ucrtbase"]),
    ("oledlg", &[
        "advapi32", "combase", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "ole32", "rpcrt4", "sechost", "ucrtbase", "user32",
        "win32u",
    ]),
    ("olepro32", &[
        "advapi32", "combase", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "ole32", "oleaut32", "rpcrt4", "sechost", "ucrtbase",
        "user32", "win32u",
    ]),
    ("opengl32", &[
        "advapi32", "combase", "dxcore", "gdi32", "gdi32full", "glu32", "imm32", "msvcp_win", "msvcrt", "rpcrt4", "sechost",
        "ucrtbase", "user32", "win32u",
    ]),
    ("psapi", &[]),
    ("quartz", &[
        "advapi32", "bcrypt", "combase", "gdi32", "gdi32full", "imm32", "mfperfhelper", "msvcp_win", "msvcrt", "ole32", "oleaut32",
        "rpcrt4", "sechost", "shcore", "shlwapi", "ucrtbase", "user32", "win32u", "winmm", "ws2_32",
    ]),
    ("riched20", &[
        "advapi32", "gdi32", "gdi32full", "imm32", "msls31", "msvcp_win", "msvcrt", "rpcrt4", "sechost", "ucrtbase", "user32", "usp10",
        "win32u",
    ]),
    ("riched32", &[
        "advapi32", "gdi32", "gdi32full", "imm32", "msls31", "msvcp_win", "msvcrt", "riched20", "rpcrt4", "sechost", "ucrtbase", "user32",
        "usp10", "win32u",
    ]),
    ("rpcrt4", &[]),
    ("rsaenh", &[]),
    ("setupapi", &["msvcrt"]),
    ("shcore", &["ucrtbase"]),
    ("shell32", &["gdi32", "gdi32full", "imm32", "msvcp_win", "ucrtbase", "user32", "win32u"]),
    ("shlwapi", &["ucrtbase"]),
    ("urlmon", &[
        "advapi32", "combase", "gdi32", "gdi32full", "iertutil", "imm32", "msvcp_win", "msvcrt", "netutils", "rpcrt4", "sechost", "shell32",
        "srvcli", "ucrtbase", "user32", "win32u", "windows.storage",
    ]),
    ("user32", &["gdi32", "gdi32full", "imm32", "msvcp_win", "ucrtbase", "win32u"]),
    ("usp10", &[]),
    ("uxtheme", &["combase", "gdi32", "gdi32full", "imm32", "msvcp_win", "rpcrt4", "ucrtbase", "user32", "win32u"]),
    ("version", &["msvcrt"]),
    ("wbemcomn", &["msvcrt"]),
    ("windowscodecs", &["combase", "rpcrt4", "ucrtbase"]),
    ("winhttp", &["sechost", "ucrtbase"]),
    ("wininet", &["ucrtbase"]),
    ("winmm", &["ucrtbase"]),
    ("winspool.drv", &["cfgmgr32", "combase", "rpcrt4", "shcore", "ucrtbase"]),
    ("wintrust", &["crypt32", "msasn1", "msvcrt", "rpcrt4", "ucrtbase"]),
    ("ws2_32", &["rpcrt4", "ucrtbase"]),
    ("wsock32", &["msvcrt", "rpcrt4", "ucrtbase", "ws2_32"]),
    ("wtsapi32", &["combase", "crypt32", "msvcrt", "rpcrt4", "sspicli", "ucrtbase"]),
    ("x3daudio1_7", &["gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "ucrtbase", "user32", "win32u"]),
    ("xaudio2_7", &[
        "advapi32", "combase", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "ole32", "rpcrt4", "sechost", "ucrtbase", "user32",
        "win32u", "winmm",
    ]),
    ("xaudio2_8", &[]),
    ("xaudio2_9", &["avrt", "combase", "mmdevapi", "msvcp_win", "rpcrt4", "sechost", "shcore", "ucrtbase"]),
    ("xinput1_3", &["advapi32", "msvcrt", "rpcrt4", "sechost", "setupapi"]),
    ("xinput1_4", &["cfgmgr32", "combase", "devobj", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "rpcrt4", "ucrtbase", "user32", "win32u"]),
    ("xinput9_1_0", &["msvcrt"]),
];

/// DLL を読み込む動作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Deed {
    /// ウィンドウを作った。
    Window,
    /// ウィンドウを見せた。
    Show,
    /// COM を一本のスレッドのアパートメントで初期化した。
    SingleApartment,
    /// COM を複数のスレッドのアパートメントで初期化した。
    MultiApartment,
    /// DXGI の工場を作った。
    Factory,
    /// Direct3D 11 の装置を作った。
    Device,
    /// ソケットを作った。
    Socket,
    /// GetSystemMetrics か、同じ DLL を読み込む ImageList_Read (guest/deedmods.golden) か SystemParametersInfoA (guest/spimods.golden) を呼んだ。
    Metrics,
    /// RegisterDeviceNotificationW を呼んだ。
    Notice,
    /// 特別なフォルダのパスを尋ねた。
    FolderPath,
    /// 特別なフォルダの ID の並びを作った。
    FolderList,
    /// SHGetMalloc か、同じ DLL を読み込む DragAcceptFiles を呼んだ (guest/deedmods.golden)。
    ShellMalloc,
    /// CommandLineToArgvW を呼んだ。
    CommandLine,
    /// 利用者の名前を尋ねた。
    UserName,
    /// CoCreateGuid を呼んだ。
    Guid,
    /// WinHTTP で利用者のプロキシの設定を尋ねた。
    Proxy,
    /// waveOut・waveIn・mixer の装置の数を尋ねた。
    WaveDevices,
    /// joyGetPosEx を呼んだ。
    Joystick,
    /// 登録されたクラスを探した。
    ClassSearch,
    /// WMI の場所を探す物を作った (最後の CoUninitialize が降ろす)。
    WmiLocator,
    /// WMI の名前の空間へつないだ (最後の CoUninitialize が降ろす)。
    WmiConnection,
    /// AMSI を用意した (sake の機械にはマルウェア対策の提供者が登録されていない)。
    Antimalware,
    /// 音の終端を列挙する物を作った。
    SoundEnumerator,
    /// 音の終端のクライアントを作った。
    SoundClient,
    /// 音の終端の混ぜる形式を尋ねた。
    SoundMix,
    /// 音の終端のクライアントを用意した。
    SoundPrepare,
    /// 暗号のサービスの提供者を取った。
    CryptProvider,
    /// COM のクラスで DirectSound か DirectSound8 を作った (最後の CoUninitialize の後も残る)。
    SoundClass,
    /// COM のクラスでフィルタグラフを作った (最後の CoUninitialize の後に別のスレッドが降ろす)。
    GraphClass,
    /// DirectSoundCreate か DirectSoundCreate8 を呼んだ。
    SoundDevice,
    /// shlwapi の A の関数で文字列の字を歩いた (guest/delaymods.golden)。
    CharacterWalk,
    /// SHCreateMemStream を呼んだ (guest/delaymods.golden)。
    MemoryStream,
    /// GetFileTitle を空でない道筋で呼んだ (guest/delaymods.golden)。
    FileTitle,
    /// COM のクラスで WIC の工場を作った (プロセスの最後の CoUninitialize が降ろす)。
    ImagingClass,
    /// WIC で GIF のデコーダーを作った ([`Deed::ImagingClass`] と一緒に降りる)。
    ImagingGif,
    /// WIC で覚え書きの塊を渡した (降りない)。
    ImagingBlock,
    /// WIC で XMP の塊を渡したか、CMYK と他の形式の変換ができるかを尋ねた (windowscodecs も降りなくなる)。
    ImagingExtension,
    /// WIC で、`/` で始まらない名前を絵の覚え書きに尋ねた (windowscodecs も降りなくなる)。
    ImagingPhoto,
    /// WIC で CMYK と他の形式の間を変換した。
    ImagingInk,
    /// WIC のビットマップの画素を読んだ。
    ImagingBitmap,
    /// bcrypt の乱数の提供者を開いたか、既定の乱数を引いた (guest/bcryptrng.golden)。
    RandomProvider,
    /// COM のクラスで XAudio2 2.7 を作った (guest/loadx27.golden の読み込む集まりと同じ)。
    XaudioClass,
    /// 署名の合わないファイルを WinVerifyTrust で調べた (guest/wintrust.golden の after_plain の行)。
    TrustUnsigned,
    /// 署名の合うファイルを WinVerifyTrust で調べ、信頼できなかった (guest/wintrust.golden の after の行)。
    TrustSigned,
    /// 信頼できる署名のファイルを WinVerifyTrust で調べた (docs/measured/wintrust.md の信頼できる署名の節)。
    TrustAccepted,
    /// 何を読み込むかを測っていない、DLL を読み込む関数を呼んだ。
    Unmeasured,
    /// Common-Controls 6 の manifest のプロセスが、comctl32 を import せずにダイアログでそのクラスのコントロールを作った (guest/progcc6.golden の after)。
    ManifestClass,
}

impl Deed {
    /// 全ての動作。
    const ALL: [Deed; 47] = [
        Deed::Window, Deed::Show, Deed::SingleApartment, Deed::MultiApartment, Deed::Factory, Deed::Device, Deed::Socket,
        Deed::Metrics, Deed::Notice, Deed::FolderPath, Deed::FolderList, Deed::ShellMalloc, Deed::CommandLine,
        Deed::UserName, Deed::Guid, Deed::Proxy, Deed::WaveDevices, Deed::Joystick, Deed::ClassSearch, Deed::WmiLocator, Deed::WmiConnection, Deed::Antimalware,
        Deed::SoundEnumerator, Deed::SoundClient, Deed::SoundMix, Deed::SoundPrepare, Deed::CryptProvider, Deed::SoundClass, Deed::GraphClass,
        Deed::SoundDevice, Deed::CharacterWalk, Deed::MemoryStream, Deed::FileTitle, Deed::ImagingClass, Deed::ImagingGif, Deed::ImagingBlock, Deed::ImagingExtension, Deed::ImagingPhoto, Deed::ImagingInk,
        Deed::ImagingBitmap, Deed::RandomProvider, Deed::XaudioClass, Deed::TrustUnsigned, Deed::TrustSigned, Deed::TrustAccepted, Deed::Unmeasured, Deed::ManifestClass,
    ];

    /// 動作の印のビット。
    ///
    /// # 契約
    /// - 後: 動作ごとに違う一つのビット @kani(companion_deeds)
    #[flux_rs::sig(fn(Deed) -> u64{v: v >= 1 && v <= 0x400000000000})]
    const fn bit(self) -> u64 {
        match self {
            Deed::Window => 1,
            Deed::Show => 2,
            Deed::SingleApartment => 4,
            Deed::MultiApartment => 8,
            Deed::Factory => 16,
            Deed::Device => 32,
            Deed::Socket => 64,
            Deed::Metrics => 0x80,
            Deed::Notice => 0x100,
            Deed::FolderPath => 0x200,
            Deed::FolderList => 0x400,
            Deed::ShellMalloc => 0x800,
            Deed::CommandLine => 0x1000,
            Deed::UserName => 0x2000,
            Deed::Guid => 0x4000,
            Deed::Proxy => 0x8000,
            Deed::WaveDevices => 0x10000,
            Deed::Joystick => 0x20000,
            Deed::Unmeasured => 0x40000,
            Deed::WmiLocator => 0x80000,
            Deed::WmiConnection => 0x10_0000,
            Deed::ClassSearch => 0x20_0000,
            Deed::Antimalware => 0x40_0000,
            Deed::SoundEnumerator => 0x80_0000,
            Deed::SoundClient => 0x100_0000,
            Deed::SoundMix => 0x200_0000,
            Deed::SoundPrepare => 0x400_0000,
            Deed::CryptProvider => 0x800_0000,
            Deed::SoundClass => 0x1000_0000,
            Deed::GraphClass => 0x2000_0000,
            Deed::SoundDevice => 0x4000_0000,
            Deed::CharacterWalk => 0x8000_0000,
            Deed::MemoryStream => 0x1_0000_0000,
            Deed::FileTitle => 0x2_0000_0000,
            Deed::ImagingClass => 0x4_0000_0000,
            Deed::ImagingGif => 0x8_0000_0000,
            Deed::ImagingBlock => 0x10_0000_0000,
            Deed::ImagingExtension => 0x20_0000_0000,
            Deed::ImagingPhoto => 0x40_0000_0000,
            Deed::ImagingInk => 0x80_0000_0000,
            Deed::ImagingBitmap => 0x100_0000_0000,
            Deed::RandomProvider => 0x200_0000_0000,
            Deed::XaudioClass => 0x400_0000_0000,
            Deed::TrustUnsigned => 0x800_0000_0000,
            Deed::TrustSigned => 0x1000_0000_0000,
            Deed::TrustAccepted => 0x2000_0000_0000,
            Deed::ManifestClass => 0x4000_0000_0000,
        }
    }

    /// 動作の後に読み込まれている DLL。
    ///
    /// # 契約
    /// - 後: 808 で測った集まり @test(sake::guests procmods::the_default_host_matches_windows) @test(sake::guests deedmods::the_default_host_matches_windows) @test(sake::guests spimods::the_default_host_matches_windows) @test(sake::guests delaymods::the_default_host_matches_windows)
    const fn loads(self) -> &'static [&'static str] {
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

/// プロセスのした動作。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
#[save(transparent)]
pub struct Deeds(u64);

/// 表の行の、終わりに書いた動作の印 (書かなければ何もしていない)。
#[macro_export]
macro_rules! deeds {
    () => { $crate::win::companions::Deeds::NONE };
    ($deed:ident) => { $crate::win::companions::Deeds::of($crate::win::companions::Deed::$deed) };
}
pub use deeds;

impl Deeds {
    /// 何もしていない。
    pub const NONE: Deeds = Deeds(0);

    /// 動作 `deed` をしたと覚える。
    ///
    /// # 契約
    /// - 後: `deed` をしたことになり、他は変わらない @kani(companion_deeds)
    pub const fn mark(&mut self, deed: Deed) {
        self.join(Deeds::of(deed));
    }

    /// 動作 `deed` だけをした印。
    ///
    /// # 契約
    /// - 後: `deed` だけをしたことになる @kani(companion_deeds)
    #[must_use]
    pub const fn of(deed: Deed) -> Deeds {
        Deeds(deed.bit())
    }

    /// 最後の CoUninitialize がクラスのサーバを降ろした後の印。
    ///
    /// # 契約
    /// - 後: `known` なら WMI の場所を探す物と接続をしていないことになる。`known` でなければ、どちらかをしていたときだけ
    ///   [`Deed::Unmeasured`] をしたことになる。フィルタグラフを作っていたら、いつ降りるかが決まっていないので、作っていないことにして
    ///   [`Deed::Unmeasured`] をしたことにする。他は変わらない @kani(companion_deeds) @test(sake::guests wmimods::the_default_host_matches_windows)
    pub const fn unload_servers(&mut self, known: bool) {
        let servers = Deed::WmiLocator.bit() | Deed::WmiConnection.bit();
        if known {
            self.0 = Without { bits: self.0, mask: servers }.apply();
        } else if self.0 & servers != 0 {
            self.mark(Deed::Unmeasured);
        }
        if self.done(Deed::GraphClass) {
            self.0 = Without { bits: self.0, mask: Deed::GraphClass.bit() }.apply();
            self.mark(Deed::Unmeasured);
        }
    }

    /// プロセスの最後の CoUninitialize が、COM のクラスで載せた windowscodecs を降ろすか。降ろすなら、その印を外す。`named` は、windowscodecs が
    /// 名前か import でも読み込まれているか。
    ///
    /// # 契約
    /// - 後: 工場を作っていて、`named` でなく、windowscodecs に頼る DLL を読み込んでもいないときだけ真で、工場と GIF のデコーダーをしていないことに
    ///   なる。他は変わらない @kani(companion_codecs) @test(sake::guests wicmods::the_default_host_matches_windows) @test(sake::guests wicthread::the_default_host_matches_windows)
    pub const fn unload_codecs(&mut self, named: bool) -> bool {
        let held = named || self.done(Deed::ImagingExtension) || self.done(Deed::ImagingPhoto) || self.done(Deed::ImagingInk);
        let leaves = self.done(Deed::ImagingClass) && !held;
        if leaves {
            self.0 = Without { bits: self.0, mask: Deed::ImagingClass.bit() | Deed::ImagingGif.bit() }.apply();
        }
        leaves
    }

    /// `others` の動作を全てしたと覚える。
    ///
    /// # 契約
    /// - 後: `others` の動作もしたことになり、他は変わらない @kani(companion_deeds)
    pub(in crate::win) const fn join(&mut self, others: Deeds) {
        self.0 |= others.0;
    }

    /// 動作 `deed` をしたか。
    ///
    /// # 契約
    /// - 後: 覚えていれば真 @kani(companion_deeds)
    #[must_use]
    pub const fn done(self, deed: Deed) -> bool {
        self.0 & deed.bit() != 0
    }
}

/// 表の DLL `stem` と一緒に読み込まれる DLL。
///
/// # 契約
/// - 拒む: 測っていない DLL は `None`
/// - 後: 測った集まり @test(the_closures_are_sorted_and_name_real_modules)
pub(in crate::win) fn closure(stem: &str) -> Option<&'static [&'static str]> {
    let at = CLOSURES.binary_search_by_key(&stem, |(name, _)| *name).ok()?;
    CLOSURES.get(at).map(|(_, loads)| *loads)
}

impl Windows {
    /// プロセスに読み込まれている、実行ファイルでない DLL の名前 (".dll" を外した小文字)。
    ///
    /// # 契約
    /// - 拒む: 読み込んだ表の DLL に、何が一緒に読み込まれるかを測っていないものがあるか、読み込む DLL を測っていない関数を呼んでいれば `api` の `Unsupported`
    /// - 後: どのプロセスにもある三つと、読み込んだゲストの DLL と、読み込んだ表の DLL と、それぞれと一緒に読み込まれる DLL と、した動作の
    ///   後に読み込まれている DLL の和 @test(sake::guests procmods::the_default_host_matches_windows)
    pub(in crate::win) fn present_modules(&self, api: &'static str) -> Result<BTreeSet<String>, End> {
        if self.core.deeds.done(Deed::Unmeasured) {
            return Err(unsupported(api, Kernel32Case::ModuleSetUnmeasured));
        }
        let mut present = BTreeSet::new();
        let deeds = self.core.deeds;
        for deed in Deed::ALL {
            if deeds.done(deed) {
                present.extend(deed.loads().iter().map(|name| (*name).to_owned()));
            }
        }
        let asked = self.own.kernel32.loaded_stems();
        for stem in &asked {
            match closure(stem) {
                Some(loads) => present.extend(loads.iter().map(|name| (*name).to_owned())),
                // 動作の後の集まりは、その中の DLL と一緒に読み込まれるものも含む。
                None if resident(stem) || present.contains(*stem) => {}
                None => return Err(unsupported(api, Kernel32Case::ModuleSetUnmeasured)),
            }
        }
        present.extend(asked.into_iter().map(str::to_owned));
        for module in &self.core.modules {
            present.insert(module_stem(&module.name).to_owned());
        }
        Ok(present)
    }

    /// DLL `stem` が、読み込んだ表の DLL か、それか動作と一緒に読み込まれているか。
    ///
    /// # 契約
    /// - 後: 測った集まりのどれかに `stem` があれば真 @test(sake::guests procmods::the_default_host_matches_windows)
    pub(in crate::win) fn companion(&self, stem: &str) -> bool {
        let deeds = self.core.deeds;
        for deed in Deed::ALL {
            if deeds.done(deed) && deed.loads().contains(&stem) {
                return true;
            }
        }
        for loaded in self.own.kernel32.loaded_stems() {
            if loaded == stem || closure(loaded).is_some_and(|loads| loads.contains(&stem)) {
                return true;
            }
        }
        false
    }

    /// 表の DLL `stem` が読み込まれているか (読み込まれた DLL や動作が一緒に読み込んだものも)。
    ///
    /// # 契約
    /// - 後: [`Windows::table_loaded`] か [`Windows::companion`] なら真 @test(sake::guests dwmods::the_default_host_matches_windows)
    #[must_use]
    pub fn table_present(&self, stem: &str) -> bool {
        self.table_loaded(stem) || self.companion(stem)
    }

    /// 読み込まれている DLL `stem` のハンドル (表の DLL も一緒に読み込まれた DLL も、初めてならページを置く)。
    ///
    /// # 契約
    /// - 前: `stem` は [`Windows::present_modules`] の名前 @caller
    /// - 拒む: ページを置けなければ `Resource` の失敗
    /// - 後: ゲストの DLL はその基底、他はその名前にいつも同じページ @test(sake::guests procmods::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut Env, &str) -> Result<u32, End>)]
    pub(in crate::win) fn present_handle(&mut self, env: &mut Env<'_>, stem: &str) -> Result<u32, End> {
        for module in &self.core.modules {
            if module_stem(&module.name) == stem {
                return Ok(module.base);
            }
        }
        self.table_page(env, stem)
    }

    /// プロセスに読み込まれているモジュールの基底の一覧。
    ///
    /// # 契約
    /// - 拒む: [`Windows::present_modules`] と [`Windows::present_handle`] の拒むもの
    /// - 後: 実行ファイル、[`FIRST`] の三つ、他の [`Windows::present_modules`] の順の、一つずつの基底 @test(sake::guests procmods::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut Env, &str) -> Result<Vec<u32>, End>)]
    pub fn module_bases(&mut self, env: &mut Env<'_>, api: &'static str) -> Result<Vec<u32>, End> {
        let present = self.present_modules(api)?;
        let mut bases = vec![self.core.image_base];
        for stem in FIRST {
            bases.push(self.present_handle(env, stem)?);
        }
        for stem in &present {
            if !FIRST.contains(&stem.as_str()) {
                bases.push(self.present_handle(env, stem)?);
            }
        }
        Ok(bases)
    }
}

mod left;

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::{CLOSURES, Deed, closure};

    /// 名前の順に並び、一緒に読み込まれる DLL の集まりは閉じている (その中の測った DLL の集まりも含む)。
    #[test]
    fn the_closures_are_sorted_and_name_real_modules() {
        assert!(CLOSURES.windows(2).all(|pair| matches!(pair, [(before, _), (after, _)] if before < after)));
        for &(name, loads) in CLOSURES {
            assert!(loads.windows(2).all(|pair| matches!(pair, [before, after] if before < after)), "{name}");
            assert_eq!(closure(name), Some(loads));
        }
        for deed in Deed::ALL {
            assert!(deed.loads().windows(2).all(|pair| matches!(pair, [before, after] if before < after)), "{deed:?}");
        }
    }
}
