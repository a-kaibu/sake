//! 実装している Win32 の関数の表と、表の行の型。
//!
//! 一つの関数は、DLL のモジュール (`kernel32/`・`user32/`…) の表 `APIS` の一行と、引数を固定長の配列で
//! 受け取る処理の関数からなる。表は DLL ごとに `win/<DLL>/mod.rs` の `TABLES` に並べ、[`crate::win::leaf::Leaves::tables`] で引く。
//! 引数の数は処理の関数の型 (crate::win::ctx の Handle) から決まるので、表の数と処理が食い違うことはない。各関数の契約
//! (扱う使い方、返す値とエラー、扱わない使い方) は `docs/apis.toml` の台帳が持ち、sake-lint が
//! 表と台帳の一致を確かめる。

use crate::win::companions::Deeds;
use crate::win::cases::CoreCase;
use kome::{ProcessId, ThreadId};

use super::abi::{self, Guest};
use super::{Env, Reply, Windows};
use crate::end::{End, Unsupported};
use crate::win::cases::Case;
use crate::guest::Va;

/// 引数の数の上限 (CreateFontA の 14)。[`api!`] は表の行ごとに、引数の数がこれを超えないことをコンパイルで確かめる。
pub const MAX_ARGS: usize = 14;
// 表の行の引数の数 (crate::win::ctx の arg_byte) は数の下位のバイトを数とする。
const _: () = assert!(MAX_ARGS <= 0xFF, "MAX_ARGS が u8 に収まらない");

/// 一つの呼び出し。
#[derive(Debug)]
pub struct Call<'a> {
    /// 呼び出したスレッド。
    pub thread: ThreadId,
    /// 呼び出された入口のアドレス (例外の発生位置に使う)。
    pub eip: u32,
    /// スタックから読んだ引数。
    pub args: &'a [u32],
}

/// 処理の関数。生の関数の型 (`for<'a> fn(..)`) を欄に持つと、表の一行の名前を読むだけで Flux が
/// 止まるので、名前のある型に包む。
#[derive(Clone, Copy, Debug)]
pub struct Handler(pub fn(&mut Windows, &mut Env<'_>, &Call<'_>) -> Result<Reply, End>);

