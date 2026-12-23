//! 実装している関数の、扱わない使い方。DLL ごとの列挙 (`<DLL>Case`) と、どの列挙の値も入る [`Case`]。
//!
//! 理由を自由な文字列で書かないので、同じ理由の書き方が揃い、台帳 docs/apis.toml は列挙子の名前で照合する
//! (sake-lint の規則 api-ledger)。列挙子の文はその使い方の説明で、実行の終わりを表示するときに使う。
//!
//! 理由を文字列で書くことは型が許さない:
//!
//! ```compile_fail,E0308
//! let _ = sake::end::Unsupported::Api { api: "CreateFileA", case: "自由な文字の理由" };
//! ```

pub use sake_core::end::Case;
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
    ($(#[$meta:meta])* $name:ident { $($variant:ident = $text:literal,)* }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq)]
        pub enum $name {
            $(
                #[doc = $text]
                $variant,
            )*
        }

        impl $name {
            /// 列挙子の説明の文。
            #[must_use]
            pub const fn text(self) -> &'static str {
                match self {
                    $(Self::$variant => $text,)*
                }
            }

            /// 列挙子の名前 (台帳 docs/apis.toml に書く名前)。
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
                Self::new(stringify!($name), case.name(), case.text())
            }
        }
    };
}


cases! {
    /// プロセスの核 (win 直下) の、扱わない使い方。
    CoreCase {
        InheritFlagNotZeroOrOne = "0 と 1 の他の継承の印",
        PseudoHandle = "現在のプロセスまたはスレッドの疑似ハンドル",
        SecurityDescriptorGiven = "セキュリティ記述子の指定",
        UnreadableSecurityAttributes = "読めないセキュリティ属性",
    }
}
