//! 型つきの API の引数。ゲストの語を、使い方が型で決まる値にする。
//!
//! 生の `u32` は [`FromArg`] でないので、`api!` の表の行の処理の引数にできない。
//!
//! ```compile_fail,E0277
//! fn argument<T: sake::win::args::FromArg>() {}
//! argument::<u32>();
//! ```
//!
//! A 版と W 版の文字列は別の型で、取り違えると通らない。
//!
//! ```compile_fail,E0308
//! use sake::win::args::{Ansi, TextIn, Wide};
//! fn wide(_: TextIn<Wide>) {}
//! fn mixed(text: TextIn<Ansi>) {
//!     wide(text);
//! }
//! ```
//!
//! 読む文字列は書き先にできない。
//!
//! ```compile_fail,E0308
//! use sake::win::args::{Ansi, TextIn, TextOut};
//! fn write(_: TextOut<Ansi>) {}
//! fn swapped(source: TextIn<Ansi>) {
//!     write(source);
//! }
//! ```

use std::marker::PhantomData;

use crate::guest::Va;

/// 表の行の処理が引数に取れる型。スタックの 4 バイトの語一つから作る。整数そのもの (`u32` など) には実装しない。
pub trait FromArg: Sized {
    /// 語 `raw` を型にする。
    fn from_arg(raw: u32) -> Self;

    /// 描く先の DC のハンドル ([`Hdc`]) なら、その値。メタファイルの DC には描けないので、処理を呼ぶ前にこれで断る。
    fn drawing_dc(&self) -> Option<u32> {
        None
    }
}

/// ゲストが渡した入れ物の大きさ (バイトか要素の数)。数としての意味は処理の関数が決める。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capacity(pub u32);