/// 互換層が関数を実装する DLL。名前の比べ方 (大文字と小文字・拡張子) を一か所に置き、表の行は列挙子で書く。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Dll {
    /// レジストリ。
    Advapi32,
    /// 時間を守る仕事のスレッドの優先度。
    Avrt,
    /// Windows Runtime の初期化。
    Combase,
    /// アプリのモデル (kernel.appcore)。
    Appcore,
    /// コモンコントロール。
    Comctl32,
    /// DNS の名前。
    Dnsapi,
    /// 実行ファイルの像の検査和。
    Imagehlp,
    /// DirectX Media Object のメディアの型。
    Msdmo,
    /// RPC の UUID と文字列。
    Rpcrt4,
    /// 証明書と暗号の文字列。
    Crypt32,
    /// 共通のダイアログ (ファイルの名前の見せ方)。
    Comdlg32,
    /// Direct3D 11。
    D3d11,
    /// DirectDraw と Direct3D 7。
    Ddraw,
    /// シェーダーのコンパイラの 47 版。
    D3dcompiler,
    /// D3DX 9 の 35 版。
    D3dx9,
    /// DirectInput の 7 までの版。
    Dinput,
    /// DirectInput 8。
    Dinput8,
    /// DirectSound。
    Dsound,
    /// 画面のアダプタと、画面へ出す鎖。
    Dxgi,
    /// DirectWrite。
    Dwrite,
    /// GDI。
    Gdi32,
    /// 人が触る装置。
    Hid,
    /// GDI+。
    Gdiplus,
    /// プロセス・スレッド・メモリ・ファイル。
    Kernel32,
    /// ネットワークの資源。
    Mpr,
    /// アルファとグラデーションの転送。
    Msimg32,
    /// Video for Windows の DrawDib。
    Msvfw32,
    /// COM の初期化とストリーム。
    Ole32,
    /// OLE の画像。
    Oleaut32,
    /// OpenGL 1.1 のソフトウェアの実装と描画の文脈 (wgl)。
    Opengl32,
    /// 画像の読み書きと変換 (WIC)。
    Windowscodecs,
    /// DirectShow のフィルタグラフ。
    Quartz,
    /// sake の C のランタイム (sake-crt) が呼ぶ sake 自身の口。
    Sake,
    /// 画面の DPI。
    Shcore,
    /// 特別なフォルダ。
    Shell32,
    /// ウィンドウ・メッセージ・入力・資源。
    User32,
    /// ファイルの版の情報。
    Version,
    /// psapi.dll。
    Psapi,
    /// HTTP。
    Winhttp,
    /// 音・時計・ジョイスティック・MCI。
    Winmm,
    /// Windows ソケット。
    Ws2_32,
    /// IME の入力文脈。
    Imm32,
    /// シェルの軽い道具 (自動補完)。
    Shlwapi,
    /// 文字の種類とグリフ (Uniscribe)。
    Usp10,
    /// Direct3D 9。
    D3d9,
    /// d3d8.dll。
    D3d8,
    /// Direct3D 12。
    D3d12,
    /// 音の圧縮の管理。
    Msacm32,
    /// 端末のセッション。
    Wtsapi32,
    /// 視覚のテーマ。
    Uxtheme,
    /// Direct2D。
    D2d1,
    /// XInput 1.3。
    Xinput1_3,
    /// XInput 1.4。
    Xinput1_4,
    /// XInput 9.1.0。
    Xinput9_1_0,
    /// X3DAudio 1.7。
    X3daudio1_7,
    /// XAudio2 2.8。
    Xaudio2_8,
    /// XAudio2 2.9。
    Xaudio2_9,
}

