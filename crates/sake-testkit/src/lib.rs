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

/// ベンチの台本の駆動のゲスト (`guest/benchclick.c`): `BENCH-WAIT 1 click` と書いてクリックを待つ。
/// Windows 実機ではクリックする者がいないので golden を持たない。
pub const BENCHCLICK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/benchclick.exe"));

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

/// DirectSound の縦断シナリオのゲスト (`guest/dsound.c`)。
pub const DSOUND: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/dsound.exe"));

/// DirectSound の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const DSOUND_GOLDEN: &[u8] = include_bytes!("../../../guest/dsound.golden");

/// DirectSound の縦断シナリオのゲストの終了コード。
pub const DSOUND_EXIT: u32 = 42;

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

/// Direct3D の版の行列のゲスト (`guest/d3dver.c`)。
pub const D3DVER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3dver.exe"));
/// `d3dver` の終了コード。
pub const D3DVER_EXIT: u32 = 42;
/// `d3dver` の Windows での出力。
pub const D3DVER_GOLDEN: &[u8] = include_bytes!("../../../guest/d3dver.golden");

/// Direct3D 7 の装置の作成のゲスト (`guest/d3d7dev.c`)。
pub const D3D7DEV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7dev.exe"));

/// Direct3D 7 の装置の作成のゲストが Windows で書く出力。
pub const D3D7DEV_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7dev.golden");

/// `d3d7draw` の終了のコード。
pub const D3D7DRAW_EXIT: u32 = 42;

/// Direct3D 7 の描画の基礎のゲスト (`guest/d3d7draw.c`)。
pub const D3D7DRAW: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7draw.exe"));

/// `d3d7draw` の Windows での出力。
pub const D3D7DRAW_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7draw.golden");

/// `d3d7tri` の終了のコード。
pub const D3D7TRI_EXIT: u32 = 42;

/// Direct3D 7 の三角形のラスタライズのゲスト (`guest/d3d7tri.c`)。
pub const D3D7TRI: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7tri.exe"));

/// `d3d7tri` の Windows での出力。
pub const D3D7TRI_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7tri.golden");

/// `d3d7line` の終了のコード。
pub const D3D7LINE_EXIT: u32 = 42;

/// Direct3D 7 のラインと三角形の追加の規則のゲスト (`guest/d3d7line.c`)。
pub const D3D7LINE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7line.exe"));

/// `d3d7line` の Windows での出力。
pub const D3D7LINE_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7line.golden");

/// `d3d7fmt` の終了のコード。
pub const D3D7FMT_EXIT: u32 = 42;

/// Direct3D 7 のテクスチャの形式の列挙のゲスト (`guest/d3d7fmt.c`)。
pub const D3D7FMT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7fmt.exe"));

/// `d3d7fmt` の Windows での出力。
pub const D3D7FMT_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7fmt.golden");

/// `d3d7rt` の終了のコード。
pub const D3D7RT_EXIT: u32 = 42;

/// Direct3D 7 の描画先の差し替えと z バッファのゲスト (`guest/d3d7rt.c`)。
pub const D3D7RT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7rt.exe"));

/// `d3d7rt` の Windows での出力。
pub const D3D7RT_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7rt.golden");

/// `d3d7vp` の終了のコード。
pub const D3D7VP_EXIT: u32 = 42;

/// Direct3D 7 のビューポートと変換のゲスト (`guest/d3d7vp.c`)。
pub const D3D7VP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7vp.exe"));

/// `d3d7vp` の Windows での出力。
pub const D3D7VP_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7vp.golden");

/// `d3d7tex` の終了のコード。
pub const D3D7TEX_EXIT: u32 = 42;

/// Direct3D 7 のテクスチャのゲスト (`guest/d3d7tex.c`)。
pub const D3D7TEX: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7tex.exe"));

/// `d3d7tex` の Windows での出力。
pub const D3D7TEX_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7tex.golden");

/// `d3d7idx` の終了のコード。
pub const D3D7IDX_EXIT: u32 = 42;

/// Direct3D 7 の索引のある描画のゲスト (`guest/d3d7idx.c`)。
pub const D3D7IDX: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7idx.exe"));

/// `d3d7idx` の Windows での出力。
pub const D3D7IDX_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7idx.golden");

/// `d3d7blend` の終了のコード。
pub const D3D7BLEND_EXIT: u32 = 42;

/// Direct3D 7 のアルファブレンドのゲスト (`guest/d3d7blend.c`)。
pub const D3D7BLEND: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7blend.exe"));

/// `d3d7blend` の Windows での出力。
pub const D3D7BLEND_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7blend.golden");

/// `d3d7atest` の終了のコード。
pub const D3D7ATEST_EXIT: u32 = 42;

/// Direct3D 7 のアルファテストのゲスト (`guest/d3d7atest.c`)。
pub const D3D7ATEST: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7atest.exe"));

/// `d3d7atest` の Windows での出力。
pub const D3D7ATEST_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7atest.golden");

/// `d3d7tss` の終了のコード。
pub const D3D7TSS_EXIT: u32 = 42;

/// Direct3D 7 のテクスチャのステージのステートのゲスト (`guest/d3d7tss.c`)。
pub const D3D7TSS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7tss.exe"));

/// `d3d7tss` の Windows での出力。
pub const D3D7TSS_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7tss.golden");

/// `d3d7tex32` の終了のコード。
pub const D3D7TEX32_EXIT: u32 = 42;

/// Direct3D 7 の 32 ビットのテクスチャとアルファのゲスト (`guest/d3d7tex32.c`)。
pub const D3D7TEX32: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7tex32.exe"));

/// `d3d7tex32` の Windows での出力。
pub const D3D7TEX32_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7tex32.golden");

/// `d3d7xform` の終了のコード。
pub const D3D7XFORM_EXIT: u32 = 42;

/// `d3d7vert` の終了のコード。
pub const D3D7VERT_EXIT: u32 = 42;

/// `d3d7light` の終了のコード。
pub const D3D7LIGHT_EXIT: u32 = 42;

/// Direct3D 7 のライティングのゲスト (`guest/d3d7light.c`)。
pub const D3D7LIGHT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7light.exe"));

/// `d3d7light` の Windows での出力。
pub const D3D7LIGHT_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7light.golden");

/// `d3d7zbuf` の終了のコード。
pub const D3D7ZBUF_EXIT: u32 = 42;

/// Direct3D 7 の深度のゲスト (`guest/d3d7zbuf.c`)。
pub const D3D7ZBUF: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7zbuf.exe"));

/// `d3d7zbuf` の Windows での出力。
pub const D3D7ZBUF_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7zbuf.golden");

/// `d3d7pv` の終了のコード。
pub const D3D7PV_EXIT: u32 = 42;

/// Direct3D 7 の ProcessVertices のゲスト (`guest/d3d7pv.c`)。
pub const D3D7PV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7pv.exe"));

/// `d3d7pv` の Windows での出力。
pub const D3D7PV_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7pv.golden");

/// `d3d7pvs` の終了のコード。
pub const D3D7PVS_EXIT: u32 = 42;

/// Direct3D 7 の ProcessVerticesStrided のゲスト (`guest/d3d7pvs.c`)。
pub const D3D7PVS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7pvs.exe"));

/// `d3d7pvs` の Windows での出力。
pub const D3D7PVS_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7pvs.golden");

/// `d3d7clip` の終了のコード。
pub const D3D7LOAD_EXIT: u32 = 42;

/// Direct3D 7 の残りの小さいスロットのゲスト (`guest/d3d7load.c`)。
pub const D3D7LOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7load.exe"));

/// `d3d7load` の Windows での出力。
pub const D3D7LOAD_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7load.golden");

/// `d3d7load` の終了のコード。
pub const D3D7DPS_EXIT: u32 = 42;

/// Direct3D 7 の strided の描画のゲスト (`guest/d3d7dps.c`)。
pub const D3D7DPS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7dps.exe"));

/// `d3d7dps` の Windows での出力。
pub const D3D7DPS_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7dps.golden");

/// `d3d7dps` の終了のコード。
pub const D3D7CLIP_EXIT: u32 = 42;

/// Direct3D 7 のクリップの状態と面のゲスト (`guest/d3d7clip.c`)。
pub const D3D7CLIP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7clip.exe"));

/// `d3d7clip` の Windows での出力。
pub const D3D7CLIP_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7clip.golden");

/// `d3d7sb` の終了のコード。
pub const D3D7SB_EXIT: u32 = 42;

/// Direct3D 7 の状態ブロックのゲスト (`guest/d3d7sb.c`)。
pub const D3D7SB: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7sb.exe"));

/// `d3d7sb` の Windows での出力。
pub const D3D7SB_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7sb.golden");

/// `d3d7misc` の終了のコード。
pub const D3D7MISC_EXIT: u32 = 42;

/// Direct3D 7 の小さいスロット群のゲスト (`guest/d3d7misc.c`)。
pub const D3D7MISC: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7misc.exe"));

/// `d3d7misc` の Windows での出力。
pub const D3D7MISC_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7misc.golden");

/// `d3d7fog` の終了のコード。
pub const D3D7FOG_EXIT: u32 = 42;

/// Direct3D 7 のフォグのゲスト (`guest/d3d7fog.c`)。
pub const D3D7FOG: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7fog.exe"));

/// `d3d7fog` の Windows での出力。
pub const D3D7FOG_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7fog.golden");

/// `d3d7csv` の終了のコード。
pub const D3D7CSV_EXIT: u32 = 42;

/// Direct3D 7 の ComputeSphereVisibility のゲスト (`guest/d3d7csv.c`)。
pub const D3D7CSV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7csv.exe"));

/// `d3d7csv` の Windows での出力。
pub const D3D7CSV_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7csv.golden");

/// Direct3D 7 の MultiplyTransform のゲスト (`guest/d3d7xform.c`)。
pub const D3D7XFORM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7xform.exe"));

/// `d3d7xform` の Windows での出力。
pub const D3D7XFORM_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7xform.golden");

/// Direct3D 7 の変換のパイプラインのゲスト (`guest/d3d7vert.c`)。
pub const D3D7VERT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7vert.exe"));

/// `d3d7vert` の Windows での出力。
pub const D3D7VERT_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7vert.golden");

/// `d3d7vb` の終了のコード。
pub const D3D7VB_EXIT: u32 = 42;

/// Direct3D 7 の頂点バッファのゲスト (`guest/d3d7vb.c`)。
pub const D3D7VB: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7vb.exe"));

/// `d3d7vb` の Windows での出力。
pub const D3D7VB_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7vb.golden");

/// `d3d7ckey` の終了のコード。
pub const D3D7CKEY_EXIT: u32 = 42;

/// Direct3D 7 のテクスチャのカラーキーのゲスト (`guest/d3d7ckey.c`)。
pub const D3D7CKEY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7ckey.exe"));

/// `d3d7ckey` の Windows での出力。
pub const D3D7CKEY_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7ckey.golden");

/// Direct3D 7 の装置の作成のゲストの終了コード。
pub const D3D7DEV_EXIT: u32 = 42;

/// Direct3D 7 の装置の列挙のゲスト (`guest/d3d7enum.c`)。
pub const D3D7ENUM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/d3d7enum.exe"));

/// Direct3D 7 の装置の列挙のゲストが Windows 実機で書く標準出力。
pub const D3D7ENUM_GOLDEN: &[u8] = include_bytes!("../../../guest/d3d7enum.golden");

/// Direct3D 7 の装置の列挙のゲストの終了コード。
pub const D3D7ENUM_EXIT: u32 = 42;

