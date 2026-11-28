//! sake の試験基盤。guest/ の C のゲストをビルドした実行ファイルと、ゲストが読むデータを渡す。
//!
//! 同じ実行ファイルを Windows 実機でも動かし、`guest/*.golden` (Windows 実機の標準出力) と
//! 比べる。CI の `windows` ジョブが実機の側を確かめる。

pub mod synth;

/// 縦断シナリオのゲスト (`guest/headless.c`)。
pub const HEADLESS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/headless.exe"));

/// 縦断シナリオのゲストが C:\data.txt として読む内容。
pub const HEADLESS_DATA: &[u8] = include_bytes!("../../../guest/data.txt");

/// 縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const HEADLESS_GOLDEN: &[u8] = include_bytes!("../../../guest/headless.golden");

/// 縦断シナリオのゲストの終了コード。
pub const HEADLESS_EXIT: u32 = 42;

/// 読み出しを待つスレッドを残してプロセスが終了するゲスト (`guest/exit_during_read.c`)。
/// 偽のホストでだけ使う。
pub const EXIT_DURING_READ: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/exit_during_read.exe"));

/// ウィンドウとメッセージの縦断シナリオのゲスト (`guest/window.c`)。
pub const WINDOW: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/window.exe"));

/// ウィンドウとメッセージの縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const WINDOW_GOLDEN: &[u8] = include_bytes!("../../../guest/window.golden");

/// ウィンドウとメッセージの縦断シナリオのゲストの終了コード。
pub const WINDOW_EXIT: u32 = 42;

/// GDI と DIB の縦断シナリオのゲスト (`guest/gdi.c`)。
pub const GDI: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gdi.exe"));

/// GDI と DIB の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const GDI_GOLDEN: &[u8] = include_bytes!("../../../guest/gdi.golden");

/// GDI と DIB の縦断シナリオのゲストの終了コード。
pub const GDI_EXIT: u32 = 42;

/// 音声の縦断シナリオのゲスト (`guest/audio.c`)。
pub const AUDIO: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/audio.exe"));

/// 音声の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const AUDIO_GOLDEN: &[u8] = include_bytes!("../../../guest/audio.golden");

/// 音声の縦断シナリオのゲストの終了コード。
pub const AUDIO_EXIT: u32 = 42;

/// 入力の縦断シナリオのゲスト (`guest/input.c`)。
pub const INPUT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/input.exe"));

/// 入力の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const INPUT_GOLDEN: &[u8] = include_bytes!("../../../guest/input.golden");

/// 入力の縦断シナリオのゲストの終了コード。
pub const INPUT_EXIT: u32 = 42;

/// 小さな GUI の縦断シナリオのゲスト (`guest/gui.c`)。
pub const GUI: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gui.exe"));

/// 小さな GUI の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const GUI_GOLDEN: &[u8] = include_bytes!("../../../guest/gui.golden");

/// 小さな GUI の縦断シナリオのゲストの終了コード。
pub const GUI_EXIT: u32 = 42;

/// DirectDraw の縦断シナリオのゲスト (`guest/ddraw.c`)。
pub const DDRAW: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ddraw.exe"));

/// DirectDraw の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const DDRAW_GOLDEN: &[u8] = include_bytes!("../../../guest/ddraw.golden");

/// DirectDraw の縦断シナリオのゲストの終了コード。
pub const DDRAW_EXIT: u32 = 42;

/// 計算の縦断シナリオのゲスト (`guest/compute.c`。性能のゲートの代表)。
pub const COMPUTE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/compute.exe"));

/// 計算の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const COMPUTE_GOLDEN: &[u8] = include_bytes!("../../../guest/compute.golden");

/// 計算の縦断シナリオのゲストの終了コード。
pub const COMPUTE_EXIT: u32 = 42;

/// TLS の縦断シナリオのゲスト (`guest/tls.c`)。
pub const TLS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/tls.exe"));

/// TLS の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const TLS_GOLDEN: &[u8] = include_bytes!("../../../guest/tls.golden");

/// TLS の縦断シナリオのゲストの終了コード。
pub const TLS_EXIT: u32 = 42;

/// クリティカルセクションの縦断シナリオのゲスト (`guest/critsec.c`)。
pub const CRITSEC: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/critsec.exe"));

/// クリティカルセクションの縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const CRITSEC_GOLDEN: &[u8] = include_bytes!("../../../guest/critsec.golden");

/// クリティカルセクションの縦断シナリオのゲストの終了コード。
pub const CRITSEC_EXIT: u32 = 42;