impl Dll {
    /// 全ての DLL。
    pub const ALL: &'static [Dll] = &[
        Dll::Advapi32,
        Dll::Appcore,
        Dll::Avrt,
        Dll::Combase,
        Dll::Comctl32,
        Dll::Comdlg32,
        Dll::Crypt32,
        Dll::D2d1,
        Dll::D3d11,
        Dll::D3d12,
        Dll::D3d8,
        Dll::D3d9,
        Dll::D3dcompiler,
        Dll::D3dx9,
        Dll::Ddraw,
        Dll::Dinput,
        Dll::Dinput8,
        Dll::Dnsapi,
        Dll::Dsound,
        Dll::Dwrite,
        Dll::Dxgi,
        Dll::Gdi32,
        Dll::Gdiplus,
        Dll::Hid,
        Dll::Imagehlp,
        Dll::Imm32,
        Dll::Kernel32,
        Dll::Mpr,
        Dll::Msacm32,
        Dll::Msdmo,
        Dll::Msimg32,
        Dll::Msvfw32,
        Dll::Ole32,
        Dll::Oleaut32,
        Dll::Opengl32,
        Dll::Psapi,
        Dll::Quartz,
        Dll::Rpcrt4,
        Dll::Sake,
        Dll::Shcore,
        Dll::Shell32,
        Dll::Shlwapi,
        Dll::User32,
        Dll::Usp10,
        Dll::Uxtheme,
        Dll::Version,
        Dll::Windowscodecs,
        Dll::Winhttp,
        Dll::Winmm,
        Dll::Ws2_32,
        Dll::Wtsapi32,
        Dll::X3daudio1_7,
        Dll::Xaudio2_8,
        Dll::Xaudio2_9,
        Dll::Xinput1_3,
        Dll::Xinput1_4,
        Dll::Xinput9_1_0,
    ];

    /// モジュールの名前 (小文字、拡張子なし)。
    ///
    /// # 契約
    /// - 後: 小文字で拡張子の無い名前 @test(every_dll_is_named_back)
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Dll::Advapi32 => "advapi32",
            Dll::Avrt => "avrt",
            Dll::Combase => "combase",
            Dll::Appcore => "kernel.appcore",
            Dll::Comctl32 => "comctl32",
            Dll::Crypt32 => "crypt32",
            Dll::Dnsapi => "dnsapi",
            Dll::Imagehlp => "imagehlp",
            Dll::Msdmo => "msdmo",
            Dll::Rpcrt4 => "rpcrt4",
            Dll::Comdlg32 => "comdlg32",
            Dll::D3dcompiler => "d3dcompiler_47",
            Dll::D3d11 => "d3d11",
            Dll::D3dx9 => "d3dx9_35",
            Dll::Ddraw => "ddraw",
            Dll::Dinput => "dinput",
            Dll::Dinput8 => "dinput8",
            Dll::Dsound => "dsound",
            Dll::Dxgi => "dxgi",
            Dll::Dwrite => "dwrite",
            Dll::Gdi32 => "gdi32",
            Dll::Hid => "hid",
            Dll::Gdiplus => "gdiplus",
            Dll::Kernel32 => "kernel32",
            Dll::Mpr => "mpr",
            Dll::Msimg32 => "msimg32",
            Dll::Msvfw32 => "msvfw32",
            Dll::Ole32 => "ole32",
            Dll::Oleaut32 => "oleaut32",
            Dll::Opengl32 => "opengl32",
            Dll::Psapi => "psapi",
            Dll::Quartz => "quartz",
            Dll::Sake => "sake",
            Dll::Shcore => "shcore",
            Dll::Shell32 => "shell32",
            Dll::User32 => "user32",
            Dll::Version => "version",
            Dll::Windowscodecs => "windowscodecs",
            Dll::Winhttp => "winhttp",
            Dll::Winmm => "winmm",
            Dll::Ws2_32 => "ws2_32",
            Dll::Imm32 => "imm32",
            Dll::Shlwapi => "shlwapi",
            Dll::Usp10 => "usp10",
            Dll::D3d8 => "d3d8",
            Dll::D3d9 => "d3d9",
            Dll::D3d12 => "d3d12",
            Dll::Msacm32 => "msacm32",
            Dll::Wtsapi32 => "wtsapi32",
            Dll::Uxtheme => "uxtheme",
            Dll::X3daudio1_7 => "x3daudio1_7",
            Dll::Xaudio2_8 => "xaudio2_8",
            Dll::Xaudio2_9 => "xaudio2_9",
            Dll::D2d1 => "d2d1",
            Dll::Xinput1_3 => "xinput1_3",
            Dll::Xinput1_4 => "xinput1_4",
            Dll::Xinput9_1_0 => "xinput9_1_0",
        }
    }

    /// この DLL の関数の表 (各 `win/<DLL>/mod.rs` の `TABLES`)。
    ///
    /// # 契約
    /// - 後: その DLL の表の全て @test(every_api_is_found_where_the_tables_put_it)
    #[must_use]
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない (決まった表を返すだけ)
    #[flux_rs::spec(fn(Self) -> &[&[Api]])]
    pub(crate) fn builtin_tables(self) -> &'static [&'static [Api]] {
        match self {
            Dll::Advapi32 => &super::advapi32::TABLES,
            Dll::Avrt => &super::avrt::TABLES,
            Dll::Combase => &super::combase::TABLES,
            Dll::Appcore => &super::appcore::TABLES,
            Dll::Comctl32 => &super::comctl32::TABLES,
            Dll::Crypt32 => &super::crypt32::TABLES,
            Dll::Dnsapi => &super::dnsapi::TABLES,
            Dll::Imagehlp => &super::imagehlp::TABLES,
            Dll::Msdmo => &super::msdmo::TABLES,
            Dll::Rpcrt4 => &super::rpcrt4::TABLES,
            Dll::Comdlg32 => &super::comdlg32::TABLES,
            Dll::D3dcompiler => &super::d3dcompiler::TABLES,
            Dll::D3d11 => &super::d3d11::TABLES,
            Dll::D3dx9 => &super::d3dx9::TABLES,
            Dll::Ddraw => &super::ddraw::TABLES,
            Dll::Dinput => &super::dinput::TABLES,
            Dll::Dinput8 => &super::dinput8::TABLES,
            Dll::Dsound => &super::dsound::TABLES,
            Dll::Dxgi => &super::dxgi::TABLES,
            Dll::Dwrite => &super::dwrite::TABLES,
            Dll::Gdi32 => &super::gdi32::TABLES,
            Dll::Hid => &super::hid::TABLES,
            Dll::Gdiplus => &[],
            Dll::Kernel32 => &super::kernel32::TABLES,
            Dll::Mpr => &super::mpr::TABLES,
            Dll::Msimg32 => &super::msimg32::TABLES,
            Dll::Msvfw32 => &super::msvfw32::TABLES,
            Dll::Ole32 => &super::ole32::TABLES,
            Dll::Oleaut32 => &super::oleaut32::TABLES,
            Dll::Opengl32 => &super::opengl32::TABLES,
            Dll::Psapi => &super::psapi::TABLES,
            Dll::Quartz => &super::quartz::TABLES,
            Dll::Sake => &super::crt::TABLES,
            Dll::Shcore => &super::shcore::TABLES,
            Dll::Shell32 => &super::shell32::TABLES,
            Dll::User32 => &super::user32::TABLES,
            Dll::Version => &super::version::TABLES,
            Dll::Windowscodecs => &super::windowscodecs::TABLES,
            Dll::Winhttp => &super::winhttp::TABLES,
            Dll::Winmm => &super::winmm::TABLES,
            Dll::Ws2_32 => &super::ws2_32::TABLES,
            Dll::Imm32 => &super::imm32::TABLES,
            Dll::Shlwapi => &super::shlwapi::TABLES,
            Dll::Usp10 => &super::usp10::TABLES,
            Dll::D3d8 => &super::d3d8::TABLES,
            Dll::D3d9 => &super::d3d9::TABLES,
            Dll::D3d12 => &super::d3d12::TABLES,
            Dll::Msacm32 => &super::msacm32::TABLES,
            Dll::Uxtheme => &super::uxtheme::TABLES,
            Dll::D2d1 => &super::d2d1::TABLES,
            Dll::Wtsapi32 => &super::wtsapi32::TABLES,
            Dll::X3daudio1_7 => &super::x3daudio1_7::TABLES,
            Dll::Xaudio2_8 => &super::xaudio2_8::TABLES,
            Dll::Xaudio2_9 => &super::xaudio2_9::TABLES,
            Dll::Xinput1_3 => &super::xinput1_3::TABLES,
            Dll::Xinput1_4 => &super::xinput1_4::TABLES,
            Dll::Xinput9_1_0 => &super::xinput9_1_0::TABLES,
        }
    }

    /// import の名前 (大文字と小文字を区別しない、`.dll` は有っても無くても良い) の DLL。
    ///
    /// # 契約
    /// - 拒む: 互換層が実装しない DLL なら `None`
    /// - 後: 名前の一致する DLL @test(every_dll_is_named_back)
    #[must_use]
    pub fn named(module: &str) -> Option<Dll> {
        let bare = match module.len().checked_sub(4).and_then(|at| module.split_at_checked(at)) {
            Some((stem, extension)) if extension.eq_ignore_ascii_case(".dll") => stem,
            _ => module,
        };
        Dll::ALL.iter().copied().find(|dll| dll.name().eq_ignore_ascii_case(bare))
    }
}