/// DirectDraw の面の GetDC の縦断シナリオのゲスト (`guest/dddc.c`)。
pub const DDDC: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/dddc.exe"));
/// DirectDraw の Lock の矩形の意味論のゲスト (`guest/ddlock.c`)。
pub const DDLOCK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ddlock.exe"));
/// DirectDraw の Blt の色のキーのゲスト (`guest/ddkey.c`)。
pub const DDKEY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ddkey.exe"));
/// DirectDraw のクリッパの矩形のリストのゲスト (`guest/ddclip.c`)。
pub const DDCLIP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ddclip.exe"));
/// DirectDraw の重なり合う転送のゲスト (`guest/ddover.c`)。
pub const DDOVER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ddover.exe"));
/// DirectDraw の拡大と縮小の写像のゲスト (`guest/ddstretch.c`)。
pub const DDSTRETCH: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ddstretch.exe"));
/// GDI の網かけのブラシのゲスト (`guest/gdihatch.c`)。
pub const GDIHATCH: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gdihatch.exe"));
/// GDI のビットマップのブラシのゲスト (`guest/gdipat.c`)。
pub const GDIPAT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gdipat.exe"));
/// GDI の AlphaBlend のゲスト (`guest/gdiblend.c`)。
pub const GDIBLEND: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gdiblend.exe"));
/// GDI の TransparentBlt のゲスト (`guest/gditrans.c`)。
pub const GDITRANS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gditrans.exe"));
/// GDI の MaskBlt のゲスト (`guest/gdimask.c`)。
pub const GDIMASK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gdimask.exe"));
/// GDI の PlgBlt のゲスト (`guest/gdiplg.c`)。
pub const GDIPLG: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gdiplg.exe"));
/// GDI の GradientFill のゲスト (`guest/gdigrad.c`)。
pub const GDIGRAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gdigrad.exe"));
/// GDI の StretchBlt のゲスト (`guest/gdistr.c`)。
pub const GDISTR: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gdistr.exe"));
/// GDI の LineTo と Rectangle のゲスト (`guest/gdiline.c`)。
pub const GDILINE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gdiline.exe"));
/// GDI の Ellipse のゲスト (`guest/gdicurve.c`)。
pub const GDICURVE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gdicurve.exe"));
/// GDI の Ellipse の走査のゲスト (`guest/gdiellsweep.c`)。
pub const GDIELLSWEEP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gdiellsweep.exe"));
/// GDI の Polygon のゲスト (`guest/gdipoly.c`)。
pub const GDIPOLY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gdipoly.exe"));
/// GDI の RoundRect のゲスト (`guest/gdiround.c`)。
pub const GDIROUND: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gdiround.exe"));
/// GDI の Polyline と FrameRect のゲスト (`guest/gdiframe.c`)。
pub const GDIFRAME: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gdiframe.exe"));
/// GDI の GetDIBits と SetDIBits のゲスト (`guest/gdibits.c`)。
pub const GDIBITS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gdibits.exe"));
/// GDI の StretchDIBits のゲスト (`guest/gdistretch.c`)。
pub const GDISTRETCH: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gdistretch.exe"));
/// GDI の SetDIBitsToDevice のゲスト (`guest/gditodev.c`)。
pub const GDITODEV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gditodev.exe"));
/// GDI の属性を読む関数のゲスト (`guest/gdiget.c`)。
pub const GDIGET: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gdiget.exe"));
/// user32 の RECT の関数のゲスト (`guest/gdirect.c`)。
pub const GDIRECT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gdirect.exe"));
/// GDI の円弧のゲスト (`guest/gdiarc.c`)。
pub const GDIARC: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gdiarc.exe"));
/// GDI の領域のゲスト (`guest/gdirgn.c`)。
pub const GDIRGN: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gdirgn.exe"));
/// GDI の領域の残りのゲスト (`guest/gdirgn2.c`)。
pub const GDIRGN2: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gdirgn2.exe"));
/// GDI の楕円の領域のゲスト (`guest/gdiellrgn.c`)。
pub const GDIELLRGN: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gdiellrgn.exe"));
/// gdiellrgn の Windows 実機の出力。
pub const GDIELLRGN_GOLDEN: &[u8] = include_bytes!("../../../guest/gdiellrgn.golden");
/// GDI の切り抜きと領域まわりのゲスト (`guest/gdiclip.c`)。
pub const GDICLIP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gdiclip.exe"));
/// GDI のテキストの計測まわりのゲスト (`guest/gditext.c`)。
pub const GDITEXT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gditext.exe"));

/// GDI のフォントとテキストの計測のゲスト (`guest/gdifont.c`)。
pub const GDIFONT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gdifont.exe"));

/// GDI のテキスト描画のゲスト (`guest/gdidraw.c`)。
pub const GDIDRAW: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gdidraw.exe"));
/// DirectDraw の色表の縦断シナリオのゲスト (`guest/ddpal.c`)。
pub const DDPAL: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ddpal.exe"));
/// DirectDraw の Flip の連鎖の縦断シナリオのゲスト (`guest/ddflip.c`)。
pub const DDFLIP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ddflip.exe"));

/// DirectDraw の Flip の連鎖の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const DDFLIP_GOLDEN: &[u8] = include_bytes!("../../../guest/ddflip.golden");
/// Windows の実機で測った ddpal の出力。
pub const DDPAL_GOLDEN: &[u8] = include_bytes!("../../../guest/ddpal.golden");
/// Windows の実機で測った dddc の出力。
pub const DDDC_GOLDEN: &[u8] = include_bytes!("../../../guest/dddc.golden");
/// Windows の実機で測った ddlock の出力。
pub const DDLOCK_GOLDEN: &[u8] = include_bytes!("../../../guest/ddlock.golden");
/// Windows の実機で測った ddkey の出力。
pub const DDKEY_GOLDEN: &[u8] = include_bytes!("../../../guest/ddkey.golden");
/// Windows の実機で測った ddclip の出力。
pub const DDCLIP_GOLDEN: &[u8] = include_bytes!("../../../guest/ddclip.golden");
/// Windows の実機で測った ddover の出力。
pub const DDOVER_GOLDEN: &[u8] = include_bytes!("../../../guest/ddover.golden");
/// Windows の実機で測った ddstretch の出力。
pub const DDSTRETCH_GOLDEN: &[u8] = include_bytes!("../../../guest/ddstretch.golden");
/// Windows の実機で測った gdihatch の出力。
pub const GDIHATCH_GOLDEN: &[u8] = include_bytes!("../../../guest/gdihatch.golden");
/// Windows の実機で測った gdipat の出力。
pub const GDIPAT_GOLDEN: &[u8] = include_bytes!("../../../guest/gdipat.golden");
/// Windows の実機で測った gdiblend の出力。
pub const GDIBLEND_GOLDEN: &[u8] = include_bytes!("../../../guest/gdiblend.golden");
/// Windows の実機で測った gditrans の出力。
pub const GDITRANS_GOLDEN: &[u8] = include_bytes!("../../../guest/gditrans.golden");
/// Windows の実機で測った gdimask の出力。
pub const GDIMASK_GOLDEN: &[u8] = include_bytes!("../../../guest/gdimask.golden");
/// Windows の実機で測った gdiplg の出力。
pub const GDIPLG_GOLDEN: &[u8] = include_bytes!("../../../guest/gdiplg.golden");
/// Windows の実機で測った gdigrad の出力。
pub const GDIGRAD_GOLDEN: &[u8] = include_bytes!("../../../guest/gdigrad.golden");
/// Windows の実機で測った gdistr の出力。
pub const GDISTR_GOLDEN: &[u8] = include_bytes!("../../../guest/gdistr.golden");
/// Windows の実機で測った gdiline の出力。
pub const GDILINE_GOLDEN: &[u8] = include_bytes!("../../../guest/gdiline.golden");
/// Windows の実機で測った gdicurve の出力。
pub const GDICURVE_GOLDEN: &[u8] = include_bytes!("../../../guest/gdicurve.golden");
/// Windows の実機で測った gdiellsweep の出力。
pub const GDIELLSWEEP_GOLDEN: &[u8] = include_bytes!("../../../guest/gdiellsweep.golden");
/// Windows の実機で測った gdipoly の出力。
pub const GDIPOLY_GOLDEN: &[u8] = include_bytes!("../../../guest/gdipoly.golden");
/// Windows の実機で測った gdiround の出力。
pub const GDIROUND_GOLDEN: &[u8] = include_bytes!("../../../guest/gdiround.golden");
/// Windows の実機で測った gdiframe の出力。
pub const GDIFRAME_GOLDEN: &[u8] = include_bytes!("../../../guest/gdiframe.golden");
/// Windows の実機で測った gdibits の出力。
pub const GDIBITS_GOLDEN: &[u8] = include_bytes!("../../../guest/gdibits.golden");
/// Windows の実機で測った gdistretch の出力。
pub const GDISTRETCH_GOLDEN: &[u8] = include_bytes!("../../../guest/gdistretch.golden");
/// Windows の実機で測った gditodev の出力。
pub const GDITODEV_GOLDEN: &[u8] = include_bytes!("../../../guest/gditodev.golden");
/// Windows の実機で測った gdiget の出力。
pub const GDIGET_GOLDEN: &[u8] = include_bytes!("../../../guest/gdiget.golden");
/// Windows の実機で測った gdirect の出力。
pub const GDIRECT_GOLDEN: &[u8] = include_bytes!("../../../guest/gdirect.golden");
/// Windows の実機で測った gdiarc の出力。
pub const GDIARC_GOLDEN: &[u8] = include_bytes!("../../../guest/gdiarc.golden");
/// Windows の実機で測った gdirgn の出力。
pub const GDIRGN_GOLDEN: &[u8] = include_bytes!("../../../guest/gdirgn.golden");
/// Windows の実機で測った gdirgn2 の出力。
pub const GDIRGN2_GOLDEN: &[u8] = include_bytes!("../../../guest/gdirgn2.golden");
/// Windows の実機で測った gdiclip の出力。
pub const GDICLIP_GOLDEN: &[u8] = include_bytes!("../../../guest/gdiclip.golden");
/// Windows の実機で測った gditext の出力。
pub const GDITEXT_GOLDEN: &[u8] = include_bytes!("../../../guest/gditext.golden");
/// Windows の実機で測った gdifont の出力。
pub const GDIFONT_GOLDEN: &[u8] = include_bytes!("../../../guest/gdifont.golden");

/// Windows の実機で測った gdidraw の出力。
pub const GDIDRAW_GOLDEN: &[u8] = include_bytes!("../../../guest/gdidraw.golden");
/// DirectDraw の面の GetDC の縦断シナリオのゲストの終了コード。
pub const DDDC_EXIT: u32 = 42;
/// DirectDraw の Lock の矩形の意味論のゲストの終了コード。
pub const DDLOCK_EXIT: u32 = 42;
/// DirectDraw の Blt の色のキーのゲストの終了コード。
pub const DDKEY_EXIT: u32 = 42;
/// DirectDraw のクリッパの矩形のリストのゲストの終了コード。
pub const DDCLIP_EXIT: u32 = 42;

/// DirectDraw 7 の照会のゲスト (`guest/ddcaps.c`)。
pub const DDCAPS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ddcaps.exe"));

/// `ddcaps` の Windows での出力。
pub const DDCAPS_GOLDEN: &[u8] = include_bytes!("../../../guest/ddcaps.golden");

/// `ddcaps` の終了のコード。
pub const DDCAPS_EXIT: u32 = 42;

/// DirectDraw 7 の列挙と残量の照会のゲスト (`guest/ddenum.c`)。
pub const DDENUM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ddenum.exe"));

/// `ddenum` の Windows での出力。
pub const DDENUM_GOLDEN: &[u8] = include_bytes!("../../../guest/ddenum.golden");

/// `ddenum` の終了のコード。
pub const DDENUM_EXIT: u32 = 42;

/// DirectDraw 7 の残りの照会のゲスト (`guest/ddquery.c`)。
pub const DDQUERY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ddquery.exe"));

/// `ddquery` の Windows での出力。
pub const DDQUERY_GOLDEN: &[u8] = include_bytes!("../../../guest/ddquery.golden");

/// `ddquery` の終了のコード。
pub const DDQUERY_EXIT: u32 = 42;

/// IDirectDrawSurface7 の照会のゲスト (`guest/ddsurfq.c`)。
pub const DDSURFQ: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ddsurfq.exe"));

/// `ddsurfq` の Windows での出力。
pub const DDSURFQ_GOLDEN: &[u8] = include_bytes!("../../../guest/ddsurfq.golden");

/// `ddsurfq` の終了のコード。
pub const DDSURFQ_EXIT: u32 = 42;

/// DirectDraw 7 の表示モードのゲスト (`guest/ddmode.c`)。
pub const DDMODE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ddmode.exe"));

/// `ddmode` の Windows での出力。
pub const DDMODE_GOLDEN: &[u8] = include_bytes!("../../../guest/ddmode.golden");

/// `ddmode` の終了のコード。
pub const DDMODE_EXIT: u32 = 42;

/// DirectDraw 7 の残りの小さいスロットのゲスト (`guest/ddrest.c`)。
pub const DDREST: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ddrest.exe"));

/// `ddrest` の Windows での出力。
pub const DDREST_GOLDEN: &[u8] = include_bytes!("../../../guest/ddrest.golden");

/// `ddrest` の終了のコード。
pub const DDREST_EXIT: u32 = 42;

/// 古い IDirectDraw (v1) のゲスト (`guest/ddlegacy.c`)。
pub const DDLEGACY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ddlegacy.exe"));

/// `ddlegacy` の Windows での出力。
pub const DDLEGACY_GOLDEN: &[u8] = include_bytes!("../../../guest/ddlegacy.golden");

/// `ddlegacy` の終了のコード。
pub const DDLEGACY_EXIT: u32 = 42;

/// クリッパとパレットの小さいスロットのゲスト (`guest/ddobj.c`)。
pub const DDOBJ: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ddobj.exe"));

/// `ddobj` の Windows での出力。
pub const DDOBJ_GOLDEN: &[u8] = include_bytes!("../../../guest/ddobj.golden");

/// `ddobj` の終了のコード。
pub const DDOBJ_EXIT: u32 = 42;

/// DirectDraw の版の行列のゲスト (`guest/ddver.c`)。
pub const DDVER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ddver.exe"));

