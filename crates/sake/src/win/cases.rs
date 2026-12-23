//! 実装している関数の、扱わない使い方。DLL ごとの列挙 (`<DLL>Case`) と、それを束ねる [`Case`]。
//!
//! 理由を自由な文字列で書かないので、同じ理由の書き方が揃い、台帳 docs/apis.toml は列挙子の名前で照合する
//! (sake-lint の規則 api-ledger)。列挙子の文はその使い方の説明で、実行の終わりを表示するときに使う。
//!
//! 理由を文字列で書くことは型が許さない:
//!
//! ```compile_fail,E0308
//! let _ = sake::end::Unsupported::Api { api: "CreateFileA", case: "自由な文字の理由" };
//! ```

pub use super::kernel32::cases::Kernel32Case;
pub use super::user32::cases::User32Case;
pub use super::user32::input::cases::InputCase;
pub use super::user32::clipboard::cases::ClipboardCase;
pub use super::gdi32::cases::Gdi32Case;
pub use super::gdiplus::cases::GdiplusCase;
pub use super::ddraw::cases::DdrawCase;
pub use super::dsound::cases::DsoundCase;
pub use super::d3d11::cases::D3d11Case;
pub use super::dxgi::cases::DxgiCase;
pub use super::winmm::cases::WinmmCase;
pub use super::advapi32::cases::Advapi32Case;
pub use super::appcore::cases::AppcoreCase;
pub use super::ole32::cases::Ole32Case;
pub use super::oleaut32::cases::Oleaut32Case;
pub use super::crt::cases::CrtCase;
pub use super::version::cases::VersionCase;
pub use super::shell32::cases::Shell32Case;
pub use super::mpr::cases::MprCase;
pub use super::comdlg32::cases::Comdlg32Case;
pub use super::msvfw32::cases::Msvfw32Case;
pub use super::ws2_32::cases::Ws2_32Case;
pub use super::imm32::cases::Imm32Case;
pub use super::wtsapi32::cases::Wtsapi32Case;
pub use super::avrt::cases::AvrtCase;
pub use super::uxtheme::cases::UxthemeCase;
pub use super::shlwapi::cases::ShlwapiCase;
pub use super::combase::cases::CombaseCase;
pub use super::shcore::cases::ShcoreCase;
pub use super::psapi::cases::PsapiCase;
pub use super::winhttp::cases::WinhttpCase;
pub use super::comctl32::cases::Comctl32Case;
pub use super::crypt32::cases::Crypt32Case;
pub use super::dnsapi::cases::DnsapiCase;
pub use super::imagehlp::cases::ImagehlpCase;
pub use super::msdmo::cases::MsdmoCase;
pub use super::rpcrt4::cases::Rpcrt4Case;
pub use super::d3d12::cases::D3d12Case;
pub use super::d3d8::cases::D3d8Case;
pub use super::d3d9::cases::D3d9Case;
pub use super::msacm32::cases::Msacm32Case;
pub use super::usp10::cases::Usp10Case;
pub use super::d3dcompiler::cases::D3dcompilerCase;
pub use super::d3dx9::cases::D3dx9Case;
pub use super::x3daudio1_7::cases::X3daudioCase;
pub use super::d2d1::cases::D2d1Case;
pub use super::dinput8::cases::Dinput8Case;
pub use super::opengl32::cases::Opengl32Case;
pub use super::quartz::cases::QuartzCase;
pub use super::windowscodecs::cases::WindowscodecsCase;
pub use super::dwrite::cases::DwriteCase;
pub use super::win16::cases::Win16Case;

/// DLL ごとの扱わない使い方の列挙を作る。列挙子は `名前 = "説明"` と書く。
macro_rules! cases {
    ($(#[$meta:meta])* $name:ident, $dll:ident { $($variant:ident = $text:literal,)* }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq)]
        pub enum $name {
            $(
                #[doc = $text]
                $variant,
            )*
        }

        impl $name {
            /// # 契約
            /// - 後: 列挙子の説明の文
            #[must_use]
            pub const fn text(self) -> &'static str {
                match self {
                    $(Self::$variant => $text,)*
                }
            }

            /// # 契約
            /// - 後: 列挙子の名前 (台帳 docs/apis.toml に書く名前)
            #[must_use]
            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => stringify!($variant),)*
                }
            }
        }

        impl core::fmt::Debug for $name {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                write!(f, "{}::{}「{}」", stringify!($name), self.name(), self.text())
            }
        }

        impl From<$name> for crate::win::cases::Case {
            fn from(case: $name) -> Self {
                Self::$dll(case)
            }
        }
    };
}