/// 表の一行。同じ DLL の中で名前は一意 (試験 names_are_unique_within_a_module) なので、DLL と名前で同じ行とみなす。
#[derive(Clone, Copy, Debug)]
pub struct Api {
    /// モジュール。
    pub module: Dll,
    /// 関数の名前。
    pub name: &'static str,
    /// 引数の数 (stdcall で呼び出し先が捨てる 4 バイトの数)。
    pub args: u8,
    /// 処理。
    pub call: Handler,
    /// プロセスで一度だけの user32 の準備 (GetSystemMetrics の最初の呼び出しなど) との関わり。
    pub first_use: FirstUse,
    /// 呼ぶと Windows が DLL を読み込む動作。
    pub(in crate::win) deeds: Deeds,
}

impl PartialEq for Api {
    fn eq(&self, other: &Self) -> bool {
        self.module == other.module && self.name == other.name
    }
}

impl Eq for Api {}

/// user32 の関数を前に呼んだことが、プロセスで一度だけの準備 ([`crate::win::user32::frame::MetricsOnce`]) の
/// 観測をどう変えるか。表の行が持ち、関数の名前を比べない。user32 でない行は [`FirstUse::Outside`]。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstUse {
    /// user32 の関数ではない (準備に関わらない)。
    Outside,
    /// GetSystemMetrics: 準備そのもの (呼んだ後の状態は自分で決める)。
    Metrics,
    /// SystemParametersInfoA: GetSystemMetrics と準備を共にする (guest/spifirst.c)。
    SharesMetrics,
    /// LoadStringW: GetSystemMetrics だけで使える観測 (guest/metricwide)。
    WideString,
    /// 他の user32 の関数。前に呼んでも最初の GetSystemMetrics (`called`) と最初の SM_CXSIZE (`sized`) が
    /// 最後のエラーを 0 にすることを測ったかどうか。
    Prefix {
        /// 最初の GetSystemMetrics の前置きとして測った (guest/metricfirst.c など)。
        called: Measured,
        /// 最初の SM_CXSIZE・SPI_GETNONCLIENTMETRICS の前置きとして測った (guest/spi.c・spikrkr.c)。
        sized: Measured,
    },
}