/// `ddver` の Windows での出力。
pub const DDVER_GOLDEN: &[u8] = include_bytes!("../../../guest/ddver.golden");

/// `ddver` の終了のコード。
pub const DDVER_EXIT: u32 = 42;
/// DirectDraw の重なり合う転送のゲストの終了コード。
pub const DDOVER_EXIT: u32 = 42;
/// DirectDraw の拡大と縮小の写像のゲストの終了コード。
pub const DDSTRETCH_EXIT: u32 = 42;
/// GDI の網かけのブラシのゲストの終了コード。
pub const GDIHATCH_EXIT: u32 = 42;
/// GDI のビットマップのブラシのゲストの終了コード。
pub const GDIPAT_EXIT: u32 = 42;
/// GDI の AlphaBlend のゲストの終了コード。
pub const GDIBLEND_EXIT: u32 = 42;
/// GDI の TransparentBlt のゲストの終了コード。
pub const GDITRANS_EXIT: u32 = 42;
/// gdimask のゲストの出る番号。
pub const GDIMASK_EXIT: u32 = 42;
/// gdiplg のゲストの出る番号。
pub const GDIPLG_EXIT: u32 = 42;
/// gdigrad のゲストの出る番号。
pub const GDIGRAD_EXIT: u32 = 42;
/// gdistr のゲストの出る番号。
pub const GDISTR_EXIT: u32 = 42;
/// gdiline のゲストの出る番号。
pub const GDILINE_EXIT: u32 = 42;
/// gdicurve のゲストの出る番号。
pub const GDICURVE_EXIT: u32 = 42;
/// gdiellsweep のゲストの出る番号。
pub const GDIELLSWEEP_EXIT: u32 = 42;
/// gdipoly のゲストの出る番号。
pub const GDIPOLY_EXIT: u32 = 42;
/// gdiround のゲストの出る番号。
pub const GDIROUND_EXIT: u32 = 42;
/// gdiframe のゲストの出る番号。
pub const GDIFRAME_EXIT: u32 = 42;
/// gdibits のゲストの出る番号。
pub const GDIBITS_EXIT: u32 = 42;
/// gdistretch のゲストの出る番号。
pub const GDISTRETCH_EXIT: u32 = 42;
/// gditodev のゲストの出る番号。
pub const GDITODEV_EXIT: u32 = 42;
/// gdiget のゲストの出る番号。
pub const GDIGET_EXIT: u32 = 42;
/// gdirect のゲストの出る番号。
pub const GDIRECT_EXIT: u32 = 42;
/// gdiarc のゲストの出る番号。
pub const GDIARC_EXIT: u32 = 42;
/// gdirgn のゲストの出る番号。
pub const GDIRGN_EXIT: u32 = 42;
/// gdirgn2 のゲストの出る番号。
pub const GDIRGN2_EXIT: u32 = 42;
/// gdiellrgn のゲストの出る番号。
pub const GDIELLRGN_EXIT: u32 = 42;
/// gdiclip のゲストの出る番号。
pub const GDICLIP_EXIT: u32 = 42;
/// gditext のゲストの出る番号。
pub const GDITEXT_EXIT: u32 = 42;

/// gdifont の実機での終了コード。
pub const GDIFONT_EXIT: u32 = 42;

/// gdidraw の実機での終了コード。
pub const GDIDRAW_EXIT: u32 = 42;

/// DirectDraw の Flip の連鎖の縦断シナリオのゲストの終了コード。
pub const DDFLIP_EXIT: u32 = 42;
/// DirectDraw の色表の縦断シナリオのゲストの終了コード。
pub const DDPAL_EXIT: u32 = 42;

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

/// スレッドごとの記憶域の番号の縦断シナリオのゲスト (`guest/slots.c`)。
pub const SLOTS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/slots.exe"));

/// スレッドごとの記憶域の番号の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const SLOTS_GOLDEN: &[u8] = include_bytes!("../../../guest/slots.golden");

/// スレッドごとの記憶域の番号の縦断シナリオのゲストの終了コード。
pub const SLOTS_EXIT: u32 = 42;

/// プロセスの名前とコマンド行の縦断シナリオのゲスト (`guest/process.c`)。名前 `process.exe` で動かす。
pub const PROCESS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/process.exe"));

/// プロセスの名前とコマンド行の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const PROCESS_GOLDEN: &[u8] = include_bytes!("../../../guest/process.golden");

/// プロセスの名前とコマンド行の縦断シナリオのゲストの終了コード。
pub const PROCESS_EXIT: u32 = 42;

/// 環境変数の縦断シナリオのゲスト (`guest/environ.c`)。
pub const ENVIRON: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/environ.exe"));

/// 環境変数の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const ENVIRON_GOLDEN: &[u8] = include_bytes!("../../../guest/environ.golden");

/// 環境変数の縦断シナリオのゲストの終了コード。
pub const ENVIRON_EXIT: u32 = 42;

/// ファイルの位置と長さの縦断シナリオのゲスト (`guest/seek.c`)。
pub const SEEK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/seek.exe"));

/// ファイルの位置と長さの縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const SEEK_GOLDEN: &[u8] = include_bytes!("../../../guest/seek.golden");

/// ファイルの位置と長さの縦断シナリオのゲストの終了コード。
pub const SEEK_EXIT: u32 = 42;

/// C のランタイムの流れの縦断シナリオのゲスト (`guest/stdio.c`)。
pub const STDIO: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/stdio.exe"));

/// C のランタイムの流れの縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const STDIO_GOLDEN: &[u8] = include_bytes!("../../../guest/stdio.golden");

/// C のランタイムの流れの縦断シナリオのゲストの終了コード。
pub const STDIO_EXIT: u32 = 42;

/// i386 の msvcrt _read の通常ファイルを四つの手順で読むゲスト。
pub const RAWREAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/rawread.exe"));

/// 実機で許可した数値と順だけの出力 (b/t/w/c の四つの独立した実行)。
pub const RAWREAD_GOLDEN: &[u8] = include_bytes!("../../../guest/rawread.golden");

/// 正常な手順の終了コード (四つとも同じ)。
pub const RAWREAD_EXIT: u32 = 42;

/// C のランタイムの書式つきの書き出しの縦断シナリオのゲスト (`guest/printf.c`)。
pub const PRINTF: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/printf.exe"));

/// C のランタイムの書式つきの書き出しの縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const PRINTF_GOLDEN: &[u8] = include_bytes!("../../../guest/printf.golden");

/// C のランタイムの書式つきの書き出しの縦断シナリオのゲストの終了コード。
pub const PRINTF_EXIT: u32 = 42;

/// スレッドを終えることの縦断シナリオのゲスト (`guest/threadexit.c`)。
pub const THREADEXIT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/threadexit.exe"));

/// スレッドを終えることの縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const THREADEXIT_GOLDEN: &[u8] = include_bytes!("../../../guest/threadexit.golden");

/// スレッドを終えることの縦断シナリオのゲストの終了コード。
pub const THREADEXIT_EXIT: u32 = 42;

/// 非局所の飛び越しの縦断シナリオのゲスト (`guest/jump.c`)。
pub const JUMP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/jump.exe"));

/// 非局所の飛び越しの縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const JUMP_GOLDEN: &[u8] = include_bytes!("../../../guest/jump.golden");

/// 非局所の飛び越しの縦断シナリオのゲストの終了コード。
pub const JUMP_EXIT: u32 = 42;

/// "C" のロケールとエラーの文のゲスト (`guest/locale.c`)。
pub const LOCALE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/locale.exe"));

/// "C" のロケールとエラーの文のゲストが Windows 実機で書く標準出力。
pub const LOCALE_GOLDEN: &[u8] = include_bytes!("../../../guest/locale.golden");

/// "C" のロケールとエラーの文のゲストの終了コード。
pub const LOCALE_EXIT: u32 = 42;

/// msvcrt の中の錠のゲスト (`guest/locks.c`)。
pub const LOCKS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/locks.exe"));

/// msvcrt の中の錠のゲストが Windows 実機で書く標準出力。
pub const LOCKS_GOLDEN: &[u8] = include_bytes!("../../../guest/locks.golden");

/// msvcrt の中の錠のゲストの終了コード。
pub const LOCKS_EXIT: u32 = 42;

/// 文字から浮動小数点数のゲスト (`guest/atof.c`)。
pub const ATOF: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/atof.exe"));

/// 文字から浮動小数点数のゲストが Windows 実機で書く標準出力。
pub const ATOF_GOLDEN: &[u8] = include_bytes!("../../../guest/atof.golden");

/// 文字から浮動小数点数のゲストの終了コード。
pub const ATOF_EXIT: u32 = 42;

/// 合図のゲスト (`guest/signal.c`)。
pub const SIGNAL: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/signal.exe"));

/// 合図のゲストが Windows 実機で書く標準出力。
pub const SIGNAL_GOLDEN: &[u8] = include_bytes!("../../../guest/signal.golden");

/// 合図のゲストの終了コード。
pub const SIGNAL_EXIT: u32 = 42;

/// 異常な終わりのゲスト (`guest/abort.c`)。
pub const ABORT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/abort.exe"));

/// 異常な終わりのゲストが Windows 実機で書く標準出力。
pub const ABORT_GOLDEN: &[u8] = include_bytes!("../../../guest/abort.golden");

/// 異常な終わりのゲストが Windows 実機で書く標準エラー。
pub const ABORT_STDERR: &[u8] = include_bytes!("../../../guest/abort.stderr");

/// 異常な終わりのゲストの終了コード (abort の 3)。
pub const ABORT_EXIT: u32 = 3;

/// 実行時のエラーで終わることのゲスト (`guest/amsgexit.c`)。
pub const AMSGEXIT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/amsgexit.exe"));

/// 実行時のエラーで終わることのゲストが Windows 実機で書く標準出力。
pub const AMSGEXIT_GOLDEN: &[u8] = include_bytes!("../../../guest/amsgexit.golden");

/// 実行時のエラーで終わることのゲストが Windows 実機で書く標準エラー。
pub const AMSGEXIT_STDERR: &[u8] = include_bytes!("../../../guest/amsgexit.stderr");

/// 実行時のエラーで終わることのゲストの終了コード (_amsg_exit の 255)。
pub const AMSGEXIT_EXIT: u32 = 255;

/// モジュールと起動の情報のゲスト (`guest/modules.c`)。
pub const MODULES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/modules.exe"));

/// モジュールと起動の情報のゲストが Windows 実機で書く標準出力。
pub const MODULES_GOLDEN: &[u8] = include_bytes!("../../../guest/modules.golden");

/// モジュールと起動の情報のゲストの終了コード。
pub const MODULES_EXIT: u32 = 42;

/// mutex の縦断シナリオのゲスト (`guest/mutex.c`)。
pub const MUTEX: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/mutex.exe"));

/// mutex の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const MUTEX_GOLDEN: &[u8] = include_bytes!("../../../guest/mutex.golden");

/// mutex の縦断シナリオのゲストの終了コード。
pub const MUTEX_EXIT: u32 = 42;

/// 壁時計と時刻の変換の縦断シナリオのゲスト (`guest/clock.c`)。
pub const CLOCK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/clock.exe"));

/// 壁時計と時刻の変換の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const CLOCK_GOLDEN: &[u8] = include_bytes!("../../../guest/clock.golden");

/// 壁時計と時刻の変換の縦断シナリオのゲストの終了コード。
pub const CLOCK_EXIT: u32 = 42;

/// 後からの読み込みの縦断シナリオのゲスト (`guest/dynamic.c`)。
pub const DYNAMIC: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/dynamic.exe"));

/// 後からの読み込みの縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const DYNAMIC_GOLDEN: &[u8] = include_bytes!("../../../guest/dynamic.golden");

/// 後からの読み込みの縦断シナリオのゲストの終了コード。
pub const DYNAMIC_EXIT: u32 = 42;

/// マルチメディアの時計のゲスト (`guest/mmtimer.c`)。
pub const MMTIMER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/mmtimer.exe"));

/// マルチメディアの時計のゲストが Windows 実機で書く標準出力。
pub const MMTIMER_GOLDEN: &[u8] = include_bytes!("../../../guest/mmtimer.golden");

/// マルチメディアの時計のゲストの終了コード。
pub const MMTIMER_EXIT: u32 = 42;

/// 資源の像のゲスト (`guest/image.c`)。
pub const IMAGE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/image.exe"));

/// 資源の像のゲストが Windows 実機で書く標準出力。
pub const IMAGE_GOLDEN: &[u8] = include_bytes!("../../../guest/image.golden");

/// 資源の像のゲストの終了コード。
pub const IMAGE_EXIT: u32 = 42;

/// ウィンドウの持つ DCのゲスト (`guest/owndc.c`)。
pub const OWNDC: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/owndc.exe"));

/// ウィンドウの持つ DCのゲストが Windows 実機で書く標準出力。
pub const OWNDC_GOLDEN: &[u8] = include_bytes!("../../../guest/owndc.golden");

/// ウィンドウの持つ DCのゲストの終了コード。
pub const OWNDC_EXIT: u32 = 42;

