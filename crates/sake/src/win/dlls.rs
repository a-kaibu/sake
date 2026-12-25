//! 実装している DLL の一覧。DLL を足すときは、`win/<DLL>/` を作って、ここに一行を足す。
//!
//! 一行から、DLL の名前 ([`Dll`])、関数の表を引く道 ([`Dll::tables`])、プロセスの中の状態の置き場 ([`Own`]・[`Shared`])、処理の関数がその状態を
//! 借りる道 ([`DllState`]) ができる。状態は、プロセスごとに持つもの (`own`。動くプロセスを替えるときに丸ごと入れ替わる) か、全てのプロセスで一つの
//! もの (`shared`) のどちらかに書くので、決めずに足すことはできない。

use super::api::Api;
use super::ctx::{DllState, Settle};
use super::*;

/// 一覧の一行は `名前 = "import での名前", モジュール: 状態の型;`。`settles` は、処理の関数が戻った後の後始末。`borrowing` は、他の DLL の状態で
/// 動く DLL。
macro_rules! dlls {
    (
        own { $($(#[$own_doc:meta])* $own:ident = $own_name:literal, $own_at:ident: $own_state:ty $(, settles $own_settle:expr)?;)* }
        shared { $($(#[$shared_doc:meta])* $shared:ident = $shared_name:literal, $shared_at:ident: $shared_state:ty;)* }
        borrowing { $($(#[$other_doc:meta])* $other:ident = $other_name:literal, $other_at:ident;)* }
    ) => {
        /// 互換層が関数を実装する DLL。名前の比べ方 (大文字と小文字・拡張子) を一か所に置き、表の行は列挙子で書く。
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Dll {
            $($(#[$own_doc])* $own,)*
            $($(#[$shared_doc])* $shared,)*
            $($(#[$other_doc])* $other,)*
        }

        impl Dll {
            /// 実装している DLL の全て。
            pub const ALL: &'static [Dll] = &[$(Dll::$own,)* $(Dll::$shared,)* $(Dll::$other,)*];

            /// 拡張子の無い小文字の名前。
            #[must_use]
            pub const fn name(self) -> &'static str {
                match self {
                    $(Dll::$own => $own_name,)*
                    $(Dll::$shared => $shared_name,)*
                    $(Dll::$other => $other_name,)*
                }
            }

            /// この DLL の関数の表 (`win/<DLL>/mod.rs` の `TABLES`)。
            #[must_use]
            pub fn tables(self) -> &'static [&'static [Api]] {
                match self {
                    $(Dll::$own => &$own_at::TABLES,)*
                    $(Dll::$shared => &$shared_at::TABLES,)*
                    $(Dll::$other => &$other_at::TABLES,)*
                }
            }
        }

        /// プロセスごとに持つ DLL の状態。
        #[derive(Debug, Default)]
        pub(in crate::win) struct Own {
            $(pub(in crate::win) $own_at: $own_state,)*
        }

        /// 全てのプロセスで一つの DLL の状態。
        #[derive(Debug, Default)]
        pub(in crate::win) struct Shared {
            $(pub(in crate::win) $shared_at: $shared_state,)*
        }

        $(impl DllState for $own_state {
            $(const SETTLE: Option<Settle<Self>> = Some($own_settle);)?

            fn split(win: &mut Windows) -> (&mut Self, &mut Core) {
                (&mut win.own.$own_at, &mut win.core)
            }

            fn of(win: &Windows) -> &Self {
                &win.own.$own_at
            }
        })*

        $(impl DllState for $shared_state {
            fn split(win: &mut Windows) -> (&mut Self, &mut Core) {
                (&mut win.shared.$shared_at, &mut win.core)
            }

            fn of(win: &Windows) -> &Self {
                &win.shared.$shared_at
            }
        })*
    };
}

dlls! {
    own {
        /// アプリのモデル (kernel.appcore)。
        Appcore = "kernel.appcore", appcore: appcore::Appcore;
        /// 時間を守る仕事のスレッドの優先度。
        Avrt = "avrt", avrt: avrt::Avrt;
        /// Windows Runtime の初期化。
        Combase = "combase", combase: combase::Combase;
        /// コモンコントロール。
        Comctl32 = "comctl32", comctl32: comctl32::Comctl32;
        /// 共通のダイアログ (ファイルの名前の見せ方)。
        Comdlg32 = "comdlg32", comdlg32: comdlg32::Comdlg32;
        /// sake の C のランタイム (sake-crt) が呼ぶ sake 自身の口。
        Sake = "sake", crt: crt::Crt;
        /// 証明書と暗号の文字列。
        Crypt32 = "crypt32", crypt32: crypt32::Crypt32;
        /// Direct2D。
        D2d1 = "d2d1", d2d1: d2d1::D2d1, settles d2d1::needs::settle;
        /// Direct3D 12。
        D3d12 = "d3d12", d3d12: d3d12::D3d12;
        /// d3d8.dll。
        D3d8 = "d3d8", d3d8: d3d8::D3d8;
        /// Direct3D 9。
        D3d9 = "d3d9", d3d9: d3d9::D3d9;
        /// シェーダーのコンパイラの 47 版。
        D3dcompiler = "d3dcompiler_47", d3dcompiler: d3dcompiler::D3dcompiler;
        /// D3DX 9 の 35 版。
        D3dx9 = "d3dx9_35", d3dx9: d3dx9::D3dx9;
        /// DirectDraw と Direct3D 7。
        Ddraw = "ddraw", ddraw: ddraw::Ddraw;
        /// DirectInput 8。
        Dinput8 = "dinput8", dinput8: dinput8::Dinput8;
        /// DNS の名前。
        Dnsapi = "dnsapi", dnsapi: dnsapi::Dnsapi;
        /// DirectSound。
        Dsound = "dsound", dsound: dsound::Dsound;
        /// DirectWrite。
        Dwrite = "dwrite", dwrite: dwrite::Dwrite;
        /// 画面のアダプタと、画面へ出す鎖。
        Dxgi = "dxgi", dxgi: dxgi::Dxgi, settles dxgi::private::settle;
        /// GDI+。
        Gdiplus = "gdiplus", gdiplus: gdiplus::Gdiplus;
        /// 人が触る装置。
        Hid = "hid", hid: hid::Hid;
        /// 実行ファイルの像の検査和。
        Imagehlp = "imagehlp", imagehlp: imagehlp::Imagehlp;
        /// プロセス・スレッド・メモリ・ファイル。
        Kernel32 = "kernel32", kernel32: kernel32::Kernel32;
        /// ネットワークの資源。
        Mpr = "mpr", mpr: mpr::Mpr;
        /// 音の圧縮の管理。
        Msacm32 = "msacm32", msacm32: msacm32::Msacm32;
        /// DirectX Media Object のメディアの型。
        Msdmo = "msdmo", msdmo: msdmo::Msdmo;
        /// アルファとグラデーションの転送。
        Msimg32 = "msimg32", msimg32: msimg32::Msimg32;
        /// Video for Windows の DrawDib。
        Msvfw32 = "msvfw32", msvfw32: msvfw32::Msvfw32;
        /// COM の初期化とストリーム。
        Ole32 = "ole32", ole32: ole32::Ole32;
        /// OLE の画像。
        Oleaut32 = "oleaut32", oleaut32: oleaut32::Oleaut32;
        /// OpenGL 1.1 のソフトウェアの実装と描画の文脈 (wgl)。
        Opengl32 = "opengl32", opengl32: opengl32::Opengl32;
        /// psapi.dll。
        Psapi = "psapi", psapi: psapi::Psapi;
        /// DirectShow のフィルタグラフ。
        Quartz = "quartz", quartz: quartz::Quartz;
        /// RPC の UUID と文字列。
        Rpcrt4 = "rpcrt4", rpcrt4: rpcrt4::Rpcrt4;
        /// システムのファイルの保護。
        Sfc = "sfc", sfc: sfc::Sfc;
        /// 画面の DPI。
        Shcore = "shcore", shcore: shcore::Shcore;
        /// 特別なフォルダ。
        Shell32 = "shell32", shell32: shell32::Shell32;
        /// シェルの軽い道具 (自動補完)。
        Shlwapi = "shlwapi", shlwapi: shlwapi::Shlwapi;
        /// 文字の種類とグリフ (Uniscribe)。
        Usp10 = "usp10", usp10: usp10::Usp10;
        /// 視覚のテーマ。
        Uxtheme = "uxtheme", uxtheme: uxtheme::Uxtheme;
        /// 画像の読み書きと変換 (WIC)。
        Windowscodecs = "windowscodecs", windowscodecs: windowscodecs::Windowscodecs;
        /// HTTP。
        Winhttp = "winhttp", winhttp: winhttp::Winhttp;
        /// 音・時計・ジョイスティック・MCI。
        Winmm = "winmm", winmm: winmm::Winmm;
        /// Windows ソケット。
        Ws2_32 = "ws2_32", ws2_32: ws2_32::Ws2_32;
        /// X3DAudio 1.7。
        X3daudio1_7 = "x3daudio1_7", x3daudio1_7: x3daudio1_7::X3daudio;
        /// XInput 1.4。
        Xinput1_4 = "xinput1_4", xinput1_4: xinput1_4::Xinput;
    }
    shared {
        /// レジストリ。
        Advapi32 = "advapi32", advapi32: advapi32::Advapi32;
        /// GDI。
        Gdi32 = "gdi32", gdi32: gdi32::Gdi;
        /// IME の入力文脈。
        Imm32 = "imm32", imm32: imm32::Imm32;
        /// ウィンドウ・メッセージ・入力・資源。
        User32 = "user32", user32: user32::User;
        /// ファイルの版の情報。
        Version = "version", version: version::Version;
        /// 端末のセッション。
        Wtsapi32 = "wtsapi32", wtsapi32: wtsapi32::Wtsapi32;
    }
    borrowing {
        /// Direct3D 11。
        D3d11 = "d3d11", d3d11;
        /// DirectInput の 7 までの版。
        Dinput = "dinput", dinput;
        /// XAudio2 2.8。
        Xaudio2_8 = "xaudio2_8", xaudio2_8;
        /// XAudio2 2.9。
        Xaudio2_9 = "xaudio2_9", xaudio2_9;
        /// XInput 1.3。
        Xinput1_3 = "xinput1_3", xinput1_3;
        /// XInput 9.1.0。
        Xinput9_1_0 = "xinput9_1_0", xinput9_1_0;
    }
}