/// 前置きとして Windows 実機で測ったか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measured {
    /// 測った。
    Yes,
    /// 測っていない (先に呼ぶと準備の状態が分からなくなる)。
    No,
}

impl FirstUse {
    /// 測っていない user32 の関数 (表の行の既定)。
    pub const UNMEASURED: FirstUse = FirstUse::Prefix { called: Measured::No, sized: Measured::No };
    /// 最初の GetSystemMetrics の前置きとしてだけ測った。
    pub const CALLED: FirstUse = FirstUse::Prefix { called: Measured::Yes, sized: Measured::No };
    /// 最初の SM_CXSIZE の前置きとしてだけ測った。
    pub const SIZED: FirstUse = FirstUse::Prefix { called: Measured::No, sized: Measured::Yes };
    /// 両方の前置きとして測った。
    pub const BOTH: FirstUse = FirstUse::Prefix { called: Measured::Yes, sized: Measured::Yes };
}

/// 呼び出したスレッドと位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct At {
    /// 呼び出したスレッド。
    pub(crate) thread: ThreadId,
    /// 呼び出された入口のアドレス。
    pub(crate) eip: u32,
}

/// 表の一行を作る。引数の数は処理の関数の引数の配列の長さから決める (表に数を書かない)。user32 の行は
/// 一度だけの準備との関わり ([`FirstUse`]) を四つ目に書ける (書かなければ測っていない関数)。sake の口の行も、user32 の関数の
/// 互換層の側 (kernelbase.dll の PeekMessageA の遅い道など) なら書ける。他の DLL の行は関わらない。呼ぶと Windows が DLL を
/// 読み込む関数の行は、終わりに `loads <動作>` を書く ([`crate::win::companions::Deed`]。docs/measured/psapi.md)。
macro_rules! api {
    ($dll:ident, $name:literal, $handler:expr, loads $deed:ident) => {
        $crate::win::api::api!(@row $dll, $name, $handler, $crate::win::api::first_use!($dll), $crate::win::companions::Deeds::of($crate::win::companions::Deed::$deed))
    };
    ($dll:ident, $name:literal, typed $handler:expr, loads $deed:ident) => {{
        const _: () = $crate::win::ctx::typed_args(&$handler);
        $crate::win::api::api!(@row $dll, $name, $handler, $crate::win::api::first_use!($dll), $crate::win::companions::Deeds::of($crate::win::companions::Deed::$deed))
    }};
    ($dll:ident, $name:literal, typed $handler:expr) => {{
        const _: () = $crate::win::ctx::typed_args(&$handler);
        $crate::win::api::api!(@row $dll, $name, $handler, $crate::win::api::first_use!($dll), $crate::win::companions::Deeds::NONE)
    }};
    (User32, $name:literal, $handler:expr, $first:expr, loads $deed:ident) => {
        $crate::win::api::api!(@row User32, $name, $handler, $first, $crate::win::companions::Deeds::of($crate::win::companions::Deed::$deed))
    };
    (User32, $name:literal, $handler:expr, $first:expr) => {
        $crate::win::api::api!(@row User32, $name, $handler, $first, $crate::win::companions::Deeds::NONE)
    };
    (Sake, $name:literal, $handler:expr, $first:expr) => {
        $crate::win::api::api!(@row Sake, $name, $handler, $first, $crate::win::companions::Deeds::NONE)
    };
    ($dll:ident, $name:literal, $handler:expr) => {
        $crate::win::api::api!(@row $dll, $name, $handler, $crate::win::api::first_use!($dll), $crate::win::companions::Deeds::NONE)
    };
    (@row $dll:ident, $name:literal, $handler:expr, $first:expr, $deeds:expr) => {
        Api {
            module: $crate::win::api::Dll::$dll,
            name: $name,
            args: $crate::win::ctx::args_of(&$handler),
            call: $crate::win::api::Handler(|win, env, call| $crate::win::ctx::dispatch($handler, win, env, call)),
            first_use: $first,
            deeds: $deeds,
        }
    };
}
pub(crate) use api;