/// キーボードの配列のゲスト (`guest/keyboard.c`)。
pub const KEYBOARD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/keyboard.exe"));

/// キーボードの配列のゲストが Windows 実機で書く標準出力。
pub const KEYBOARD_GOLDEN: &[u8] = include_bytes!("../../../guest/keyboard.golden");

/// キーボードの配列のゲストの終了コード。
pub const KEYBOARD_EXIT: u32 = 42;

/// 既定の ANSI コードページのゲスト (`guest/acp.c`)。
pub const ACP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/acp.exe"));

/// 既定の ANSI コードページのゲストが Windows 実機で書く標準出力。
pub const ACP_GOLDEN: &[u8] = include_bytes!("../../../guest/acp.golden");

/// 既定の ANSI コードページのゲストの終了コード。
pub const ACP_EXIT: u32 = 42;

/// 多バイトの文字の種類のゲスト (`guest/mbcs.c`)。
pub const MBCS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/mbcs.exe"));

/// 多バイトの文字の種類のゲストが Windows 実機で書く標準出力。
pub const MBCS_GOLDEN: &[u8] = include_bytes!("../../../guest/mbcs.golden");

/// 多バイトの文字の種類のゲストの終了コード。
pub const MBCS_EXIT: u32 = 42;

/// 地域の情報のゲスト (`guest/nls.c`)。
pub const NLS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/nls.exe"));

/// 地域の情報のゲストが Windows 実機で書く標準出力。
pub const NLS_GOLDEN: &[u8] = include_bytes!("../../../guest/nls.golden");

/// 地域の情報のゲストの終了コード。
pub const NLS_EXIT: u32 = 42;

/// OS の版のゲスト (`guest/version.c`)。
pub const VERSION: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/version.exe"));

/// OS の版のゲストが Windows 実機で書く標準出力。
pub const VERSION_GOLDEN: &[u8] = include_bytes!("../../../guest/version.golden");

/// OS の版のゲストの終了コード。
pub const VERSION_EXIT: u32 = 42;

/// 枠つきのウィンドウのゲスト (`guest/frame.c`)。
pub const FRAME: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/frame.exe"));

/// 枠つきのウィンドウのゲストが Windows 実機で書く標準出力。
pub const FRAME_GOLDEN: &[u8] = include_bytes!("../../../guest/frame.golden");

/// 枠つきのウィンドウのゲストの終了コード。
pub const FRAME_EXIT: u32 = 42;

/// SDL 1.2 のウィンドウのゲスト (`guest/sdlwindow.c`)。
pub const SDLWINDOW: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sdlwindow.exe"));

/// SDL 1.2 のウィンドウのゲストが Windows 実機で書く標準出力。
pub const SDLWINDOW_GOLDEN: &[u8] = include_bytes!("../../../guest/sdlwindow.golden");

/// SDL 1.2 のウィンドウのゲストの終了コード。
pub const SDLWINDOW_EXIT: u32 = 42;

/// 画面の調べのゲスト (`guest/screen.c`)。
pub const SCREEN: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/screen.exe"));

/// 画面の調べのゲストが Windows 実機で書く標準出力。
pub const SCREEN_GOLDEN: &[u8] = include_bytes!("../../../guest/screen.golden");

/// 画面の調べのゲストの終了コード。
pub const SCREEN_EXIT: u32 = 42;

/// カーソルのゲスト (`guest/cursor.c`)。
pub const CURSOR: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/cursor.exe"));

/// カーソルのゲストが Windows 実機で書く標準出力。
pub const CURSOR_GOLDEN: &[u8] = include_bytes!("../../../guest/cursor.golden");

/// カーソルのゲストの終了コード。
pub const CURSOR_EXIT: u32 = 42;

/// ジョイスティックのゲスト (`guest/joystick.c`)。
pub const JOYSTICK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/joystick.exe"));

/// ジョイスティックのゲストが Windows 実機で書く標準出力。
pub const JOYSTICK_GOLDEN: &[u8] = include_bytes!("../../../guest/joystick.golden");

/// ジョイスティックのゲストの終了コード。
pub const JOYSTICK_EXIT: u32 = 42;

/// プロセスのヒープのゲスト (`guest/heap.c`)。
pub const HEAP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/heap.exe"));

/// プロセスのヒープのゲストが Windows 実機で書く標準出力。
pub const HEAP_GOLDEN: &[u8] = include_bytes!("../../../guest/heap.golden");

/// プロセスのヒープのゲストの終了コード。
pub const HEAP_EXIT: u32 = 42;

/// 期限の処理の順序のゲスト (`guest/deadlines.c`。Windows 実機の golden は持たない)。
pub const DEADLINES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/deadlines.exe"));

/// セマフォのゲスト (`guest/semaphore.c`)。
pub const SEMAPHORE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/semaphore.exe"));

/// セマフォのゲストが Windows 実機で書く標準出力。
pub const SEMAPHORE_GOLDEN: &[u8] = include_bytes!("../../../guest/semaphore.golden");

/// セマフォのゲストの終了コード。
pub const SEMAPHORE_EXIT: u32 = 42;

/// マウスの離れの追跡のゲスト (`guest/track.c`)。
pub const TRACK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/track.exe"));

/// マウスの離れの追跡のゲストが Windows 実機で書く標準出力。
pub const TRACK_GOLDEN: &[u8] = include_bytes!("../../../guest/track.golden");

/// マウスの離れの追跡のゲストの終了コード。
pub const TRACK_EXIT: u32 = 42;

/// マウスの捕まえのゲスト (`guest/capture.c`)。
pub const CAPTURE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/capture.exe"));

/// マウスの捕まえのゲストが Windows 実機で書く標準出力。
pub const CAPTURE_GOLDEN: &[u8] = include_bytes!("../../../guest/capture.golden");

/// マウスの捕まえのゲストの終了コード。
pub const CAPTURE_EXIT: u32 = 42;

/// 暦 (msvcrt の gmtime・localtime) のゲスト (`guest/calendar.c`)。
pub const CALENDAR: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/calendar.exe"));

/// 暦 (msvcrt の gmtime・localtime) のゲストが Windows 実機で書く標準出力。
pub const CALENDAR_GOLDEN: &[u8] = include_bytes!("../../../guest/calendar.golden");

/// 暦 (msvcrt の gmtime・localtime) のゲストの終了コード。
pub const CALENDAR_EXIT: u32 = 42;

/// 正接 (msvcrt の tan) のゲスト (`guest/tangent.c`)。
pub const TANGENT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/tangent.exe"));

/// 正接 (msvcrt の tan) のゲストが Windows 実機で書く標準出力。
pub const TANGENT_GOLDEN: &[u8] = include_bytes!("../../../guest/tangent.golden");

/// 正接 (msvcrt の tan) のゲストの終了コード。
pub const TANGENT_EXIT: u32 = 42;

/// ディレクトリを作る・消すとファイルを消す縦断シナリオのゲスト (`guest/folders.c`)。
pub const FOLDERS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/folders.exe"));

/// ディレクトリを作る・消すとファイルを消す縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const FOLDERS_GOLDEN: &[u8] = include_bytes!("../../../guest/folders.golden");

/// ディレクトリを作る・消すとファイルを消す縦断シナリオのゲストの終了コード。
pub const FOLDERS_EXIT: u32 = 42;

/// Shift_JIS の名前のファイルとディレクトリの縦断シナリオのゲスト (`guest/sjispath.c`)。
pub const SJISPATH: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sjispath.exe"));