impl Capacity {
    /// ゲストの渡した数。
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

/// ANSI のコードページのバイトの文字列。
#[derive(Clone, Copy, Debug)]
pub struct Ansi;

/// UTF-16 の文字列。
#[derive(Clone, Copy, Debug)]
pub struct Wide;

/// 読む文字列の番地 (`LPCSTR`・`LPCWSTR`)。渡した時点では読まない。
#[derive(Clone, Copy, Debug)]
pub struct TextIn<E>(Va, PhantomData<E>);

/// 書く文字列の置き場の番地 (`LPSTR`・`LPWSTR`)。
#[derive(Clone, Copy, Debug)]
pub struct TextOut<E>(Va, PhantomData<E>);

/// 読んでから書く 32 ビットの値の置き場の番地。
#[derive(Clone, Copy, Debug)]
pub struct WordInOut(Va);

/// AvSetMmThreadCharacteristics が渡したハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaskHandle(u32);

impl<E> TextIn<E> {
    /// 番地。
    ///
    /// # 契約
    /// - 後: 受け取った語の番地 @test(sake::guests lstr::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (持っているものを返すだけ)
    #[must_use]
    pub const fn va(self) -> Va {
        self.0
    }
}

impl<E> TextOut<E> {
    /// 番地。
    ///
    /// # 契約
    /// - 後: 受け取った語の番地 @test(sake::guests lstr::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (持っているものを返すだけ)
    #[must_use]
    pub const fn va(self) -> Va {
        self.0
    }
}

impl WordInOut {
    /// 番地。
    ///
    /// # 契約
    /// - 後: 受け取った語の番地 @test(sake::guests lstr::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (持っているものを返すだけ)
    #[must_use]
    pub const fn va(self) -> Va {
        self.0
    }
}

impl TaskHandle {
    /// ハンドルの値。
    ///
    /// # 契約
    /// - 後: 受け取った語 @test(sake::guests avrtset::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (持っているものを返すだけ)
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

/// 意味の違う語を、別の型にする。取り違えた引数はコンパイルが通らない。符号つきの値は `i32` で持ち、負の値を大きな正の数と読み違えない。
#[macro_export]
macro_rules! word_args {
    ($word:ident, $make:expr; $($(#[$doc:meta])+ $name:ident),+ $(,)?) => {$(
        $(#[$doc])+
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct $name(pub $word);

        impl $crate::win::args::FromArg for $name {
            ///
            /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
            fn from_arg(raw: u32) -> Self {
                $name($make(raw))
            }
        }
    )+};
}

/// デバイスコンテキストのハンドル (HDC)。これを受け取る関数はメタファイルの DC を扱わない ([`FromArg::drawing_dc`])。扱う関数は
/// [`RecordableDc`] を受け取る。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hdc(pub u32);

impl FromArg for Hdc {
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    fn from_arg(raw: u32) -> Self {
        Hdc(raw)
    }

    fn drawing_dc(&self) -> Option<u32> {
        Some(self.0)
    }
}

/// ウィンドウのハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, sake_save::Save)]
#[save(transparent)]
pub struct Hwnd(pub u32);

word_args! {
    i32, u32::cast_signed;
    /// 画面か画像の上の、一つの向きの位置 (符号つき)。
    Coord,
    /// 伸幅に掛ける分子か分母 (ScaleWindowExtEx・ScaleViewportExtEx)。
    Factor,
    /// 一つの向きの大きさ (符号つき)。
    Extent,
    /// 描画器の仕事の順 (IDXGIDevice の GPUThreadPriority)。
    WorkOrder,
    /// OpenGL の名前に渡す整数の値 (GLint)。
    GlInt,
    /// 待機可能タイマの周期 (ミリ秒、符号つき)。
    Period,
}

word_args! {
    u32, std::convert::identity;
    /// 一つの向きの大きさ (符号なし)。
    Span,
    /// 画像の中の、一つの向きの位置 (符号なし)。
    Pixel,
    /// x64 のプログラムの 64 ビットの値の、下の 32 ビット。
    WideLow,
    /// x64 のプログラムの 64 ビットの値の、上の 32 ビット。
    WideHigh,
    /// バイトの並びを替える 32 ビットの値 (htonl・ntohl)。
    HostLong,
    /// バイトの並びを替える 16 ビットの値 (htons・ntohs)。
    HostShort,
    /// IPv4 の住所の値 (IN_ADDR)。
    InAddr,
    /// 特別なフォルダの番号 (CSIDL)。
    Csidl,
    /// モジュールのハンドル (HINSTANCE)。
    Hinstance,
    /// IME の入力の文脈のハンドル (HIMC)。
    Himc,
    /// メタファイルの DC も受け取る関数のデバイスコンテキストのハンドル (HDC)。
    RecordableDc,
    /// バッファ描画のハンドル (HPAINTBUFFER)。
    PaintBuffer,
    /// バッファ描画の画素の形の番号。
    BufferFormat,
    /// 透明度の値 (BYTE の引数)。
    Alpha,
    /// ロケールの番号 (LCID)。
    LocaleNumber,
    /// ウィンソックのエラーの番号。
    ErrorCode,
    /// ソケットのアドレスの族。
    AddressFamily,
    /// ソケットの種類。
    SocketKind,
    /// ソケットのプロトコルの番号。
    Protocol,
    /// ソケットのハンドル (SOCKET)。
    SocketHandle,
    /// ソケットの指定の段。
    SockOptLevel,
    /// ソケットの指定の番号。
    SockOptName,
    /// ソケットの制御の番号。
    IoctlCode,
    /// 求める Winsock の版の語。
    WsaVersion,
    /// 暗号の提供者かハッシュか鍵のハンドル (HCRYPTPROV・HCRYPTHASH・HCRYPTKEY)。
    Hcrypt,
    /// 構造の版の番号。
    Revision,
    /// 動きを選ぶ旗 (dwFlags)。
    Flags,
    /// 問う情報の種類の番号。
    InfoClass,
    /// 暗号の提供者の種類の番号。
    ProviderType,
    /// 暗号のアルゴリズムの番号 (ALG_ID)。
    AlgorithmId,
    /// Win32 の BOOL (0 でなければ真)。
    Bool32,
    /// VARIANT_BOOL の語 (値は下の 16 ビットだけ)。
    VariantBool,
    /// よく知られた SID の種類の番号。
    SidKind,
    /// SID の副機関の値。
    SubAuthority,
    /// SID の副機関の数 (BYTE の引数)。
    SidParts,
    /// レジストリのキーのハンドル (HKEY)。
    Hkey,
    /// 予約の引数 (0 を渡す決まり)。
    Reserved,
    /// 開き方や作り方の指定のビット (Options)。
    Options,
    /// 求める権利のビット (アクセスマスク)。
    AccessMask,
    /// 並びの何番目かの番号。
    Index,
    /// 値の種類の番号。
    ValueType,
    /// COM のオブジェクトの番地 (方法の最初の引数)。
    ComObject,
    /// SHAllocShared のブロックのハンドル。
    SharedBlock,
    /// グローバルメモリのハンドル (HGLOBAL)。
    Hglobal,
    /// 画像の並びのハンドル (HIMAGELIST)。
    ImageList,
    /// ビットマップのハンドル (HBITMAP)。
    Hbitmap,
    /// 領域のハンドル (HRGN)。
    Hrgn,
    /// ブラシのハンドル (HBRUSH)。
    Hbrush,
    /// パレットのハンドル (HPALETTE)。
    Hpalette,
    /// 色空間のハンドル (HCOLORSPACE)。
    Hcolorspace,
    /// 画素の合わせ方の番号 (三項の ROP)。
    RasterOp,
    /// 重ね方 (BLENDFUNCTION の 4 バイト)。
    Blend,
    /// 色の値 (COLORREF)。
    Color,
    /// スクロールバーの種類 (SB_HORZ など)。
    ScrollBar,
    /// プロパティシートのページのハンドル (HPROPSHEETPAGE)。
    PropertyPage,
    /// ACM のドライバーかストリームのハンドルか番号 (HACMOBJ・HACMDRIVERID)。
    AcmHandle,
    /// 呼び返す関数へそのまま渡す値。
    Param,
    /// プロセスの番号 (ID)。
    ProcessNumber,
    /// ストリームの位置か、64 ビットの値の片方の語。
    Offset,
    /// 位置をどこから数えるか (STREAM_SEEK・FILE_BEGIN など)。
    SeekOrigin,
    /// 値で渡した 64 ビットの数の下の語。
    LowHalf,
    /// 値で渡した 64 ビットの数の上の語。
    HighHalf,
    /// 待つ時間 (ミリ秒)。
    Millis,
    /// 音の出口のハンドルか番号 (HWAVEOUT)。
    WaveOut,
    /// ミキサーのハンドルか番号 (HMIXEROBJ)。
    Mixer,
    /// マルチメディアファイルのハンドル (HMMIO)。
    MmioHandle,
    /// 四文字の符号 (FOURCC)。
    Fourcc,
    /// 装置の番号。
    DeviceNumber,
    /// 時計の番号。
    TimerNumber,
    /// 送る知らせの番号。
    MessageNumber,
    /// 知らせの一つ目の値 (WPARAM)。
    Wparam,
    /// 知らせの二つ目の値 (LPARAM)。
    Lparam,
    /// 知らせの答え (LRESULT)。
    Lresult,
    /// ウィンドウかクラスの LONG・WORD の置き場へ書く値。
    WindowWord,
    /// 見た目の部品の組のハンドル (HTHEME)。
    Htheme,
    /// メニューのハンドル (HMENU)。
    Hmenu,
    /// メニューの項目の番号か位置 (子のメニューのハンドルのこともある)。
    MenuItem,
    /// アクセラレーターの表のハンドル (HACCEL)。
    Haccel,
    /// アイコンかカーソルのハンドル (HICON・HCURSOR)。
    Hicon,
    /// ファイルの属性のビット (FILE_ATTRIBUTE_)。
    FileAttributes,
    /// ヒープのハンドル。
    HeapHandle,
    /// 開いたファイルの番号 (HFILE)。
    Hfile,
    /// ページの保護の番号 (PAGE_)。
    Protection,
    /// 終わりの番号 (終了コード)。
    ExitNumber,
    /// 例外の番号。
    ExceptionCode,
    /// 文字コードのバイト (BYTE の引数)。
    CharByte,
    /// 頼む優先度の番号。
    PriorityNumber,
    /// Direct3D の形式の番号 (D3DFORMAT)。
    D3dFormat,
    /// Direct3D の置き場所の番号 (D3DPOOL)。
    D3dPool,
    /// Direct3D 8 のシェーダの番号。
    ShaderNumber,
    /// Direct3D の状態の塊の番号。
    StateBlockNumber,
    /// 仮想キーの番号。
    VirtualKey,
    /// キーの走査の番号。
    ScanCode,
    /// キーボードの配列のハンドル (HKL)。
    Hkl,
    /// クリップボードの形式の番号。
    ClipboardFormat,
    /// スレッドの番号 (ID)。
    ThreadNumber,
    /// ウィンドウのフックのハンドル (HHOOK)。
    HookHandle,
    /// 文字コードのページの番号。
    CodePageNumber,
    /// 機器の知らせの登録のハンドル (HDEVNOTIFY)。
    DeviceNotify,
    /// ウィンドウの見せ方の番号 (SW_)。
    ShowCommand,
    /// 単精度の浮動小数点の数のビット列。
    SingleBits,
    /// 画素の形式 (DXGI_FORMAT)。
    DxgiFormat,
    /// 装置に求める機能の段階 (D3D_FEATURE_LEVEL)。
    FeatureLevel,
    /// 数えるか比べるだけの数。
    Number,
    /// ゲストの渡した長さ (バイトか字の数)。
    DataLength,
    /// 表示装置のハンドル (HMONITOR)。
    Hmonitor,
    /// DrawDib のハンドル (HDRAWDIB)。
    DrawDib,
    /// OpenGL の名前の番号 (GLenum)。
    GlEnum,
    /// OpenGL のビットの組 (GLbitfield とマスク)。
    GlBits,
    /// OpenGL の色の成分 (GLuint)。
    Shade,
    /// 列挙から選んだ一つの番号。
    EnumNumber,
    /// 呼ぶ先のメソッドへそのまま渡す語。
    Passed,
    /// GDI+ のブラシ。
    GpBrush,
    /// GDI+ の描く先。
    GpGraphics,
    /// GDI+ の行列。
    GpMatrix,
    /// GDI+ のペン。
    GpPen,
    /// GDI+ のフォント。
    GpFont,
    /// GDI+ の書体。
    GpFamily,
    /// GDI+ の文字列の書式。
    GpFormat,
    /// GDI+ の書体の集まり。
    GpCollection,
    /// GDI+ の画像。
    GpImage,
    /// GDI+ の線の端の形。
    GpCap,
    /// GDI+ の領域。
    GpRegion,
    /// GDI+ のパス。
    GpPath,
    /// GDI+ の画像の描き方。
    GpAttributes,
    /// sake の quartz.dll が開いた動画の番号。
    MovieNumber,
}

/// 並べても取り違えにならない値 (番地にも番号にもハンドルにもならない数か、中を見ずに渡す語)。同じ種類の値の配列は、そのまま処理の関数の引数にできる。
pub trait Scalar: Sized {
    /// 語 `raw` の値。1 バイトと 2 バイトの整数は語の下の方だけを使い、上のビットは呼び出し側のごみ (stdcall)。
    fn from_scalar(raw: u32) -> Self;
}

/// 整数の [`Scalar`]。
macro_rules! whole_scalars {
    ($($number:ident [$($low:ident),+]),+) => {$(
        impl Scalar for $number {
            ///
            /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
            fn from_scalar(raw: u32) -> Self {
                let [$($low,)+ ..] = raw.to_le_bytes();
                $number::from_le_bytes([$($low),+])
            }
        }
    )+};
}

whole_scalars!(i8 [b0], u8 [b0], i16 [b0, b1], u16 [b0, b1], i32 [b0, b1, b2, b3]);

/// 語をそのまま移す型の [`Scalar`] と [`FromArg`]。
macro_rules! moved_words {
    ($trait:ident :: $from:ident; $($name:ty = $make:expr),+ $(,)?) => {$(
        impl $trait for $name {
            ///
            /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
            fn $from(raw: u32) -> Self {
                $make(raw)
            }
        }
    )+};
}

moved_words!(Scalar::from_scalar; f32 = f32::from_bits, Shade = Shade, Passed = Passed);

moved_words! {
    FromArg::from_arg;
    f32 = f32::from_bits,
    sake_vector::real::Real = sake_vector::real::Real::from_bits,
    Va = Va::new,
    Capacity = Capacity,
    Hwnd = Hwnd,
    crate::win::handles::Handle = crate::win::handles::Handle,
}

impl<E> FromArg for TextIn<E> {
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    fn from_arg(raw: u32) -> Self {
        TextIn(Va::new(raw), PhantomData)
    }
}

impl<E> FromArg for TextOut<E> {
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    fn from_arg(raw: u32) -> Self {
        TextOut(Va::new(raw), PhantomData)
    }
}

impl FromArg for WordInOut {
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    fn from_arg(raw: u32) -> Self {
        WordInOut(Va::new(raw))
    }
}

impl FromArg for TaskHandle {
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    fn from_arg(raw: u32) -> Self {
        TaskHandle(raw)
    }
}