/// 一度だけの準備との関わりを書かない行の [`FirstUse`]: user32 なら測っていない関数、他の DLL なら関わらない。
macro_rules! first_use {
    (User32) => {
        $crate::win::api::FirstUse::UNMEASURED
    };
    ($dll:ident) => {
        $crate::win::api::FirstUse::Outside
    };
}
pub(crate) use first_use;

/// 表の中の関数を探す。
///
/// # 契約
/// - 拒む: `module` の表に無ければ `None`
/// - 後: `module` の表にある、その名前の関数 @test(every_api_is_found_where_the_tables_put_it)
#[must_use]
pub fn find(module: Dll, name: &str) -> Option<&'static Api> {
    module.builtin_tables().iter().find_map(|apis| apis.iter().find(|spec| spec.name == name))
}

/// Windows の export に名前の無い序数の関数 (モジュール、序数、互換層での名前)。名前のある序数は、測った表
/// ([`crate::win::exports::by_ordinal`]、guest/ordinals.golden) の名前で引くので、ここに書かない。
pub static ORDINALS: &[(Dll, u16, &str)] = &[
    (Dll::Shlwapi, 198, "SHSearchMapInt"),
    (Dll::Shlwapi, 208, "FDSA_Initialize"),
    (Dll::Shlwapi, 209, "FDSA_Destroy"),
    (Dll::Shlwapi, 210, "FDSA_InsertItem"),
    (Dll::Shlwapi, 211, "FDSA_DeleteItem"),
    (Dll::Xinput1_3, 100, "XInputGetStateEx"),
    (Dll::Xinput1_4, 100, "XInputGetStateEx"),
];