/// 日本語版 Windows 実機 (既定の ANSI コードページ 932) で測ったゲストの標準出力 (guest/*.ja-golden)。CI の
/// Windows 実機は 1252 なので CI では出し直さず、sake も 932 で動かして比べる (型で 1252 の比べ方と分ける)。
pub struct JapaneseGolden(pub &'static [u8]);

/// Shift_JIS の名前の縦断シナリオのゲストが日本語版 Windows 実機で書く標準出力。
pub const SJISPATH_GOLDEN: JapaneseGolden = JapaneseGolden(include_bytes!("../../../guest/sjispath.ja-golden"));

/// Shift_JIS の名前の縦断シナリオのゲストの終了コード。
pub const SJISPATH_EXIT: u32 = 42;

/// waveOut のエラーの文の縦断シナリオのゲスト (`guest/wavetext.c`)。
pub const WAVETEXT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/wavetext.exe"));

/// waveOut のエラーの文の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const WAVETEXT_GOLDEN: &[u8] = include_bytes!("../../../guest/wavetext.golden");

/// waveOut のエラーの文の縦断シナリオのゲストの終了コード。
pub const WAVETEXT_EXIT: u32 = 42;

/// 待つ x87 の例外 (無効な演算と SF) の縦断シナリオのゲスト (`guest/mfstack.c`)。
pub const MFSTACK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/mfstack.exe"));

/// 待つ x87 の例外 (無効な演算と SF) の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const MFSTACK_GOLDEN: &[u8] = include_bytes!("../../../guest/mfstack.golden");

/// 待つ x87 の例外 (無効な演算と SF) の縦断シナリオのゲストの終了コード (処理されなかった例外の番号)。
pub const MFSTACK_EXIT: u32 = 0xC000_0092;

/// 待つ x87 の例外 (無効な演算) の縦断シナリオのゲスト (`guest/mfinvalid.c`)。
pub const MFINVALID: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/mfinvalid.exe"));

/// 待つ x87 の例外 (無効な演算) の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const MFINVALID_GOLDEN: &[u8] = include_bytes!("../../../guest/mfinvalid.golden");

/// 待つ x87 の例外 (無効な演算) の縦断シナリオのゲストの終了コード (処理されなかった例外の番号)。
pub const MFINVALID_EXIT: u32 = 0xC000_0090;

/// 待つ x87 の例外 (0 での割り算) の縦断シナリオのゲスト (`guest/mfzero.c`)。
pub const MFZERO: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/mfzero.exe"));

/// 待つ x87 の例外 (0 での割り算) の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const MFZERO_GOLDEN: &[u8] = include_bytes!("../../../guest/mfzero.golden");

/// 待つ x87 の例外 (0 での割り算) の縦断シナリオのゲストの終了コード (処理されなかった例外の番号)。
pub const MFZERO_EXIT: u32 = 0xC000_008E;

/// 待つ x87 の例外 (非正規化数の相手) の縦断シナリオのゲスト (`guest/mfdenormal.c`)。
pub const MFDENORMAL: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/mfdenormal.exe"));

/// 待つ x87 の例外 (非正規化数の相手) の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const MFDENORMAL_GOLDEN: &[u8] = include_bytes!("../../../guest/mfdenormal.golden");

/// 待つ x87 の例外 (非正規化数の相手) の縦断シナリオのゲストの終了コード (処理されなかった例外の番号。
/// Windows は非正規化数の相手を無効な演算と同じ STATUS_FLOAT_INVALID_OPERATION にする)。
pub const MFDENORMAL_EXIT: u32 = 0xC000_0090;

/// 待つ x87 の例外 (上位桁あふれ) の縦断シナリオのゲスト (`guest/mfoverflow.c`)。
pub const MFOVERFLOW: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/mfoverflow.exe"));

/// 待つ x87 の例外 (上位桁あふれ) の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const MFOVERFLOW_GOLDEN: &[u8] = include_bytes!("../../../guest/mfoverflow.golden");

/// 待つ x87 の例外 (上位桁あふれ) の縦断シナリオのゲストの終了コード (処理されなかった例外の番号)。
pub const MFOVERFLOW_EXIT: u32 = 0xC000_0091;

/// 待つ x87 の例外 (下位桁あふれ) の縦断シナリオのゲスト (`guest/mfunderflow.c`)。
pub const MFUNDERFLOW: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/mfunderflow.exe"));

/// 待つ x87 の例外 (下位桁あふれ) の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const MFUNDERFLOW_GOLDEN: &[u8] = include_bytes!("../../../guest/mfunderflow.golden");

/// 待つ x87 の例外 (下位桁あふれ) の縦断シナリオのゲストの終了コード (処理されなかった例外の番号)。
pub const MFUNDERFLOW_EXIT: u32 = 0xC000_0093;

/// 待つ x87 の例外 (不正確) の縦断シナリオのゲスト (`guest/mfinexact.c`)。
pub const MFINEXACT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/mfinexact.exe"));

/// 待つ x87 の例外 (不正確) の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const MFINEXACT_GOLDEN: &[u8] = include_bytes!("../../../guest/mfinexact.golden");

/// 待つ x87 の例外 (不正確) の縦断シナリオのゲストの終了コード (処理されなかった例外の番号)。
pub const MFINEXACT_EXIT: u32 = 0xC000_008F;

/// 構造化例外の配送の縦断シナリオのゲスト (`guest/seh.c`)。
pub const SEH: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/seh.exe"));

/// 構造化例外の配送の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const SEH_GOLDEN: &[u8] = include_bytes!("../../../guest/seh.golden");

/// 処理されない構造化例外の縦断シナリオのゲスト (`guest/sehunhandled.c`)。
pub const SEHUNHANDLED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sehunhandled.exe"));

/// 処理されない構造化例外の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const SEHUNHANDLED_GOLDEN: &[u8] = include_bytes!("../../../guest/sehunhandled.golden");

/// 処理されない構造化例外の縦断シナリオのゲストの終了コード (STATUS_ACCESS_VIOLATION)。
pub const SEHUNHANDLED_EXIT: u32 = 0xC000_0005;

/// 未処理の例外の関数の無い、処理されない構造化例外の縦断シナリオのゲスト (`guest/sehsearch.c`)。
pub const SEHSEARCH: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sehsearch.exe"));

/// 未処理の例外の関数の無い、処理されない構造化例外の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const SEHSEARCH_GOLDEN: &[u8] = include_bytes!("../../../guest/sehsearch.golden");

/// 未処理の例外の関数の無い、処理されない構造化例外の縦断シナリオのゲストの終了コード (STATUS_ACCESS_VIOLATION)。
pub const SEHSEARCH_EXIT: u32 = 0xC000_0005;

/// 続けられない例外を続けようとする縦断シナリオのゲスト (`guest/sehrefuse.c`)。
pub const SEHREFUSE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sehrefuse.exe"));

/// 続けられない例外を続けようとする縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const SEHREFUSE_GOLDEN: &[u8] = include_bytes!("../../../guest/sehrefuse.golden");

/// 続けられない例外を続けようとする縦断シナリオのゲストの終了コード。
pub const SEHREFUSE_EXIT: u32 = 42;

/// ハンドラが不正な答えを返す縦断シナリオのゲスト (`guest/sehdisposition.c`)。
pub const SEHDISPOSITION: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sehdisposition.exe"));

/// ハンドラが不正な答えを返す縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const SEHDISPOSITION_GOLDEN: &[u8] = include_bytes!("../../../guest/sehdisposition.golden");

/// ハンドラが不正な答えを返す縦断シナリオのゲストの終了コード。
pub const SEHDISPOSITION_EXIT: u32 = 42;

/// SafeSEH の表を持つ像の縦断シナリオのゲスト (`guest/sehsafe.c`)。
pub const SEHSAFE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sehsafe.exe"));

/// SafeSEH の表を持つ像の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const SEHSAFE_GOLDEN: &[u8] = include_bytes!("../../../guest/sehsafe.golden");

/// SafeSEH の表を持つ像の縦断シナリオのゲストの終了コード(STATUS_ACCESS_VIOLATION)。
pub const SEHSAFE_EXIT: u32 = 0xC000_0005;

/// NO_SEH の像の縦断シナリオのゲスト (`guest/sehnoseh.c`)。
pub const SEHNOSEH: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sehnoseh.exe"));

/// NO_SEH の像の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const SEHNOSEH_GOLDEN: &[u8] = include_bytes!("../../../guest/sehnoseh.golden");

/// NO_SEH の像の縦断シナリオのゲストの終了コード(STATUS_ACCESS_VIOLATION)。
pub const SEHNOSEH_EXIT: u32 = 0xC000_0005;

/// 底の登録のハンドラを直に呼ぶ縦断シナリオのゲスト (`guest/sehbottom.c`)。
pub const SEHBOTTOM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sehbottom.exe"));

/// 底の登録のハンドラを直に呼ぶ縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const SEHBOTTOM_GOLDEN: &[u8] = include_bytes!("../../../guest/sehbottom.golden");

/// 底の登録のハンドラを直に呼ぶ縦断シナリオのゲストの終了コード。
pub const SEHBOTTOM_EXIT: u32 = 42;

/// C のランタイムの起動と終わりの縦断シナリオのゲスト (`guest/crtstart.c`)。
pub const CRTSTART: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/crtstart.exe"));

/// C のランタイムの起動と終わりの縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const CRTSTART_GOLDEN: &[u8] = include_bytes!("../../../guest/crtstart.golden");

/// C のランタイムの起動と終わりの縦断シナリオのゲストの終了コード (exit の引数)。
pub const CRTSTART_EXIT: u32 = 42;

/// x87 の縦断シナリオのゲスト (`guest/x87.c`)。
pub const X87: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/x87.exe"));

/// x87 の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const X87_GOLDEN: &[u8] = include_bytes!("../../../guest/x87.golden");

/// x87 の縦断シナリオのゲストの終了コード。
pub const X87_EXIT: u32 = 42;

/// C のランタイムの縦断シナリオのゲスト (`guest/crt.c`)。
pub const CRT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/crt.exe"));

/// C のランタイムの縦断シナリオのゲストが Windows 実機 (OS の msvcrt.dll) で書く標準出力。
pub const CRT_GOLDEN: &[u8] = include_bytes!("../../../guest/crt.golden");

/// C のランタイムの縦断シナリオのゲストの終了コード。
pub const CRT_EXIT: u32 = 42;

/// コードページ 932 の縦断シナリオのゲスト (`guest/cp932.c`)。
pub const CP932: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/cp932.exe"));

/// コードページ 932 の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const CP932_GOLDEN: &[u8] = include_bytes!("../../../guest/cp932.golden");

/// コードページ 932 の縦断シナリオのゲストの終了コード。
pub const CP932_EXIT: u32 = 42;

/// DLL の縦断シナリオのゲスト (`guest/dll.c`)。同じ所に [`DLLBASE`] と [`DLLMOD`] を置く。
pub const DLL: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/dll.exe"));

/// DLL の縦断シナリオの下の DLL (`guest/dllbase.c`、dllbase.dll)。
pub const DLLBASE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/dllbase.dll"));

/// DLL の縦断シナリオの上の DLL (`guest/dllmod.c`、dllmod.dll)。
pub const DLLMOD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/dllmod.dll"));

/// DLL の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const DLL_GOLDEN: &[u8] = include_bytes!("../../../guest/dll.golden");

/// DLL の縦断シナリオのゲストの終了コード。
pub const DLL_EXIT: u32 = 42;

/// 確保の失敗を受け取るゲスト (`guest/vmfail.c`)。
pub const VMFAIL: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/vmfail.exe"));

/// 確保の失敗を受け取るゲストが Windows 実機で書く標準出力 (実機では全ての確保が成功する)。
pub const VMFAIL_GOLDEN: &[u8] = include_bytes!("../../../guest/vmfail.golden");

/// 確保の失敗を受け取るゲストの終了コード。
pub const VMFAIL_EXIT: u32 = 42;

/// 16 ビットの番地 (接頭辞 0x67) の縦断シナリオのゲスト (`guest/addr16.c`)。
pub const ADDR16: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/addr16.exe"));

/// 16 ビットの番地の縦断シナリオのゲストが Windows 実機で書く標準出力。
pub const ADDR16_GOLDEN: &[u8] = include_bytes!("../../../guest/addr16.golden");

/// 16 ビットの番地の縦断シナリオのゲストの終了コード。
pub const ADDR16_EXIT: u32 = 42;

/// メモリの領域を問うゲスト (`guest/vquery.c`)。
pub const VQUERY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/vquery.exe"));
/// `guest/vquery.c` を Windows 実機で動かしたときの標準出力。
pub const VQUERY_GOLDEN: &[u8] = include_bytes!("../../../guest/vquery.golden");
/// `guest/vquery.c` の終了コード。
pub const VQUERY_EXIT: u32 = 42;

/// Global と Local のメモリのゲスト (`guest/globalmem.c`)。
pub const GLOBALMEM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/globalmem.exe"));
/// `guest/globalmem.c` を Windows 実機で動かしたときの標準出力。
pub const GLOBALMEM_GOLDEN: &[u8] = include_bytes!("../../../guest/globalmem.golden");
/// `guest/globalmem.c` の終了コード。
pub const GLOBALMEM_EXIT: u32 = 42;

/// レジストリのゲスト (`guest/registry.c`)。
pub const REGISTRY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/registry.exe"));
/// `guest/registry.c` を Windows 実機で動かしたときの標準出力。
pub const REGISTRY_GOLDEN: &[u8] = include_bytes!("../../../guest/registry.golden");
/// `guest/registry.c` の終了コード。
pub const REGISTRY_EXIT: u32 = 42;

/// kernel32 の文字列の関数のゲスト (`guest/lstr.c`)。
pub const LSTR: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/lstr.exe"));
/// `guest/lstr.c` を Windows 実機で動かしたときの標準出力。
pub const LSTR_GOLDEN: &[u8] = include_bytes!("../../../guest/lstr.golden");
/// `guest/lstr.c` の終了コード。
pub const LSTR_EXIT: u32 = 42;

/// 地域の情報の表のゲスト (`guest/lcdump.c`)。
pub const LCDUMP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/lcdump.exe"));
/// `guest/lcdump.c` を Windows 実機で動かしたときの標準出力 (sake は 1252 の設定)。
pub const LCDUMP_GOLDEN: &[u8] = include_bytes!("../../../guest/lcdump.golden");
/// `guest/lcdump.c` の終了コード。
pub const LCDUMP_EXIT: u32 = 42;

/// DLL を旗つきで読み込むゲスト (`guest/loadex.c`)。
pub const LOADEX: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/loadex.exe"));
/// `guest/loadex.c` を Windows 実機で動かしたときの標準出力。
pub const LOADEX_GOLDEN: &[u8] = include_bytes!("../../../guest/loadex.golden");
/// `guest/loadex.c` の終了コード。
pub const LOADEX_EXIT: u32 = 42;

/// イメージの書き込める節を問うゲスト (`guest/imgwrite.c`)。
pub const IMGWRITE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/imgwrite.exe"));
/// `guest/imgwrite.c` を Windows 実機で動かしたときの標準出力。
pub const IMGWRITE_GOLDEN: &[u8] = include_bytes!("../../../guest/imgwrite.golden");
/// `guest/imgwrite.c` の終了コード。
pub const IMGWRITE_EXIT: u32 = 42;

/// 文字列の資源を読むゲスト (`guest/loadstr.c`、資源は `guest/loadstr.rc`)。
pub const LOADSTR: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/loadstr.exe"));
/// `guest/loadstr.c` を Windows 実機で動かしたときの標準出力。
pub const LOADSTR_GOLDEN: &[u8] = include_bytes!("../../../guest/loadstr.golden");
/// `guest/loadstr.c` の終了コード。
pub const LOADSTR_EXIT: u32 = 42;

/// `LoadStringW` の正の容量を測る i686 ゲスト (`guest/loadstrw.c`、資源は `guest/loadstrw.rc`)。
pub const LOADSTRW: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/loadstrw.exe"));
/// 同じゲストを Windows 実機で動かしたときの標準出力。
pub const LOADSTRW_GOLDEN: &[u8] = include_bytes!("../../../guest/loadstrw.golden");
/// `guest/loadstrw.c` の終了コード。
pub const LOADSTRW_EXIT: u32 = 42;

/// GetSystemMetrics の全ての番号を読むゲスト (`guest/metrics.c`)。
pub const METRICS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/metrics.exe"));
/// `guest/metrics.c` を Windows 実機で動かしたときの標準出力。
pub const METRICS_GOLDEN: &[u8] = include_bytes!("../../../guest/metrics.golden");
/// `guest/metrics.c` の終了コード。
pub const METRICS_EXIT: u32 = 42;

/// LoadStringW の戻り方と GetSystemMetrics の準備を測った i686 ゲスト。
pub const METRICWIDE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/metrics_loadstring_outcomes_capture.exe"));

/// GetDeviceCaps の全ての番号を読むゲスト (`guest/devcaps.c`)。
pub const DEVCAPS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/devcaps.exe"));
/// `guest/devcaps.c` を Windows 実機で動かしたときの標準出力。
pub const DEVCAPS_GOLDEN: &[u8] = include_bytes!("../../../guest/devcaps.golden");
/// `guest/devcaps.c` の終了コード。
pub const DEVCAPS_EXIT: u32 = 42;

/// プロセスで最初の GetSystemMetrics と SM_CXSIZE を確かめるゲスト (`guest/metricfirst.c`)。
pub const METRICFIRST: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/metricfirst.exe"));
/// `guest/metricfirst.c` を Windows 実機で動かしたときの標準出力。
pub const METRICFIRST_GOLDEN: &[u8] = include_bytes!("../../../guest/metricfirst.golden");
/// `guest/metricfirst.c` の終了コード。
pub const METRICFIRST_EXIT: u32 = 42;

/// 書けない記録で RtlUnwind を呼ぶゲスト (`guest/sehunwindro.c`)。
pub const SEHUNWINDRO: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sehunwindro.exe"));
/// `guest/sehunwindro.c` を Windows 実機で動かしたときの標準出力。
pub const SEHUNWINDRO_GOLDEN: &[u8] = include_bytes!("../../../guest/sehunwindro.golden");
/// `guest/sehunwindro.c` の終了コード。
pub const SEHUNWINDRO_EXIT: u32 = 42;

/// 連なりに無い行き先で RtlUnwind を呼ぶゲスト (`guest/sehbadtarget.c`)。
pub const SEHBADTARGET: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sehbadtarget.exe"));
/// `guest/sehbadtarget.c` を Windows 実機で動かしたときの標準出力。
pub const SEHBADTARGET_GOLDEN: &[u8] = include_bytes!("../../../guest/sehbadtarget.golden");
/// `guest/sehbadtarget.c` の終了コード。
pub const SEHBADTARGET_EXIT: u32 = 42;

/// 論理パレットのゲスト (`guest/palette.c`)。
pub const PALETTE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/palette.exe"));
/// `guest/palette.c` を Windows 実機で動かしたときの標準出力。
pub const PALETTE_GOLDEN: &[u8] = include_bytes!("../../../guest/palette.golden");
/// `guest/palette.c` の終了コード。
pub const PALETTE_EXIT: u32 = 42;

/// 作ったヒープ (HeapCreate・HeapDestroy) を確かめるゲスト (`guest/heapcreate.c`)。
pub const HEAPCREATE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/heapcreate.exe"));
/// `guest/heapcreate.c` を Windows 実機で動かしたときの標準出力。
pub const HEAPCREATE_GOLDEN: &[u8] = include_bytes!("../../../guest/heapcreate.golden");
/// `guest/heapcreate.c` の終了コード。
pub const HEAPCREATE_EXIT: u32 = 42;

/// ワイド文字の環境 (GetEnvironmentStringsW) を確かめるゲスト (`guest/envw.c`)。
pub const ENVW: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/envw.exe"));
/// `guest/envw.c` を Windows 実機で動かしたときの標準出力。
pub const ENVW_GOLDEN: &[u8] = include_bytes!("../../../guest/envw.golden");
/// `guest/envw.c` の終了コード。
pub const ENVW_EXIT: u32 = 42;

/// 標準のオブジェクトとペンのゲスト (`guest/stock.c`)。
pub const STOCK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/stock.exe"));
/// `guest/stock.c` を Windows 実機で動かしたときの標準出力。
pub const STOCK_GOLDEN: &[u8] = include_bytes!("../../../guest/stock.golden");
/// `guest/stock.c` の終了コード。
pub const STOCK_EXIT: u32 = 42;
/// システムのアイコンとカーソルのゲスト (`guest/icons.c`)。
pub const ICONS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/icons.exe"));
/// `guest/icons.c` を Windows 実機で動かしたときの標準出力。
pub const ICONS_GOLDEN: &[u8] = include_bytes!("../../../guest/icons.golden");
/// `guest/icons.c` の終了コード。
pub const ICONS_EXIT: u32 = 42;
/// MulDiv のゲスト (`guest/muldiv.c`)。
pub const MULDIV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/muldiv.exe"));
/// `guest/muldiv.c` を Windows 実機で動かしたときの標準出力。
pub const MULDIV_GOLDEN: &[u8] = include_bytes!("../../../guest/muldiv.golden");
/// `guest/muldiv.c` の終了コード。
pub const MULDIV_EXIT: u32 = 42;

/// 文字の種類 (GetStringTypeW) を確かめるゲスト (`guest/ctype.c`)。
pub const CTYPE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ctype.exe"));
/// `guest/ctype.c` を Windows 実機で動かしたときの標準出力。
pub const CTYPE_GOLDEN: &[u8] = include_bytes!("../../../guest/ctype.golden");
/// `guest/ctype.c` の終了コード。
pub const CTYPE_EXIT: u32 = 42;

/// WideCharToMultiByte(932) の WC_COMPOSITECHECK を確かめるゲスト (`guest/compcheck.c`)。
pub const COMPCHECK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/compcheck.exe"));
/// `guest/compcheck.c` を Windows 実機で動かしたときの標準出力。
pub const COMPCHECK_GOLDEN: &[u8] = include_bytes!("../../../guest/compcheck.golden");
/// `guest/compcheck.c` の終了コード。
pub const COMPCHECK_EXIT: u32 = 42;

/// プロセスの ID と擬似ハンドル (GetCurrentProcessId・GetCurrentProcess) を確かめるゲスト (`guest/procid.c`)。
pub const PROCID: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/procid.exe"));
/// `guest/procid.c` を Windows 実機で動かしたときの標準出力。
pub const PROCID_GOLDEN: &[u8] = include_bytes!("../../../guest/procid.golden");
/// `guest/procid.c` の終了コード。
pub const PROCID_EXIT: u32 = 42;

/// 大文字・小文字の写し (LCMapStringW) を確かめるゲスト (`guest/casemap.c`)。
pub const CASEMAP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/casemap.exe"));
/// `guest/casemap.c` を Windows 実機で動かしたときの標準出力。
pub const CASEMAP_GOLDEN: &[u8] = include_bytes!("../../../guest/casemap.golden");
/// `guest/casemap.c` の終了コード。
pub const CASEMAP_EXIT: u32 = 42;

/// 名前つきの mutex (OpenMutexA・名前つきの CreateMutexA) を確かめるゲスト (`guest/namedmutex.c`)。
pub const NAMEDMUTEX: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/namedmutex.exe"));
/// `guest/namedmutex.c` を Windows 実機で動かしたときの標準出力。
pub const NAMEDMUTEX_GOLDEN: &[u8] = include_bytes!("../../../guest/namedmutex.golden");
/// `guest/namedmutex.c` の終了コード。
pub const NAMEDMUTEX_EXIT: u32 = 42;
/// アトムと窓のプロパティのゲスト (`guest/atoms.c`)。
pub const ATOMS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/atoms.exe"));
/// `guest/atoms.c` を Windows 実機で動かしたときの標準出力。
pub const ATOMS_GOLDEN: &[u8] = include_bytes!("../../../guest/atoms.golden");
/// `guest/atoms.c` の終了コード。
pub const ATOMS_EXIT: u32 = 42;
/// SystemParametersInfoA のゲスト (`guest/spi.c`)。
pub const SPI: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/spi.exe"));
/// `guest/spi.c` を Windows 実機で動かしたときの標準出力。
pub const SPI_GOLDEN: &[u8] = include_bytes!("../../../guest/spi.golden");
/// `guest/spi.c` の終了コード。
pub const SPI_EXIT: u32 = 42;
/// 実行ファイルの資源のカーソルのゲスト (`guest/rescursor.c`)。
pub const RESCURSOR: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/rescursor.exe"));
/// `guest/rescursor.c` を Windows 実機で動かしたときの標準出力。
pub const RESCURSOR_GOLDEN: &[u8] = include_bytes!("../../../guest/rescursor.golden");
/// `guest/rescursor.c` の終了コード。
pub const RESCURSOR_EXIT: u32 = 42;
/// SystemParametersInfoA と GetSystemMetrics の一度だけの準備のゲスト (`guest/spifirst.c`)。
pub const SPIFIRST: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/spifirst.exe"));
/// `guest/spifirst.c` を Windows 実機で動かしたときの標準出力。
pub const SPIFIRST_GOLDEN: &[u8] = include_bytes!("../../../guest/spifirst.golden");
/// `guest/spifirst.c` の終了コード。
pub const SPIFIRST_EXIT: u32 = 42;

/// 画面 (モニター) のゲスト (`guest/monitors.c`)。
pub const MONITORS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/monitors.exe"));
/// `guest/monitors.c` を Windows 実機で動かしたときの標準出力。
pub const MONITORS_GOLDEN: &[u8] = include_bytes!("../../../guest/monitors.golden");
/// `guest/monitors.c` の終了コード。
pub const MONITORS_EXIT: u32 = 42;

/// 論理フォントのゲスト (`guest/fonts.c`)。
pub const FONTS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/fonts.exe"));
/// `guest/fonts.c` を Windows 実機で動かしたときの標準出力。
pub const FONTS_GOLDEN: &[u8] = include_bytes!("../../../guest/fonts.golden");
/// `guest/fonts.c` の終了コード。
pub const FONTS_EXIT: u32 = 42;

/// 現在のディレクトリ (SetCurrentDirectoryA・GetCurrentDirectoryA) を確かめるゲスト (`guest/curdir.c`)。
pub const CURDIR: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/curdir.exe"));
/// `guest/curdir.c` を Windows 実機で動かしたときの標準出力。
pub const CURDIR_GOLDEN: &[u8] = include_bytes!("../../../guest/curdir.golden");
/// `guest/curdir.c` の終了コード。
pub const CURDIR_EXIT: u32 = 42;

/// 吉里吉里2 と同じ順の user32 の関数の後の SystemParametersInfoA のゲスト (`guest/spikrkr.c`)。
pub const SPIKRKR: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/spikrkr.exe"));
/// `guest/spikrkr.c` を Windows 実機で動かしたときの標準出力。
pub const SPIKRKR_GOLDEN: &[u8] = include_bytes!("../../../guest/spikrkr.golden");
/// `guest/spikrkr.c` の終了コード。
pub const SPIKRKR_EXIT: u32 = 42;
/// Windows のディレクトリ (GetWindowsDirectoryA) を確かめるゲスト (`guest/windir.c`)。
pub const WINDIR: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/windir.exe"));
/// `guest/windir.c` を Windows 実機で動かしたときの標準出力。
pub const WINDIR_GOLDEN: &[u8] = include_bytes!("../../../guest/windir.golden");
/// `guest/windir.c` の終了コード。
pub const WINDIR_EXIT: u32 = 42;

/// 資源のアクセラレータの表 (LoadAcceleratorsA・CopyAcceleratorTableA) を確かめるゲスト (`guest/accel.c`)。
pub const ACCEL: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/accel.exe"));
/// `guest/accel.c` を Windows 実機で動かしたときの標準出力。
pub const ACCEL_GOLDEN: &[u8] = include_bytes!("../../../guest/accel.golden");
/// `guest/accel.c` の終了コード。
pub const ACCEL_EXIT: u32 = 42;


/// SSE・SSE2 の縦断シナリオのゲスト (`guest/sse.c`)。
pub const SSE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sse.exe"));
/// `guest/sse.c` を Windows 実機で動かしたときの標準出力。
pub const SSE_GOLDEN: &[u8] = include_bytes!("../../../guest/sse.golden");
/// `guest/sse.c` の終了コード。
pub const SSE_EXIT: u32 = 42;
/// 処理されなかった SSE の例外の縦断シナリオのゲスト (`guest/xmunhandled.c`)。
pub const XMUNHANDLED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/xmunhandled.exe"));
/// `guest/xmunhandled.c` を Windows 実機で動かしたときの標準出力。
pub const XMUNHANDLED_GOLDEN: &[u8] = include_bytes!("../../../guest/xmunhandled.golden");
/// `guest/xmunhandled.c` の終了コード (処理されなかった例外の番号 STATUS_FLOAT_MULTIPLE_TRAPS)。
pub const XMUNHANDLED_EXIT: u32 = 0xC000_02B5;
/// 実行ファイルの資源のアイコンのゲスト (`guest/resicon.c`)。
pub const RESICON: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/resicon.exe"));
/// `guest/resicon.c` を Windows 実機で動かしたときの標準出力。
pub const RESICON_GOLDEN: &[u8] = include_bytes!("../../../guest/resicon.golden");
/// `guest/resicon.c` の終了コード。
pub const RESICON_EXIT: u32 = 42;
/// OEM の文字と ANSI の文字の変換のゲスト (`guest/oemchar.c`)。
pub const OEMCHAR: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/oemchar.exe"));
/// `guest/oemchar.c` を Windows 実機で動かしたときの標準出力。
pub const OEMCHAR_GOLDEN: &[u8] = include_bytes!("../../../guest/oemchar.golden");
/// `guest/oemchar.c` の終了コード。
pub const OEMCHAR_EXIT: u32 = 42;

/// 資源のメニューとメニューつきのウィンドウを確かめるゲスト (`guest/menu.c`)。
pub const MENU: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/menu.exe"));
/// `guest/menu.c` を Windows 実機で動かしたときの標準出力。
pub const MENU_GOLDEN: &[u8] = include_bytes!("../../../guest/menu.golden");
/// `guest/menu.c` の終了コード。
pub const MENU_EXIT: u32 = 42;

/// COM の初期化 (CoInitialize・CoUninitialize)を確かめるゲスト (`guest/coinit.c`)。
pub const COINIT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/coinit.exe"));
/// `guest/coinit.c` を Windows 実機で動かしたときの標準出力。
pub const COINIT_GOLDEN: &[u8] = include_bytes!("../../../guest/coinit.golden");
/// `guest/coinit.c` の終了コード。
pub const COINIT_EXIT: u32 = 42;

/// タイマの能力 (timeGetDevCaps)を確かめるゲスト (`guest/timecaps.c`)。
pub const TIMECAPS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/timecaps.exe"));
/// `guest/timecaps.c` を Windows 実機で動かしたときの標準出力。
pub const TIMECAPS_GOLDEN: &[u8] = include_bytes!("../../../guest/timecaps.golden");
/// `guest/timecaps.c` の終了コード。
pub const TIMECAPS_EXIT: u32 = 42;
/// 小文字への写しと次の文字のゲスト (`guest/charlower.c`)。
pub const CHARLOWER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/charlower.exe"));
/// `guest/charlower.c` を Windows 実機で動かしたときの標準出力。
pub const CHARLOWER_GOLDEN: &[u8] = include_bytes!("../../../guest/charlower.golden");
/// `guest/charlower.c` の終了コード。
pub const CHARLOWER_EXIT: u32 = 42;
/// Delphi の TApplication のウィンドウのゲスト (`guest/delphiapp.c`)。
pub const DELPHIAPP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/delphiapp.exe"));
/// `guest/delphiapp.c` を Windows 実機で動かしたときの標準出力。
pub const DELPHIAPP_GOLDEN: &[u8] = include_bytes!("../../../guest/delphiapp.golden");
/// `guest/delphiapp.c` の終了コード。
pub const DELPHIAPP_EXIT: u32 = 42;
/// 止めて作るスレッドのゲスト (`guest/suspended.c`)。
pub const SUSPENDED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/suspended.exe"));
/// `guest/suspended.c` を Windows 実機で動かしたときの標準出力。
pub const SUSPENDED_GOLDEN: &[u8] = include_bytes!("../../../guest/suspended.golden");
/// `guest/suspended.c` の終了コード。
pub const SUSPENDED_EXIT: u32 = 42;
/// プロセスとスレッドの CPU の割り当てのゲスト (`guest/affinity.c`)。
pub const AFFINITY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/affinity.exe"));
/// `guest/affinity.c` を Windows 実機で動かしたときの標準出力。
pub const AFFINITY_GOLDEN: &[u8] = include_bytes!("../../../guest/affinity.golden");
/// `guest/affinity.c` の終了コード。
pub const AFFINITY_EXIT: u32 = 42;
/// 吉里吉里2 の起動の初めの kernel32 の小さな関数のゲスト (`guest/krkrboot.c`)。
pub const KRKRBOOT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/krkrboot.exe"));
/// `guest/krkrboot.c` を Windows 実機で動かしたときの標準出力。
pub const KRKRBOOT_GOLDEN: &[u8] = include_bytes!("../../../guest/krkrboot.golden");
/// `guest/krkrboot.c` の終了コード。
pub const KRKRBOOT_EXIT: u32 = 42;

/// ミキサー (mixerGetNumDevs・mixerOpen・mixerGetDevCapsA・mixerGetLineInfoA・mixerClose)を確かめるゲスト (`guest/mixer.c`)。
pub const MIXER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/mixer.exe"));
/// `guest/mixer.c` を Windows 実機で動かしたときの標準出力。
pub const MIXER_GOLDEN: &[u8] = include_bytes!("../../../guest/mixer.golden");
/// `guest/mixer.c` の終了コード。
pub const MIXER_EXIT: u32 = 42;

/// GetTickCount の進み方を確かめるゲスト (`guest/tickcount.c`)。
pub const TICKCOUNT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/tickcount.exe"));
/// `guest/tickcount.c` を Windows 実機で動かしたときの標準出力。
pub const TICKCOUNT_GOLDEN: &[u8] = include_bytes!("../../../guest/tickcount.golden");
/// `guest/tickcount.c` の終了コード。
pub const TICKCOUNT_EXIT: u32 = 42;

/// 仮想時計に 32 ビットの境をまたがせるゲスト (Windows 実機の golden は持たない)。
pub const TICKCOUNT64: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/tickcount64.exe"));

/// Windows 実機で採取する安定した API の性質 (起動時刻と 32 ビットの境を仮定しない)。
pub const TICKCOUNT64_NATIVE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/tickcount64_native.exe"));
/// 実機で経過時間の進み方を測った出力 (guest/tickcount64_native.golden)。
pub const TICKCOUNT64_NATIVE_GOLDEN: &[u8] = include_bytes!("../../../guest/tickcount64_native.golden");
/// 同じゲストの Windows 実機での終了コード。
pub const TICKCOUNT64_NATIVE_EXIT: u32 = 42;

/// MCI の文字列の命令 (mciSendStringA)を確かめるゲスト (`guest/mcistring.c`)。
pub const MCISTRING: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/mcistring.exe"));
/// `guest/mcistring.c` を Windows 実機で動かしたときの標準出力。
pub const MCISTRING_GOLDEN: &[u8] = include_bytes!("../../../guest/mcistring.golden");
/// `guest/mcistring.c` の終了コード。
pub const MCISTRING_EXIT: u32 = 42;

/// セキュリティ属性つきの CreateFileAを確かめるゲスト (`guest/filesec.c`)。
pub const FILESEC: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/filesec.exe"));
/// `guest/filesec.c` を Windows 実機で動かしたときの標準出力。
pub const FILESEC_GOLDEN: &[u8] = include_bytes!("../../../guest/filesec.golden");
/// `guest/filesec.c` の終了コード。
pub const FILESEC_EXIT: u32 = 42;
/// ファイルの検索のゲスト (`guest/findfile.c`)。
pub const FINDFILE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/findfile.exe"));
/// `guest/findfile.c` を Windows 実機で動かしたときの標準出力。
pub const FINDFILE_GOLDEN: &[u8] = include_bytes!("../../../guest/findfile.golden");
/// `guest/findfile.c` の終了コード。
pub const FINDFILE_EXIT: u32 = 42;
/// 吉里吉里2 の起動の道筋と版の関数のゲスト (`guest/krkrpaths.c`)。
pub const KRKRPATHS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/krkrpaths.exe"));
/// `guest/krkrpaths.c` を Windows 実機で動かしたときの標準出力。
pub const KRKRPATHS_GOLDEN: &[u8] = include_bytes!("../../../guest/krkrpaths.golden");
/// `guest/krkrpaths.c` の終了コード。
pub const KRKRPATHS_EXIT: u32 = 42;
/// 画面と同じ形式のビットマップの画素のゲスト (`guest/devbitmap.c`)。
pub const DEVBITMAP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/devbitmap.exe"));
/// `guest/devbitmap.c` を Windows 実機で動かしたときの標準出力。
pub const DEVBITMAP_GOLDEN: &[u8] = include_bytes!("../../../guest/devbitmap.golden");
/// `guest/devbitmap.c` の終了コード。
pub const DEVBITMAP_EXIT: u32 = 42;
/// 吉里吉里2 が乱数の種を集める関数のゲスト (`guest/krkrmisc.c`)。
pub const KRKRMISC: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/krkrmisc.exe"));
/// `guest/krkrmisc.c` を Windows 実機で動かしたときの標準出力。
pub const KRKRMISC_GOLDEN: &[u8] = include_bytes!("../../../guest/krkrmisc.golden");
/// `guest/krkrmisc.c` の終了コード。
pub const KRKRMISC_EXIT: u32 = 42;

/// kernel32 の小さな状態のゲスト (`guest/kmisc.c`)。
pub const KMISC: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/kmisc.exe"));
/// `guest/kmisc.c` を Windows 実機で動かしたときの標準出力。
pub const KMISC_GOLDEN: &[u8] = include_bytes!("../../../guest/kmisc.golden");
/// `guest/kmisc.c` の終了コード。
pub const KMISC_EXIT: u32 = 42;
/// W 版のファイルの関数 (GetFileAttributesW・CreateFileW) の縦断シナリオのゲスト (`guest/widefiles.c`)。
pub const WIDEFILES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/widefiles.exe"));
/// `guest/widefiles.c` を Windows 実機で動かしたときの標準出力。
pub const WIDEFILES_GOLDEN: &[u8] = include_bytes!("../../../guest/widefiles.golden");
/// `guest/widefiles.c` の終了コード。
pub const WIDEFILES_EXIT: u32 = 42;
/// ウィンドウの持ち主のスレッドとプロセス (GetWindowThreadProcessId) の縦断シナリオのゲスト (`guest/wndthread.c`)。
pub const WNDTHREAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/wndthread.exe"));
/// `guest/wndthread.c` を Windows 実機で動かしたときの標準出力。
pub const WNDTHREAD_GOLDEN: &[u8] = include_bytes!("../../../guest/wndthread.golden");
/// `guest/wndthread.c` の終了コード。
pub const WNDTHREAD_EXIT: u32 = 42;
/// FILETIME と DOS の日時 (FileTimeToDosDateTime・DosDateTimeToFileTime) の縦断シナリオのゲスト (`guest/dostime.c`)。
pub const DOSTIME: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/dostime.exe"));
/// `guest/dostime.c` を Windows 実機で動かしたときの標準出力。
pub const DOSTIME_GOLDEN: &[u8] = include_bytes!("../../../guest/dostime.golden");
/// `guest/dostime.c` の終了コード。
pub const DOSTIME_EXIT: u32 = 42;
/// ウィンドウの題名を読む縦断シナリオのゲスト (`guest/wintext.c`)。
pub const WINTEXT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/wintext.exe"));
/// `guest/wintext.c` を Windows 実機で動かしたときの標準出力。
pub const WINTEXT_GOLDEN: &[u8] = include_bytes!("../../../guest/wintext.golden");
/// `guest/wintext.c` の終了コード。
pub const WINTEXT_EXIT: u32 = 42;
/// 実行ファイルの資源を引く縦断シナリオのゲスト (`guest/findres.c`)。
pub const FINDRES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/findres.exe"));
/// `guest/findres.c` を Windows 実機で動かしたときの標準出力。
pub const FINDRES_GOLDEN: &[u8] = include_bytes!("../../../guest/findres.golden");
/// `guest/findres.c` の終了コード。
pub const FINDRES_EXIT: u32 = 42;
/// DC の状態と色の縦断シナリオのゲスト (`guest/dcstate.c`)。
pub const DCSTATE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/dcstate.exe"));
/// `guest/dcstate.c` を Windows 実機で動かしたときの標準出力。
pub const DCSTATE_GOLDEN: &[u8] = include_bytes!("../../../guest/dcstate.golden");
/// `guest/dcstate.c` の終了コード。
pub const DCSTATE_EXIT: u32 = 42;

/// ASCII でない実行ファイルの名前を確かめるゲスト (`guest/exename.c`)。
pub const EXENAME: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/exename.exe"));
/// `guest/exename.c` を Windows 実機で動かしたときの標準出力。
pub const EXENAME_GOLDEN: &[u8] = include_bytes!("../../../guest/exename.golden");
/// `guest/exename.c` の終了コード。
pub const EXENAME_EXIT: u32 = 42;
/// `guest/exename.c` を動かすときの実行ファイルの名前 (CI の Windows 実機も scripts/ci/windows.sh の names でこの名前に写す)。
pub const EXENAME_FILE: &str = "naïve_é.exe";

/// メニューの項目の印 (SetMenuItemInfoA・GetMenuState)を確かめるゲスト (`guest/menustate.c`)。
pub const MENUSTATE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/menustate.exe"));
/// `guest/menustate.c` を Windows 実機で動かしたときの標準出力。
pub const MENUSTATE_GOLDEN: &[u8] = include_bytes!("../../../guest/menustate.golden");
/// `guest/menustate.c` の終了コード。
pub const MENUSTATE_EXIT: u32 = 42;

/// ウィンドウのメニューを替える関数 (SetMenu・DrawMenuBar)を確かめるゲスト (`guest/setmenu.c`)。
pub const SETMENU: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/setmenu.exe"));
/// `guest/setmenu.c` を Windows 実機で動かしたときの標準出力。
pub const SETMENU_GOLDEN: &[u8] = include_bytes!("../../../guest/setmenu.golden");
/// `guest/setmenu.c` の終了コード。
pub const SETMENU_EXIT: u32 = 42;

/// SetMenu が最後のエラーを 0 にする場合を確かめるゲスト (`guest/setmenuerr.c`)。
pub const SETMENUERR: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/setmenuerr.exe"));
/// `guest/setmenuerr.c` を Windows 実機で動かしたときの標準出力。
pub const SETMENUERR_GOLDEN: &[u8] = include_bytes!("../../../guest/setmenuerr.golden");
/// `guest/setmenuerr.c` の終了コード。
pub const SETMENUERR_EXIT: u32 = 42;

/// メニューの項目を消す関数 (DeleteMenu)を確かめるゲスト (`guest/killmenu.c`)。
pub const KILLMENU: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/killmenu.exe"));
/// `guest/killmenu.c` を Windows 実機で動かしたときの標準出力。
pub const KILLMENU_GOLDEN: &[u8] = include_bytes!("../../../guest/killmenu.golden");
/// `guest/killmenu.c` の終了コード。
pub const KILLMENU_EXIT: u32 = 42;

/// 枠とメニューのあるウィンドウを見せる関数 (ShowWindow・UpdateWindow)を確かめるゲスト (`guest/showframed.c`)。
pub const SHOWFRAMED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/showframed.exe"));
/// `guest/showframed.c` を Windows 実機で動かしたときの標準出力。
pub const SHOWFRAMED_GOLDEN: &[u8] = include_bytes!("../../../guest/showframed.golden");
/// `guest/showframed.c` の終了コード。
pub const SHOWFRAMED_EXIT: u32 = 42;

/// メニューの行を並べ直すときの WM_GETICON と最後のエラー (DrawMenuBar・SetMenu)を確かめるゲスト (`guest/menuicon.c`)。
pub const MENUICON: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/menuicon.exe"));
/// `guest/menuicon.c` を Windows 実機で動かしたときの標準出力。
pub const MENUICON_GOLDEN: &[u8] = include_bytes!("../../../guest/menuicon.golden");
/// `guest/menuicon.c` の終了コード。
pub const MENUICON_EXIT: u32 = 42;

/// 題名の欄のある重なるウィンドウを作る間に最後のエラーが 0 になる時 (CreateWindowExA)を確かめるゲスト (`guest/createerr.c`)。
pub const CREATEERR: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/createerr.exe"));
/// `guest/createerr.c` を Windows 実機で動かしたときの標準出力。
pub const CREATEERR_GOLDEN: &[u8] = include_bytes!("../../../guest/createerr.golden");
/// `guest/createerr.c` の終了コード。
pub const CREATEERR_EXIT: u32 = 42;

/// アイコンを持つクラスのウィンドウを作る間の最後のエラー (CreateWindowExA)を確かめるゲスト (`guest/iconerr.c`)。
pub const ICONERR: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/iconerr.exe"));
/// `guest/iconerr.c` を Windows 実機で動かしたときの標準出力。
pub const ICONERR_GOLDEN: &[u8] = include_bytes!("../../../guest/iconerr.golden");
/// `guest/iconerr.c` の終了コード。
pub const ICONERR_EXIT: u32 = 42;

/// プロセスで最初の CreateWindowExA の最後のエラーの準備 (onceadjust)を確かめるゲスト (`guest/onceadjust.c`)。
pub const ONCEADJUST: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/onceadjust.exe"));
/// `guest/onceadjust.c` を Windows 実機で動かしたときの標準出力。
pub const ONCEADJUST_GOLDEN: &[u8] = include_bytes!("../../../guest/onceadjust.golden");
/// `guest/onceadjust.c` の終了コード。
pub const ONCEADJUST_EXIT: u32 = 42;

/// プロセスで最初の CreateWindowExA の最後のエラーの準備 (oncemetrics)を確かめるゲスト (`guest/oncemetrics.c`)。
pub const ONCEMETRICS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/oncemetrics.exe"));
/// `guest/oncemetrics.c` を Windows 実機で動かしたときの標準出力。
pub const ONCEMETRICS_GOLDEN: &[u8] = include_bytes!("../../../guest/oncemetrics.golden");
/// `guest/oncemetrics.c` の終了コード。
pub const ONCEMETRICS_EXIT: u32 = 42;

/// プロセスで最初の CreateWindowExA の最後のエラーの準備 (oncemenu)を確かめるゲスト (`guest/oncemenu.c`)。
pub const ONCEMENU: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/oncemenu.exe"));
/// `guest/oncemenu.c` を Windows 実機で動かしたときの標準出力。
pub const ONCEMENU_GOLDEN: &[u8] = include_bytes!("../../../guest/oncemenu.golden");
/// `guest/oncemenu.c` の終了コード。
pub const ONCEMENU_EXIT: u32 = 42;

/// IDI_APPLICATION のクラスのプロセスで最初のウィンドウの最後のエラー (CreateWindowExA)を確かめるゲスト (`guest/iconfirst.c`)。
pub const ICONFIRST: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/iconfirst.exe"));
/// `guest/iconfirst.c` を Windows 実機で動かしたときの標準出力。
pub const ICONFIRST_GOLDEN: &[u8] = include_bytes!("../../../guest/iconfirst.golden");
/// `guest/iconfirst.c` の終了コード。
pub const ICONFIRST_EXIT: u32 = 42;

/// SM_CXSIZE の準備を NScripter の先の user32 の関数が済ませないかを確かめるゲスト (`guest/onceinfo.c`)。
pub const ONCEINFO: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/onceinfo.exe"));
/// `guest/onceinfo.c` を Windows 実機で動かしたときの標準出力。
pub const ONCEINFO_GOLDEN: &[u8] = include_bytes!("../../../guest/onceinfo.golden");
/// `guest/onceinfo.c` の終了コード。
pub const ONCEINFO_EXIT: u32 = 42;

/// SM_CXSIZE の準備 (oncepopup)を確かめるゲスト (`guest/oncepopup.c`)。
pub const ONCEPOPUP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/oncepopup.exe"));
/// `guest/oncepopup.c` を Windows 実機で動かしたときの標準出力。
pub const ONCEPOPUP_GOLDEN: &[u8] = include_bytes!("../../../guest/oncepopup.golden");
/// `guest/oncepopup.c` の終了コード。
pub const ONCEPOPUP_EXIT: u32 = 42;

/// SM_CXSIZE の準備 (onceadjustex)を確かめるゲスト (`guest/onceadjustex.c`)。
pub const ONCEADJUSTEX: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/onceadjustex.exe"));
/// `guest/onceadjustex.c` を Windows 実機で動かしたときの標準出力。
pub const ONCEADJUSTEX_GOLDEN: &[u8] = include_bytes!("../../../guest/onceadjustex.golden");
/// `guest/onceadjustex.c` の終了コード。
pub const ONCEADJUSTEX_EXIT: u32 = 42;

/// SM_CXSIZE の準備 (oncemisc)を確かめるゲスト (`guest/oncemisc.c`)。
pub const ONCEMISC: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/oncemisc.exe"));
/// `guest/oncemisc.c` を Windows 実機で動かしたときの標準出力。
pub const ONCEMISC_GOLDEN: &[u8] = include_bytes!("../../../guest/oncemisc.golden");
/// `guest/oncemisc.c` の終了コード。
pub const ONCEMISC_EXIT: u32 = 42;

/// SM_CXSIZE の準備 (iconadjust)を確かめるゲスト (`guest/iconadjust.c`)。
pub const ICONADJUST: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/iconadjust.exe"));
/// `guest/iconadjust.c` を Windows 実機で動かしたときの標準出力。
pub const ICONADJUST_GOLDEN: &[u8] = include_bytes!("../../../guest/iconadjust.golden");
/// `guest/iconadjust.c` の終了コード。
pub const ICONADJUST_EXIT: u32 = 42;

/// SM_CXSIZE の準備 (oncesetitem)を確かめるゲスト (`guest/oncesetitem.c`)。
pub const ONCESETITEM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/oncesetitem.exe"));
/// `guest/oncesetitem.c` を Windows 実機で動かしたときの標準出力。
pub const ONCESETITEM_GOLDEN: &[u8] = include_bytes!("../../../guest/oncesetitem.golden");
/// `guest/oncesetitem.c` の終了コード。
pub const ONCESETITEM_EXIT: u32 = 42;

/// SM_CXSIZE の準備 (onceinput)を確かめるゲスト (`guest/onceinput.c`)。
pub const ONCEINPUT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/onceinput.exe"));
/// `guest/onceinput.c` を Windows 実機で動かしたときの標準出力。
pub const ONCEINPUT_GOLDEN: &[u8] = include_bytes!("../../../guest/onceinput.golden");
/// `guest/onceinput.c` の終了コード。
pub const ONCEINPUT_EXIT: u32 = 42;

/// プロセスで最初の GetSystemMetrics の準備 (oncedraw)を確かめるゲスト (`guest/oncedraw.c`)。
pub const ONCEDRAW: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/oncedraw.exe"));
/// `guest/oncedraw.c` を Windows 実機で動かしたときの標準出力。
pub const ONCEDRAW_GOLDEN: &[u8] = include_bytes!("../../../guest/oncedraw.golden");
/// `guest/oncedraw.c` の終了コード。
pub const ONCEDRAW_EXIT: u32 = 42;

/// プロセスで最初の GetSystemMetrics の準備 (oncepeek)を確かめるゲスト (`guest/oncepeek.c`)。
pub const ONCEPEEK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/oncepeek.exe"));
/// `guest/oncepeek.c` を Windows 実機で動かしたときの標準出力。
pub const ONCEPEEK_GOLDEN: &[u8] = include_bytes!("../../../guest/oncepeek.golden");
/// `guest/oncepeek.c` の終了コード。
pub const ONCEPEEK_EXIT: u32 = 42;

/// JPEG を OleLoadPicture で読む (CreateStreamOnHGlobal・IPicture)を確かめるゲスト (`guest/olepicture.c`)。
pub const OLEPICTURE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/olepicture.exe"));
/// `guest/olepicture.c` を Windows 実機で動かしたときの標準出力。
pub const OLEPICTURE_GOLDEN: &[u8] = include_bytes!("../../../guest/olepicture.golden");
/// `guest/olepicture.c` の終了コード。
pub const OLEPICTURE_EXIT: u32 = 42;

/// ビットマップを選んだメモリ DC の GetDeviceCapsを確かめるゲスト (`guest/dibcaps.c`)。
pub const DIBCAPS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/dibcaps.exe"));
/// `guest/dibcaps.c` を Windows 実機で動かしたときの標準出力。
pub const DIBCAPS_GOLDEN: &[u8] = include_bytes!("../../../guest/dibcaps.golden");
/// `guest/dibcaps.c` の終了コード。
pub const DIBCAPS_EXIT: u32 = 42;

/// TranslateAcceleratorA (NScripter のメッセージの繰り返し)を確かめるゲスト (`guest/translateaccel.c`)。
pub const TRANSLATEACCEL: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/translateaccel.exe"));
/// `guest/translateaccel.c` を Windows 実機で動かしたときの標準出力。
pub const TRANSLATEACCEL_GOLDEN: &[u8] = include_bytes!("../../../guest/translateaccel.golden");
/// `guest/translateaccel.c` の終了コード。
pub const TRANSLATEACCEL_EXIT: u32 = 42;

/// CreateFontA の引数から作る論理フォントを確かめるゲスト (`guest/createfont.c`)。
pub const CREATEFONT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/createfont.exe"));
/// `guest/createfont.c` を Windows 実機で動かしたときの標準出力。
pub const CREATEFONT_GOLDEN: &[u8] = include_bytes!("../../../guest/createfont.golden");
/// `guest/createfont.c` の終了コード。
pub const CREATEFONT_EXIT: u32 = 42;

/// InsertMenuItemA と GetMenuStringAを確かめるゲスト (`guest/insertmenu.c`)。
pub const INSERTMENU: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/insertmenu.exe"));
/// `guest/insertmenu.c` を Windows 実機で動かしたときの標準出力。
pub const INSERTMENU_GOLDEN: &[u8] = include_bytes!("../../../guest/insertmenu.golden");
/// `guest/insertmenu.c` の終了コード。
pub const INSERTMENU_EXIT: u32 = 42;
/// 書体の列挙のゲスト (`guest/fontenum.c`)。
pub const FONTENUM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/fontenum.exe"));
/// `guest/fontenum.c` を Windows 実機で動かしたときの標準出力。
pub const FONTENUM_GOLDEN: &[u8] = include_bytes!("../../../guest/fontenum.golden");
/// `guest/fontenum.c` の終了コード。
pub const FONTENUM_EXIT: u32 = 42;
/// DC に論理フォントを選ぶのゲスト (`guest/fontselect.c`)。
pub const FONTSELECT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/fontselect.exe"));
/// `guest/fontselect.c` を Windows 実機で動かしたときの標準出力。
pub const FONTSELECT_GOLDEN: &[u8] = include_bytes!("../../../guest/fontselect.golden");
/// `guest/fontselect.c` の終了コード。
pub const FONTSELECT_EXIT: u32 = 42;
/// 高さ 0 のフォントのゲスト (`guest/gdifont0.c`)。
pub const GDIFONT0: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gdifont0.exe"));
/// `guest/gdifont0.c` を Windows 実機で動かしたときの標準出力。
pub const GDIFONT0_GOLDEN: &[u8] = include_bytes!("../../../guest/gdifont0.golden");
/// `guest/gdifont0.c` の終了コード。
pub const GDIFONT0_EXIT: u32 = 42;

/// モジュールのアドレスを調べる Windows 実測のゲスト (i386)。
pub const MODULEOWNER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/moduleowner.exe"));
/// 実測の三行 (実行ファイル、DLL、イメージではない領域、CRLF)。
pub const MODULEOWNER_GOLDEN: &[u8] = include_bytes!("../../../guest/moduleowner.golden");
/// モジュールのアドレスを調べるゲストが読む DLL。
pub const CAPTURE_OWNER_IMAGE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/capture_owner_image.dll"));

/// 通常のゲストの WNDCLASSEXW と、同じ名前を使う A の登録。
pub const CLASSEXW: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/classexw.exe"));
/// Windows の実測のうち、登録の五行と同じ文字種で照会に成功した二行。
pub const CLASSEXW_GOLDEN: &[u8] = include_bytes!("../../../guest/classexw.golden");
/// 登録だけのゲストの終了コード。
pub const CLASSEXW_EXIT: u32 = 42;
