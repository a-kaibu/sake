//! 実装している DLL の一覧。DLL を足すときは、`win/<DLL>/` を作って、ここに一行を足す。
//!
//! 一行から、DLL の名前 ([`Dll`])、関数の表 ([`Dll::within`])、プロセスの中の状態の置き場 ([`Own`]・[`Shared`])、処理の関数がその状態を
//! 借りる道 ([`DllState`]) ができる。状態は、プロセスごとに持つもの (`own`。動くプロセスを替えるときに丸ごと入れ替わる) か、全てのプロセスで一つの
//! もの (`shared`) のどちらかに書くので、決めずに足すことはできない。

use sake_save::{Input, LoadError, Save, Writer};

use super::api::Api;
use super::ctx::{DllState, Within};
use super::leaf::{Loans, by_name, leaf};
use super::ole32::com::Interface;
use super::*;

/// 一覧の一行は `名前 = "import での名前", モジュール: 状態の型;`。COM のインターフェイスを持つ DLL は、後ろに `, interfaces 一覧` を書く。`leaf` は、状態と表を `sake_windows::leaves` が持つ葉の DLL ([`super::leaf`])。
macro_rules! dlls {
    (
        own { $($(#[$own_doc:meta])* $own:ident = $own_name:literal, $own_at:ident: $own_state:ty $(, interfaces $own_faces:expr)?;)* }
        shared { $($(#[$shared_doc:meta])* $shared:ident = $shared_name:literal, $shared_at:ident: $shared_state:ty $(, interfaces $shared_faces:expr)?;)* }
        leaf { $($(#[$leaf_doc:meta])* $leaf:ident = $leaf_name:literal;)* }
    ) => {
        /// 互換層が関数を実装する DLL。名前の比べ方 (大文字と小文字・拡張子) を一か所に置き、表の行は列挙子で書く。
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Dll {
            $($(#[$own_doc])* $own,)*
            $($(#[$shared_doc])* $shared,)*
            $($(#[$leaf_doc])* $leaf,)*
        }

        impl Dll {
            /// 実装している DLL の全て。
            pub const ALL: &'static [Dll] = &[$(Dll::$own,)* $(Dll::$shared,)* $(Dll::$leaf,)*];

            /// 拡張子の無い小文字の名前。
            #[must_use]
            pub const fn name(self) -> &'static str {
                match self {
                    $(Dll::$own => $own_name,)*
                    $(Dll::$shared => $shared_name,)*
                    $(Dll::$leaf => $leaf_name,)*
                }
            }

            /// 本体の DLL の関数の表 (`win/<DLL>/mod.rs` の `TABLES`)。葉の DLL なら `None`。どちらの表も [`super::leaf::Shelf`] で引く。
            pub(in crate::win) fn within(self) -> Option<&'static [&'static [Api]]> {
                match self {
                    $(Dll::$own => Some(&$own_at::TABLES),)*
                    $(Dll::$shared => Some(&$shared_at::TABLES),)*
                    $(Dll::$leaf => None,)*
                }
            }

            /// 本体の DLL の COM のインターフェイスの全て。葉の DLL なら `None`。どちらの一覧も [`super::leaf::Shelf`] で引く。
            pub(in crate::win) fn interfaces_within(self) -> Option<&'static [&'static Interface]> {
                match self {
                    $(Dll::$own => Some(leaf!(@interfaces $($own_faces)?)),)*
                    $(Dll::$shared => Some(leaf!(@interfaces $($shared_faces)?)),)*
                    $(Dll::$leaf => None,)*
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
        pub struct Shared {
            $(/** `$shared_at` の状態。 */ pub $shared_at: $shared_state,)*
        }

        by_name!(Own { $($own = $own_at;)* });
        by_name!(Shared { $($shared = $shared_at;)* });

        $(impl DllState for $own_state {
            type Lent = Within;

            type Side = Within;

            fn lend<'l>(_: &'l mut Loans<'_>, _: ProcessId) -> Option<(&'l mut Within, &'l mut Within)> {
                Some((&mut [], &mut []))
            }

            fn split<'a>(win: &'a mut Windows, _: &'a mut Within) -> (&'a mut Self, &'a mut Core) {
                (&mut win.own.$own_at, &mut win.core)
            }

            fn of<'a>(win: &'a Windows, _: &'a Within) -> &'a Self {
                &win.own.$own_at
            }
        })*

        $(impl DllState for $shared_state {
            type Lent = Within;

            type Side = Within;

            fn lend<'l>(_: &'l mut Loans<'_>, _: ProcessId) -> Option<(&'l mut Within, &'l mut Within)> {
                Some((&mut [], &mut []))
            }

            fn split<'a>(win: &'a mut Windows, _: &'a mut Within) -> (&'a mut Self, &'a mut Core) {
                (&mut win.shared.$shared_at, &mut win.core)
            }

            fn of<'a>(win: &'a Windows, _: &'a Within) -> &'a Self {
                &win.shared.$shared_at
            }
        })*
    };
}

/// 名前で書く。一覧の並びを変えても、前の保存は同じ DLL を指す。
impl Save for Dll {
    fn save(&self, out: &mut Writer) {
        String::from(self.name()).save(out);
    }

    fn load(input: Input<'_>) -> Result<Dll, LoadError> {
        let name = String::load(input)?;
        Dll::ALL.iter().copied().find(|dll| dll.name() == name).ok_or(LoadError::Newer)
    }
}

dlls! {
    own {
        /// sake の C のランタイム (sake-crt) が呼ぶ sake 自身の口。
        Sake = "sake", crt: crt::Crt;
        /// プロセス・スレッド・メモリ・ファイル。
        Kernel32 = "kernel32", kernel32: kernel32::Kernel32;
        /// COM の初期化とストリーム。
        Ole32 = "ole32", ole32: ole32::Ole32, interfaces &ole32::com::INTERFACES;
    }
    shared {
        /// GDI。
        Gdi32 = "gdi32", gdi32: gdi32::Gdi;
        /// ウィンドウ・メッセージ・入力・資源。
        User32 = "user32", user32: user32::User;
    }
    leaf {
        /// OpenGL 1.1 のソフトウェアの実装と描画の文脈 (wgl)。
        Opengl32 = "opengl32";
        /// コモンコントロール。
        Comctl32 = "comctl32";
        /// OLE の画像。
        Oleaut32 = "oleaut32";
        /// 音・時計・ジョイスティック・MCI。
        Winmm = "winmm";
        /// 特別なフォルダ。
        Shell32 = "shell32";
        /// Windows ソケット。
        Ws2_32 = "ws2_32";
        /// レジストリ。
        Advapi32 = "advapi32";
        /// アプリのモデル (kernel.appcore)。
        Appcore = "kernel.appcore";
        /// 時間を守る仕事のスレッドの優先度。
        Avrt = "avrt";
        /// Windows Runtime の初期化。
        Combase = "combase";
        /// 共通のダイアログ (ファイルの名前の見せ方)。
        Comdlg32 = "comdlg32";
        /// 証明書と暗号の文字列。
        Crypt32 = "crypt32";
        /// Direct2D。
        D2d1 = "d2d1";
        /// Direct3D 11。
        D3d11 = "d3d11";
        /// Direct3D 12。
        D3d12 = "d3d12";
        /// d3d8.dll。
        D3d8 = "d3d8";
        /// Direct3D 9。
        D3d9 = "d3d9";
        /// シェーダーのコンパイラの 47 版。
        D3dcompiler = "d3dcompiler_47";
        /// D3DX 9 の 35 版。
        D3dx9 = "d3dx9_35";
        /// DirectDraw と Direct3D 7。
        Ddraw = "ddraw";
        /// DirectInput の 7 までの版。
        Dinput = "dinput";
        /// DirectInput 8。
        Dinput8 = "dinput8";
        /// DNS の名前。
        Dnsapi = "dnsapi";
        /// DirectSound。
        Dsound = "dsound";
        /// DirectWrite。
        Dwrite = "dwrite";
        /// 画面のアダプタと、画面へ出す鎖。
        Dxgi = "dxgi";
        /// GDI+。
        Gdiplus = "gdiplus";
        /// 人が触る装置。
        Hid = "hid";
        /// 実行ファイルの像の検査和。
        Imagehlp = "imagehlp";
        /// IME の入力文脈。
        Imm32 = "imm32";
        /// ネットワークの資源。
        Mpr = "mpr";
        /// 音の圧縮の管理。
        Msacm32 = "msacm32";
        /// DirectX Media Object のメディアの型。
        Msdmo = "msdmo";
        /// アルファとグラデーションの転送。
        Msimg32 = "msimg32";
        /// Video for Windows の DrawDib。
        Msvfw32 = "msvfw32";
        /// psapi.dll。
        Psapi = "psapi";
        /// DirectShow のフィルタグラフ。
        Quartz = "quartz";
        /// RPC の UUID と文字列。
        Rpcrt4 = "rpcrt4";
        /// ゲストの quartz.dll (guest/crt/quartz.c) が呼ぶ、動画の復号と音楽の口。
        Sakequartz = "sakequartz";
        /// ゲストの kernelbase.dll と sakeweb.dll が user32 に頼む口と、システムのコントロールの手続き。
        Sakeuser32 = "sakeuser32";
        /// システムのファイルの保護。
        Sfc = "sfc";
        /// 画面の DPI。
        Shcore = "shcore";
        /// シェルの軽い道具 (パス・URL・文字列)。
        Shlwapi = "shlwapi";
        /// 文字の種類とグリフ (Uniscribe)。
        Usp10 = "usp10";
        /// 視覚のテーマ。
        Uxtheme = "uxtheme";
        /// ファイルの版の情報。
        Version = "version";
        /// 画像の読み書きと変換 (WIC)。
        Windowscodecs = "windowscodecs";
        /// HTTP。
        Winhttp = "winhttp";
        /// 端末のセッション。
        Wtsapi32 = "wtsapi32";
        /// X3DAudio 1.7。
        X3daudio1_7 = "x3daudio1_7";
        /// XAudio2 2.8。
        Xaudio2_8 = "xaudio2_8";
        /// XAudio2 2.9。
        Xaudio2_9 = "xaudio2_9";
        /// XInput 1.3。
        Xinput1_3 = "xinput1_3";
        /// XInput 1.4。
        Xinput1_4 = "xinput1_4";
        /// XInput 9.1.0。
        Xinput9_1_0 = "xinput9_1_0";
    }
}