/// `module` の表 `tables` の、import の記号 (名前か序数) の関数 ([`crate::win::leaf::Leaves::find_symbol`] の中身)。
///
/// # 契約
/// - 拒む: なし
/// - 後: 名前なら表のその名前の関数、序数なら Windows の export のその序数の名前 (名前の無い序数は [`ORDINALS`] の名前) の関数。無ければ `None` @test(every_ordinal_names_an_api) @test(sake::guests olepicture::the_default_host_matches_windows)
pub(crate) fn find_symbol_in(tables: &'static [&'static [Api]], module: Dll, symbol: &crate::pe::Symbol) -> Option<&'static Api> {
    let find = |name: &str| tables.iter().find_map(|apis| apis.iter().find(|spec| spec.name == name));
    match symbol {
        crate::pe::Symbol::Name(name) => find(name),
        crate::pe::Symbol::Ordinal(ordinal) => {
            if let Some(crate::win::exports::Exported::Named(name)) = crate::win::exports::by_ordinal(module.name(), *ordinal) {
                return find(name);
            }
            let (_, _, name) = ORDINALS.iter().find(|(owner, number, _)| *owner == module && number == ordinal)?;
            find(name)
        }
    }
}

/// `module` の関数 (その DLL の表の順に)。
///
/// # 契約
/// - 後: `module` の表の関数を、表の順に @test(every_api_is_found_where_the_tables_put_it)
#[must_use]
pub fn module(module: Dll) -> Vec<&'static Api> {
    let mut found: Vec<&'static Api> = Vec::new();
    for apis in module.builtin_tables() {
        found.extend(apis.iter());
    }
    found
}

/// その API の、扱わない使い方 `case` での終わり。
pub(crate) fn unsupported(api: &'static str, case: impl Into<Case>) -> End {
    End::Unsupported(Unsupported::Api { api, case: case.into() })
}

/// バイト列の `index` 番目の little-endian の i32。範囲が無ければ 0。
///
/// # 契約
/// - 後: `index * 4` からの 4 バイトの i32。4 バイト無ければ 0 @test(sake::guests gdirect::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない @test(sake::guests gdirect::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (届かなければ 0 — パニックしない)
#[flux_rs::spec(fn(&[u8], usize) -> i32)]
pub(crate) fn le_i32_at(bytes: &[u8], index: usize) -> i32 {
    let at = index.saturating_mul(4);
    bytes.get(at..at.saturating_add(4)).and_then(|part| part.try_into().ok()).map_or(0, i32::from_le_bytes)
}

/// ゲストの RECT `addr` から 4 つの語 [左, 上, 右, 下] を読む。読めなければ、呼び出し元のスレッドの
/// アクセス違反の例外 (`Err` の返事)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: [左, 上, 右, 下]。読めなければ呼び出し元のスレッドの access violation の答え @test(sake::guests gdirect::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(ProcessId, &mut Env, At, u32) -> Result<Result<[i32; 4], Reply>, End>)]
pub(crate) fn read_rect_16(process: ProcessId, env: &mut Env<'_>, at: At, addr: u32) -> Result<Result<[i32; 4], Reply>, End> {
    let bytes = match abi::read_value::<[u8; 16]>(process, env, Va::new(addr)).or_raise(at)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(Err(reply)),
    };
    Ok(Ok([le_i32_at(&bytes, 0), le_i32_at(&bytes, 1), le_i32_at(&bytes, 2), le_i32_at(&bytes, 3)]))
}

pub(crate) const TRUE: u32 = 1;
pub(crate) const FALSE: u32 = 0;
/// 現在のプロセスと現在のスレッドを表す疑似ハンドル。
pub(super) const CURRENT_PROCESS: u32 = 0xFFFF_FFFF;
pub(super) const CURRENT_THREAD: u32 = 0xFFFF_FFFE;