cases! {
    /// プロセスの核 (win 直下) の、扱わない使い方。
    CoreCase, Core {
        InheritFlagNotZeroOrOne = "0 と 1 の他の継承の印",
        PseudoHandle = "現在のプロセスまたはスレッドの疑似ハンドル",
        SecurityDescriptorGiven = "セキュリティ記述子の指定",
        UnreadableSecurityAttributes = "読めないセキュリティ属性",
    }
}

/// 扱わない使い方。止めた関数の DLL の列挙子 (共有の部品が止めたときは、その部品の DLL の列挙子)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    /// プロセスの核 (win 直下) の使い方。
    Core(CoreCase),
    /// kernel32 の使い方。
    Kernel32(Kernel32Case),
    /// user32 の使い方。
    User32(User32Case),
    /// 入力の機器の使い方。
    Input(InputCase),
    /// user32 のクリップボードの使い方。
    Clipboard(ClipboardCase),
    /// gdi32 の使い方。
    Gdi32(Gdi32Case),
    /// gdiplus の使い方。
    Gdiplus(GdiplusCase),
    /// ddraw の使い方。
    Ddraw(DdrawCase),
    /// dsound の使い方。
    Dsound(DsoundCase),
    /// d3d11 の使い方。
    D3d11(D3d11Case),
    /// dxgi の使い方。
    Dxgi(DxgiCase),
    /// winmm の使い方。
    Winmm(WinmmCase),
    /// advapi32 の使い方。
    Advapi32(Advapi32Case),
    /// kernel.appcore の使い方。
    Appcore(AppcoreCase),
    /// ole32 の使い方。
    Ole32(Ole32Case),
    /// oleaut32 の使い方。
    Oleaut32(Oleaut32Case),
    /// crt の使い方。
    Crt(CrtCase),
    /// version の使い方。
    Version(VersionCase),
    /// shell32 の使い方。
    Shell32(Shell32Case),
    /// comdlg32 の使い方。
    Comdlg32(Comdlg32Case),
    /// mpr の使い方。
    Mpr(MprCase),
    /// combase の使い方。
    Combase(CombaseCase),
    /// shcore の使い方。
    Shcore(ShcoreCase),
    /// psapi の使い方。
    Psapi(PsapiCase),
    /// winhttp の使い方。
    Winhttp(WinhttpCase),
    /// msvfw32 の使い方。
    Msvfw32(Msvfw32Case),
    /// comctl32 の使い方。
    Comctl32(Comctl32Case),
    /// crypt32 の使い方。
    Crypt32(Crypt32Case),
    /// dnsapi の使い方。
    Dnsapi(DnsapiCase),
    /// imagehlp の使い方。
    Imagehlp(ImagehlpCase),
    /// msdmo の使い方。
    Msdmo(MsdmoCase),
    /// rpcrt4 の使い方。
    Rpcrt4(Rpcrt4Case),
    /// ws2_32 の使い方。
    Ws2_32(Ws2_32Case),
    /// imm32 の使い方。
    Imm32(Imm32Case),
    /// wtsapi32 の使い方。
    Wtsapi32(Wtsapi32Case),
    /// d3dcompiler_47 の使い方。
    D3dcompiler(D3dcompilerCase),
    /// avrt の使い方。
    Avrt(AvrtCase),
    /// d3dx9 の使い方。
    D3dx9(D3dx9Case),
    /// X3DAudio。
    X3daudio(X3daudioCase),
    /// d2d1 の使い方。
    D2d1(D2d1Case),
    /// dinput8 の使い方。
    Dinput8(Dinput8Case),
    /// opengl32 の使い方。
    Opengl32(Opengl32Case),
    /// dwrite の使い方。
    Dwrite(DwriteCase),
    /// quartz の使い方。
    Quartz(QuartzCase),
    /// windowscodecs の使い方。
    Windowscodecs(WindowscodecsCase),
    /// 16 ビットのプログラムの使い方。
    Win16(Win16Case),
    /// shlwapi の使い方。
    Shlwapi(ShlwapiCase),
    /// usp10 の使い方。
    Usp10(Usp10Case),
    /// d3d8 の使い方。
    D3d8(D3d8Case),
    /// d3d9 の使い方。
    D3d9(D3d9Case),
    /// d3d12 の使い方。
    D3d12(D3d12Case),
    /// msacm32 の使い方。
    Msacm32(Msacm32Case),
    /// uxtheme の使い方。
    Uxtheme(UxthemeCase),
}
