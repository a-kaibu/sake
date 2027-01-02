//! 意味ごとに分けた、一語の引数の型。

crate::word_args! {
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

crate::word_args! {
    u32, core::convert::identity;
    /// 一つの向きの大きさ (符号なし)。
    Span,
    /// 画像の中の、一つの向きの位置 (符号なし)。
    Pixel,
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
    /// ExtFloodFill の塗り方の番号。
    FloodKind,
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
    /// SID を指す値 (PSID)。型の表ではハンドルで、下の 32 ビットを読む。
    Psid,
    /// セキュリティ記述子を指す値 (PSECURITY_DESCRIPTOR)。型の表ではハンドルで、下の 32 ビットを読む。
    Psd,
    /// 資源の場所のハンドル (HRSRC)。
    Hrsrc,
    /// UTF-16 の一単位の値 (WCHAR の引数)。
    WideUnit,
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
    /// GDI+ の画像の効果。
    GpEffect,
    /// sake の quartz.dll が開いた動画の番号。
    MovieNumber,
}