/// 疑似ハンドルを通常のハンドルの代わりに渡された。
#[flux_rs::spec(fn(&str, u32) -> Result<(), End>)]
pub(super) fn pseudo(api: &'static str, value: u32) -> Result<(), End> {
    if value == CURRENT_PROCESS || value == CURRENT_THREAD {
        return Err(unsupported(api, CoreCase::PseudoHandle));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::leaf::Leaves;

    #[test]
    fn names_are_unique_within_a_module() {
        for &dll in Dll::ALL {
            let all: Vec<&Api> = Leaves::BUILTIN.tables(dll).iter().flat_map(|apis| apis.iter()).collect();
            for (index, api) in all.iter().enumerate() {
                assert_eq!(api.module, dll, "{} は {dll:?} の表にある", api.name);
                assert!(all.iter().skip(index.saturating_add(1)).all(|other| other.name != api.name), "{}", api.name);
                assert!(usize::from(api.args) <= MAX_ARGS, "{}", api.name);
            }
        }
    }

    #[test]
    fn every_api_is_found_where_the_tables_put_it() {
        for &dll in Dll::ALL {
            let listed: Vec<*const Api> = module(dll).into_iter().map(core::ptr::from_ref).collect();
            let expected: Vec<*const Api> = dll.builtin_tables().iter().flat_map(|apis| apis.iter()).map(core::ptr::from_ref).collect();
            assert_eq!(listed, expected, "{dll:?}");
            for api in Leaves::BUILTIN.tables(dll).iter().flat_map(|apis| apis.iter()) {
                let symbol = crate::pe::Symbol::Name(api.name.to_owned());
                assert!(Leaves::BUILTIN.find_symbol(dll, &symbol).is_some_and(|got| core::ptr::eq(got, api)), "{}", api.name);
            }
        }
        assert!(find(Dll::Kernel32, "NoSuchFunction").is_none());
        assert!(find(Dll::User32, "GetTickCount").is_none());
    }

    #[test]
    fn every_ordinal_names_an_api() {
        use crate::win::exports::{Exported, by_ordinal};
        for &(module, ordinal, name) in ORDINALS {
            assert_eq!(Leaves::BUILTIN.find_symbol(module, &crate::pe::Symbol::Ordinal(ordinal)), find(module, name), "{module:?} #{ordinal}");
            assert!(find(module, name).is_some(), "{module:?}!{name}");
            // 測った DLL の名前のある序数と無い序数は、手で書く表に置かない。
            assert!(matches!(by_ordinal(module.name(), ordinal), None | Some(Exported::Nameless)), "{module:?} #{ordinal}");
        }
        for (module, ordinal, name) in [(Dll::Comctl32, 17, "InitCommonControls"), (Dll::Dsound, 11, "DirectSoundCreate8"), (Dll::Oleaut32, 418, "OleLoadPicture"), (Dll::Ws2_32, 115, "WSAStartup")] {
            assert!(find(module, name).is_some(), "{module:?}!{name}");
            assert_eq!(Leaves::BUILTIN.find_symbol(module, &crate::pe::Symbol::Ordinal(ordinal)), find(module, name), "{module:?} #{ordinal}");
        }
        assert!(Leaves::BUILTIN.find_symbol(Dll::Oleaut32, &crate::pe::Symbol::Ordinal(1)).is_none());
    }

    #[test]
    fn every_dll_is_named_back() {
        for &dll in Dll::ALL {
            let name = dll.name();
            assert_eq!(name, name.to_ascii_lowercase());
            for spelled in [name.to_owned(), name.to_ascii_uppercase(), format!("{name}.dll"), format!("{}.DLL", name.to_ascii_uppercase())] {
                assert_eq!(Dll::named(&spelled), Some(dll), "{spelled}");
            }
            let interfaces = crate::win::ole32::com::INTERFACES.iter().any(|interface| interface.module == dll);
            assert!(!Leaves::BUILTIN.tables(dll).is_empty() || interfaces, "{name} の関数もインターフェイスも表に無い");
        }
        for other in ["", ".dll", "msvcrt", "kernel32.ocx", "kernel32.dl", "kernel32.dll.dll"] {
            assert_eq!(Dll::named(other), None, "{other}");
        }
    }

}
