//! 番号ごとの値の表 (GetSystemMetrics と GetDeviceCaps)、標準のパレットの項目と標準のオブジェクトは、Windows 実機の出力から build.rs が作る。
//!
//! 手で書いた表は推測と測った値の写し間違いを混ぜる (前の GetSystemMetrics の表は 26 個の番号を手で写し、
//! 「スレッドの最初の呼び出しが最後のエラーを 0 にする」と思い込んでいた。実機ではプロセスで最初の一度だけ)。
//!
//! - crates/sake/build.rs が guest/metrics.golden・guest/metricfirst.golden・guest/devcaps.golden・guest/palette.golden
//!   ・guest/stock.golden から表を作る。palette.rs は標準のパレットの 20 個の項目を自分で書かない (`const DEFAULT_ENTRIES`
//!   が無い)。gdi/mod.rs は標準のオブジェクトを作った表 (`stock_objects`) から作り、手で書いた灰色の表 (`STOCK_GRAYS`)
//!   を持たない (前は 6 個のブラシだけを手で書き、ペンとフォントが無かった)。user/icons.rs は LoadIconA・LoadCursorA の
//!   結果を guest/icons.golden から作った表で引く。user/spi.rs は SystemParametersInfoA の結果と構造の中身を
//!   guest/spi.golden から作った表で引き、一度だけの準備は GetSystemMetrics と共にする (guest/spifirst.golden、`SpiOnce` が無い)。
//!   user/monitors.rs は GetMonitorInfoA の作業の領域を同じ表の SPI_GETWORKAREA から引き (`spi::work_area`)、手で書かない。
//!   codepage/bytemap.rs は OemToCharA・CharToOemA の写しを guest/oemchar.golden から作った表で引き、日本語の設定 (OEM も 932)
//!   はそのまま写すと思い込まずに測った 932 の表で読んで戻す。CharLowerA・CharLowerW は LCMapStringW の測った小文字の
//!   写し (`ctype::lower`) で引き、ASCII だけの写しを書かない。
//! - frame.rs と device.rs は作った表を include! し、番号の表を自分で書かない (`const METRICS`、`const LAST_METRIC`、
//!   スレッドごとの `metrics_threads` が無い)。frame.rs の定数は build.rs が書き出す名前 (`SM_CXFRAME` など) から引く。
//! - 関数の入口 (calls.rs) は user32 の関数を呼ぶ前に `metrics.saw` で一度だけの準備の状態を進める (測っていない関数の
//!   後の最初の呼び出しを断るため)。

use crate::{Repo, Report, Rule};

const BUILD_RS: &str = "crates/sake/build.rs";
const FRAME_RS: &str = "crates/sake/src/win/user/frame.rs";
const DEVICE_RS: &str = "crates/sake/src/win/gdi/device.rs";
const CALLS_RS: &str = "crates/sake/src/win/calls.rs";
const PALETTE_RS: &str = "crates/sake/src/win/gdi/palette.rs";
const SURFACE_RS: &str = "crates/sake/src/win/gdi/surface.rs";
const GDI_RS: &str = "crates/sake/src/win/gdi/mod.rs";
const ICONS_RS: &str = "crates/sake/src/win/user/icons.rs";
const SPI_RS: &str = "crates/sake/src/win/user/spi.rs";
const MONITORS_RS: &str = "crates/sake/src/win/user/monitors.rs";
const USER_API_RS: &str = "crates/sake/src/win/user/api.rs";
const MENUS_RS: &str = "crates/sake/src/win/user/menus.rs";
const DEFPROC_RS: &str = "crates/sake/src/win/user/defproc.rs";
const DYNAMIC_RS: &str = "crates/sake/src/win/dynamic.rs";
const OEM_RS: &str = "crates/sake/src/win/codepage/bytemap.rs";
const PRIORITY_RS: &str = "crates/sake/src/win/priority.rs";
const AFFINITY_RS: &str = "crates/sake/src/win/affinity.rs";
const THREADS_RS: &str = "crates/sake/src/win/threads.rs";
const COMPARE_RS: &str = "crates/sake/src/win/codepage/compare.rs";
const MEMSTATUS_RS: &str = "crates/sake/src/win/memstatus.rs";
const INTERLOCKED_RS: &str = "crates/sake/src/win/interlocked.rs";
const FILEVERSION_RS: &str = "crates/sake/src/win/fileversion.rs";
const SPECIAL_RS: &str = "crates/sake/src/win/special.rs";
const ENUMERATE_RS: &str = "crates/sake/src/win/user/enumerate.rs";
const FIND_RS: &str = "crates/sake/src/win/find.rs";
const PATH_RS: &str = "crates/sake/src/win/path.rs";
const FOLDERS_RS: &str = "crates/sake/src/win/folders.rs";
const DOSTIME_RS: &str = "crates/sake/src/win/dostime.rs";
const RESCURSOR_RS: &str = "crates/sake/src/win/user/rescursor.rs";
const WINTEXT_RS: &str = "crates/sake/src/win/user/wintext.rs";
const OBJECT_RS: &str = "crates/sake/src/win/gdi/object.rs";
const FINDRES_RS: &str = "crates/sake/src/win/findres.rs";
const ATTRS_RS: &str = "crates/sake/src/win/gdi/attrs.rs";
const FONTLIST_RS: &str = "crates/sake/src/win/gdi/fontlist.rs";
const GDI_API_RS: &str = "crates/sake/src/win/gdi/api.rs";

/// 在るべき行の断片と、無いときの誤り。
const KEEPS: [(&str, &str, &str); 61] = [
    (BUILD_RS, "guest.join(\"fontenum.932.txt\")", "932 の設定の書体の列挙の表を日本語の Windows で測った guest/fontenum.932.txt から作らない"),
    (BUILD_RS, "guest.join(\"fontenum.golden\")", "書体の列挙の表を guest/fontenum.golden から作らない"),
    (FONTLIST_RS, "include!(concat!(env!(\"OUT_DIR\"), \"/fontlist_table.rs\"));", "fontlist.rs が測った書体の列挙の表を読まない"),
    (GDI_RS, "font: stock(SYSTEM_FONT)", "DC の作成時のフォントが SYSTEM_FONT でない (guest/fontselect.golden の memory.first・screen.first)"),
    (GDI_API_RS, "if win.gdi.is_dead_dc(Hgdi(dc)) {", "SelectObject が DeleteDC で消した DC を ERROR_INVALID_PARAMETER で断らない (guest/fontselect.golden の dead.dc)"),
    (GDI_API_RS, "if win.gdi.is_stock(object) && matches!(win.gdi.get(object), Some(Object::Palette(_))) {", "SelectObject が標準のパレットを ERROR_INVALID_FUNCTION で断らない (guest/fontselect.golden の memory.stock15)"),
    (BUILD_RS, "guest.join(\"metrics.golden\")", "GetSystemMetrics の表を guest/metrics.golden から作らない"),
    (BUILD_RS, "guest.join(\"metricfirst.golden\")", "一度だけの準備を guest/metricfirst.golden から確かめない"),
    (BUILD_RS, "guest.join(\"devcaps.golden\")", "GetDeviceCaps の表を guest/devcaps.golden から作らない"),
    (FRAME_RS, "include!(concat!(env!(\"OUT_DIR\"), \"/metrics_table.rs\"));", "frame.rs が測った GetSystemMetrics の表を読まない"),
    (DEVICE_RS, "include!(concat!(env!(\"OUT_DIR\"), \"/devcaps_table.rs\"));", "device.rs が測った GetDeviceCaps の表を読まない"),
    (CALLS_RS, "self.user.metrics.saw(spec.name);", "user32 の関数を呼ぶ前に一度だけの準備の状態を進めない (測っていない関数の後の最初の呼び出しを断れない)"),
    (FRAME_RS, "const FRAME: i32 = SM_CXFRAME;", "枠の幅を測った表から引かない"),
    (BUILD_RS, "guest.join(\"palette.golden\")", "標準のパレットを guest/palette.golden から作らない"),
    (PALETTE_RS, "include!(concat!(env!(\"OUT_DIR\"), \"/palette_table.rs\"));", "palette.rs が測った標準のパレットを読まない"),
    (BUILD_RS, "guest.join(\"stock.golden\")", "標準のオブジェクトを guest/stock.golden から作らない"),
    (GDI_RS, "include!(concat!(env!(\"OUT_DIR\"), \"/stock_table.rs\"));", "gdi/mod.rs が測った標準のオブジェクトを読まない"),
    (BUILD_RS, "guest.join(\"icons.golden\")", "システムのアイコンとカーソルの表を guest/icons.golden から作らない"),
    (ICONS_RS, "include!(concat!(env!(\"OUT_DIR\"), \"/icons_table.rs\"));", "icons.rs が測ったアイコンとカーソルの表を読まない"),
    (BUILD_RS, "guest.join(\"spi.golden\")", "SystemParametersInfoA の表を guest/spi.golden から作らない"),
    (SPI_RS, "include!(concat!(env!(\"OUT_DIR\"), \"/spi_table.rs\"));", "spi.rs が測った SystemParametersInfoA の表を読まない"),
    (BUILD_RS, "guest.join(\"spifirst.golden\")", "SystemParametersInfoA と GetSystemMetrics が一度だけの準備を共にすることを guest/spifirst.golden から確かめない"),
    (MONITORS_RS, "super::spi::work_area()", "GetMonitorInfoA の作業の領域を SPI_GETWORKAREA の測った表から引かない"),
    (MONITORS_RS, "use super::input::SCREEN;", "画面の矩形を画面の大きさ (input.rs の SCREEN) から作らない"),
    (BUILD_RS, "guest.join(\"oemchar.golden\")", "OEM と ANSI の写しの表を guest/oemchar.golden から作らない"),
    (OEM_RS, "include!(concat!(env!(\"OUT_DIR\"), \"/oem_table.rs\"));", "oem.rs が測った OEM と ANSI の写しの表を読まない"),
    (OEM_RS, "cp932::decode_one(byte, &[], Invalid::Fail)", "日本語の設定の OEM の写しを測った 932 の表で読まない (そのまま写すと思い込む)"),
    (FRAME_RS, "right: rect.right.wrapping_sub(self.border).max(left), bottom: rect.bottom.wrapping_sub(self.border).max(top)", "枠より小さいウィンドウのクライアントを左・上に揃えない (実機は右を左より、下を上より小さくしない、guest/delphiapp.golden)"),
    (FRAME_RS, "CAPTIONED_POPUP => WS_EX_WINDOWEDGE,", "題名の欄のあるポップアップに WS_EX_WINDOWEDGE を足さない (guest/delphiapp.golden)"),
    (USER_API_RS, "class.cursor, class.background, 0, class_name];", "GetClassInfoA が WNDCLASSA の名前に問うたポインタを書かない (guest/delphiapp.golden)"),
    (MENUS_RS, "const SYSTEM_ITEMS: [u32; 7] = [0xF120, 0xF010, 0xF000, 0xF020, 0xF030, 0, 0xF060];", "システムメニューの項目を実機 (guest/delphiapp.golden) の 7 つと違えた"),
    (MENUS_RS, "win.fail(env, at.thread, WinError::INVALID_HANDLE, old)", "SetClassLongA(GCL_HICON) が実機のように最後のエラーを ERROR_INVALID_HANDLE にしない"),
    (DEFPROC_RS, "0 => win.fail(env, at.thread, WinError::INVALID_HANDLE, 0),", "前のアイコンの無い WM_SETICON が実機のように最後のエラーを ERROR_INVALID_HANDLE にしない"),
    (OEM_RS, "use crate::win::ctype::lower;", "CharLowerA・CharLowerW を LCMapStringW の測った小文字の写し (guest/casemap.golden) で引かない"),
    (PRIORITY_RS, "Aimed::Exited => Ok(Reply::Return(0)),", "終わったスレッドの ResumeThread が実機 (guest/suspended.golden の resume.exited) のように 0 を返し最後のエラーを変えない、にならない"),
    (THREADS_RS, "affinity: super::affinity::PROCESSORS", "新しいスレッドの CPU のマスクがプロセスのマスク (guest/affinity.golden の pin.first) から始まらない"),
    (AFFINITY_RS, "let allowed = mask != 0 && mask & !PROCESSORS == 0;", "SetThreadAffinityMask が 0 とプロセスの外のマスクを拒まない (guest/affinity.golden の pin.zero・pin.outside)"),
    (COMPARE_RS, "if win.sorting == Sorting::Unready {", "CompareStringA のプロセスで最初の呼び出しだけが最後のエラーを 0 にする (guest/krkrboot.golden の compare.same と compare.terminated)、にならない"),
    (MEMSTATUS_RS, "let fields = [LENGTH, LOAD,", "GlobalMemoryStatus が渡した dwLength に関わらず 32 を書く (guest/krkrboot.golden の memory.zero_length)、にならない"),
    (INTERLOCKED_RS, "exchange(win, env, at, target, move |_| value, Answer::Old)", "InterlockedExchange が前の値を返さない (guest/krkrboot.golden の exchange)"),
    (FILEVERSION_RS, "len.saturating_mul(2).saturating_add(4)", "GetFileVersionInfoSizeA が資源の長さの 2 倍 + 4 を返さない (guest/krkrpaths.golden の size)"),
    (FILEVERSION_RS, "found.at.checked_add(tree_len).and_then(|at| at.checked_add(SIGNATURE.len()))", "VerQueryValueA の文字の値の ANSI の写しが資源の長さ + 4 + 値の位置に無い (guest/krkrpaths.golden の query.version)"),
    (DEVICE_RS, "if brightness >= u32::from(MONO_WHITE) { WHITE } else { BLACK }", "白黒の装置のビットマップの SetPixel が 0x80 の灰色を白、0x7F を黒にしない (guest/devbitmap.golden の mono.gray・mono.dark)"),
    (SURFACE_RS, "let Some(entry) = super::palette::DEFAULT_ENTRIES.get(", "32 ビットの装置のビットマップの PALETTEINDEX が標準のパレットの色にならない (guest/devbitmap.golden の palette_index)"),
    (FIND_RS, "return win.fail(env, at.thread, WinError::NOACCESS, FALSE);", "閉じた検索のハンドルの FindClose が ERROR_NOACCESS にならない (guest/findfile.golden の list.close.again.error)"),
    (FIND_RS, "if !root {\n        all.extend(dots);", "根でないディレクトリの検索が . と .. を先に返さない (guest/findfile.golden の all.entry)"),
    (PATH_RS, "let upper: String = name.chars().map(upper).collect();", "検索の順が NTFS の大文字の表の順でない"),
    (ENUMERATE_RS, "let Some(hwnd) = enumeration.rest.pop() else {", "EnumWindows が新しく作ったウィンドウから呼ばない (guest/krkrmisc.golden の enum.all)"),
    (ENUMERATE_RS, "return win.fail(env, at.thread, WinError::INVALID_WINDOW_HANDLE, 0);", "GetWindowThreadProcessId の無いウィンドウが ERROR_INVALID_WINDOW_HANDLE で 0 を返さない (guest/wndthread.golden の gone)"),
    (FOLDERS_RS, "return Ok(Reply::Return(ROOT_ATTRIBUTES));", "GetFileAttributes が根 (C:\\) の属性を返さない (guest/widefiles.golden の attr.root)"),
    (DOSTIME_RS, "let steps = ticks.div_ceil(STEP);", "FileTimeToDosDateTime が次の 2 秒の境目へ切り上げない (guest/dostime.golden の to.odd・to.before)"),
    (RESCURSOR_RS, "Ok(word(group, GROUP_HEADER.saturating_add(12)))", "資源のカーソルの組の一つだけの項目を、書いた大きさに関わらず使わない (guest/rescursor.golden の krkr.form)"),
    (WINTEXT_RS, "if let Err(reply) = write_guest(win, env, at, buffer, &[0])? {", "GetWindowTextA がウィンドウを確かめる前に入れ物の先頭を 0 にしない (guest/wintext.golden の silent・gone)"),
    (WINTEXT_RS, "return match write_guest(win, env, at, buffer, &[0])? {", "DefWindowProcA の WM_GETTEXT が負の大きさで先頭に 0 を書かない (guest/wintext.golden の direct.negative)"),
    (RESCURSOR_RS, "Hash::Number => hashed_id(digits)", "FindResourceA が # に続く十進の数を番号として読まない (guest/findres.golden の find.hash_type)"),
    (DEVICE_RS, "MONO_CHECKER_DARK | MONO_CHECKER_LIGHT => Ok([WHITE, BLACK]),", "白黒のビットマップへの灰色のブラシが市松の網かけにならない (guest/devbitmap.golden の mono.blt.gray)"),
    (OBJECT_RS, "Shape::Device(words) => return device_bitmap_object(win, env, at, &words, size, out),", "装置のビットマップの GetObjectA が 24 以上の大きさで BITMAP だけを書かない (guest/devbitmap.golden の object.dibsection)"),
    (FINDRES_RS, "return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);", "LoadResource の NULL の HRSRC が ERROR_INVALID_PARAMETER にならない (guest/findres.golden の load.null)"),
    (BUILD_RS, "indexed::system_colors(&fs::read_to_string(&dcstate)?)", "GetSysColor の表を guest/dcstate.golden から作らない"),
    (ATTRS_RS, "return win.fail(env, at.thread, WinError::INVALID_HANDLE, fail);", "NULL の DC の SetBkColor・SetBkMode・SetTextColor が ERROR_INVALID_HANDLE にならない (guest/dcstate.golden の bkcolor.null_dc)"),
    (SPECIAL_RS, "win.set_last_error(env, at.thread, WinError::NO_TOKEN)?;", "SHGetSpecialFolderPathA の成功が最後のエラーを ERROR_NO_TOKEN にしない (guest/krkrpaths.golden の personal)"),
];

/// 在ってはならない断片 (手で書いた表と、スレッドごとの思い込み)。
const FORBIDS: [(&str, &str, &str); 16] = [
    (FRAME_RS, "const METRICS:", "GetSystemMetrics の値を手で書いた表"),
    (FRAME_RS, "const LAST_METRIC", "GetSystemMetrics の番号の範囲を手で書いた"),
    (FRAME_RS, "metrics_threads", "GetSystemMetrics の準備をスレッドごとにする (実機はプロセスで一度だけ)"),
    (DEVICE_RS, "const DEVICE_CAPS:", "GetDeviceCaps の値を手で書いた表"),
    (PALETTE_RS, "const DEFAULT_ENTRIES:", "標準のパレットの項目を手で書いた表"),
    (GDI_RS, "STOCK_GRAYS", "標準のブラシの色を手で書いた表"),
    (ICONS_RS, "const LOADED_ICONS:", "LoadIconA の結果を手で書いた表"),
    (ICONS_RS, "const LOADED_CURSORS:", "LoadCursorA の結果を手で書いた表"),
    (SPI_RS, "const SPI_SIMPLE:", "SystemParametersInfoA の結果を手で書いた表"),
    (SPI_RS, "const NONCLIENT_METRICS:", "NONCLIENTMETRICSA の中身を手で書いた表"),
    (SPI_RS, "SpiOnce", "SystemParametersInfoA だけの一度だけの準備 (実機は GetSystemMetrics と共にする)"),
    (MONITORS_RS, "const WORK", "作業の領域を手で書いた (SPI_GETWORKAREA の測った表と食い違いうる)"),
    (OEM_RS, "TO_CHAR: [u8", "OEM と ANSI の写しを手で書いた表"),
    (OEM_RS, "TO_OEM: [u8", "OEM と ANSI の写しを手で書いた表"),
    (DYNAMIC_RS, "if served(&stem) {", "import した DLL を表に関数があるときだけ読み込んだものにする (実機は import した DLL を全て読み込み、GetModuleHandleA がハンドルを返す、guest/delphiapp.golden)"),
    (OEM_RS, "to_ascii_lowercase", "小文字を ASCII だけと思い込む (1252 の Š・À なども実機は写す)"),
];

/// 表は測った出力から作る。
pub fn measured_indices(repo: &Repo, report: &mut Report) {
    report.keeps(repo, &KEEPS);
    for (path, needle, problem) in FORBIDS {
        for (at, line) in repo.text(path).lines().enumerate() {
            if line.contains(needle) && !line.trim_start().starts_with("//") {
                report.add(path, at.saturating_add(1), problem);
            }
        }
    }
    prefixes_measured(repo, report);
    if repo.text("crates/sake/src/win/user/mod.rs").contains("metrics_threads") {
        report.add("crates/sake/src/win/user/mod.rs", 1, "GetSystemMetrics の準備をスレッドごとにする (実機はプロセスで一度だけ)");
    }
}

/// 一度だけの準備の前に呼んでよい user32 の関数 (frame.rs の `MEASURED_PREFIX` と `SIZED_PREFIX`) は、どれも
/// その前置きを測ったゲスト (guest/metricfirst.c・guest/spi.c・guest/spikrkr.c) が呼ぶ (測らずに足さない)。
fn prefixes_measured(repo: &Repo, report: &mut Report) {
    let guests = [repo.text("guest/metricfirst.c"), repo.text("guest/spi.c"), repo.text("guest/spikrkr.c")];
    for (at, line) in repo.text(FRAME_RS).lines().enumerate() {
        if !(line.starts_with("const MEASURED_PREFIX:") || line.starts_with("const SIZED_PREFIX:")) {
            continue;
        }
        for name in line.split('"').skip(1).step_by(2) {
            let call = format!("{name}(");
            if !guests.iter().any(|guest| guest.contains(&call)) {
                report.add(FRAME_RS, at.saturating_add(1), format!("前置きの {name} を一度だけの準備の前に呼ぶゲストで測っていない"));
            }
        }
    }
}

/// 自己試験: 測っていない関数を前置きに足す。
fn guessed_prefix(repo: &mut Repo) {
    repo.edit(FRAME_RS, |text| text.replacen("\"EnumDisplayMonitors\"]", "\"EnumDisplayMonitors\", \"GetCursorPos\"]", 1));
}

/// 自己試験: 手で書いた GetSystemMetrics の表を戻す。
fn hand_table(repo: &mut Repo) {
    repo.append(FRAME_RS, "\nconst METRICS: [(u32, i32); 1] = [(0, 1024)];\n");
}

/// 自己試験: 作った表を読まない。
fn no_include(repo: &mut Repo) {
    repo.edit(DEVICE_RS, |text| text.replace("include!(concat!(env!(\"OUT_DIR\"), \"/devcaps_table.rs\"));", ""));
}

/// 自己試験: user32 の関数で準備の状態を進めない。
fn no_saw(repo: &mut Repo) {
    repo.edit(CALLS_RS, |text| text.replace("self.user.metrics.saw(spec.name);", ""));
}

/// 自己試験: 準備をスレッドごとに戻す。
fn per_thread(repo: &mut Repo) {
    repo.append("crates/sake/src/win/user/mod.rs", "\npub struct _Old { pub metrics_threads: u32 }\n");
}

/// 自己試験: 標準のパレットの項目を手で書く。
fn hand_palette(repo: &mut Repo) {
    repo.edit(PALETTE_RS, |text| text.replace("include!(concat!(env!(\"OUT_DIR\"), \"/palette_table.rs\"));", "pub const DEFAULT_ENTRIES: [u32; 1] = [0];"));
}

/// 自己試験: 標準のオブジェクトを手で書いた表に戻す。
fn hand_stock(repo: &mut Repo) {
    repo.edit(GDI_RS, |text| text.replace("include!(concat!(env!(\"OUT_DIR\"), \"/stock_table.rs\"));", "const STOCK_GRAYS: [u8; 5] = [0xFF, 0xC0, 0x80, 0x40, 0x00];"));
}

/// 自己試験: LoadCursorA の結果を手で書く。
fn hand_icons(repo: &mut Repo) {
    repo.edit(ICONS_RS, |text| text.replace("include!(concat!(env!(\"OUT_DIR\"), \"/icons_table.rs\"));", "const LOADED_CURSORS: [(u32, Loaded); 1] = [(32512, Loaded::Shared)];"));
}

/// 自己試験: SystemParametersInfoA の結果を手で書く。
fn hand_spi(repo: &mut Repo) {
    repo.edit(SPI_RS, |text| text.replace("include!(concat!(env!(\"OUT_DIR\"), \"/spi_table.rs\"));", "const SPI_SIMPLE: [Simple; 0] = [];"));
}

/// 自己試験: SystemParametersInfoA だけの準備の状態を戻す。
fn own_spi_once(repo: &mut Repo) {
    repo.append(SPI_RS, "\npub struct SpiOnce;\n");
}

/// 自己試験: GetMonitorInfoA の作業の領域を手で書く。
fn hand_work_area(repo: &mut Repo) {
    repo.edit(MONITORS_RS, |text| text.replace("super::spi::work_area()", "Some(WORK_AREA)"));
    repo.append(MONITORS_RS, "\nconst WORK_AREA: Rect = Rect { left: 0, top: 0, right: 1024, bottom: 720 };\n");
}

/// 自己試験: OEM の写しを手で書く。
fn hand_oem(repo: &mut Repo) {
    repo.edit(OEM_RS, |text| text.replace("include!(concat!(env!(\"OUT_DIR\"), \"/oem_table.rs\"));", "static OEM_TO_CHAR: [u8; 256] = [0; 256];"));
}

/// 自己試験: 日本語の設定の OEM の写しをそのままにする。
fn oem_identity(repo: &mut Repo) {
    repo.edit(OEM_RS, |text| text.replace("cp932::decode_one(byte, &[], Invalid::Fail)", "Ok::<_, ()>((u16::from(byte), ()))"));
}

/// 自己試験: 小文字を ASCII だけにする。
fn ascii_lower(repo: &mut Repo) {
    repo.edit(OEM_RS, |text| text.replace("use crate::win::ctype::lower;", "fn lower(unit: u16) -> u16 { u8::try_from(unit).map_or(unit, |byte| u16::from(byte.to_ascii_lowercase())) }"));
}

/// 自己試験: 枠より小さいウィンドウのクライアントを揃えない。
fn unclamped_client(repo: &mut Repo) {
    repo.edit(FRAME_RS, |text| text.replace("right: rect.right.wrapping_sub(self.border).max(left)", "right: rect.right.wrapping_sub(self.border)"));
}

/// 自己試験: GetClassInfoA が登録した名前のポインタを書く。
fn registered_name(repo: &mut Repo) {
    repo.edit(USER_API_RS, |text| text.replace("class.cursor, class.background, 0, class_name];", "class.cursor, class.background, 0, class.name_addr];"));
}

/// 自己試験: SetClassLongA が最後のエラーを変えない。
fn quiet_class_icon(repo: &mut Repo) {
    repo.edit(MENUS_RS, |text| text.replace("win.fail(env, at.thread, WinError::INVALID_HANDLE, old)", "Ok(Reply::Return(old))"));
}

/// 自己試験: 表に関数のある DLL だけを読み込んだものにする。
fn served_imports_only(repo: &mut Repo) {
    repo.edit(DYNAMIC_RS, |text| text.replace("        self.table_modules.entry(stem).or_default().imported = true;\n    }", "        if served(&stem) {\n            self.table_modules.entry(stem).or_default().imported = true;\n        }\n    }"));
}

/// 自己試験: 終わったスレッドの ResumeThread をエラーにする。
fn exited_resume_fails(repo: &mut Repo) {
    repo.edit(PRIORITY_RS, |text| text.replace("Aimed::Exited => Ok(Reply::Return(0)),", "Aimed::Exited => win.fail(env, at.thread, WinError::INVALID_HANDLE, u32::MAX),"));
}

/// 自己試験: 新しいスレッドの CPU のマスクを最初の CPU だけにする。
fn first_cpu_only(repo: &mut Repo) {
    repo.edit(THREADS_RS, |text| text.replace("affinity: super::affinity::PROCESSORS", "affinity: 1"));
}

/// 自己試験: SetThreadAffinityMask がどのマスクも受け入れる。
fn any_mask(repo: &mut Repo) {
    repo.edit(AFFINITY_RS, |text| text.replace("let allowed = mask != 0 && mask & !PROCESSORS == 0;", "let allowed = true;"));
}

/// 自己試験: CompareStringA が毎回最後のエラーを 0 にする。
fn every_compare_clears(repo: &mut Repo) {
    repo.edit(COMPARE_RS, |text| text.replace("if win.sorting == Sorting::Unready {", "if win.sorting == Sorting::Unready || win.sorting == Sorting::Ready {"));
}

/// 自己試験: GlobalMemoryStatus が渡した長さを残す。
fn echoed_length(repo: &mut Repo) {
    repo.edit(MEMSTATUS_RS, |text| text.replace("let fields = [LENGTH, LOAD,", "let fields = [status, LOAD,"));
}

/// 自己試験: InterlockedExchange が書いた値を返す。
fn exchange_returns_new(repo: &mut Repo) {
    repo.edit(INTERLOCKED_RS, |text| text.replace("exchange(win, env, at, target, move |_| value, Answer::Old)", "exchange(win, env, at, target, move |_| value, Answer::New)"));
}

/// 自己試験: VerQueryValueA が文字の値の ANSI の写しを木の中の値に重ねて書く。
fn ansi_in_place(repo: &mut Repo) {
    repo.edit(FILEVERSION_RS, |text| text.replace("found.at.checked_add(tree_len).and_then(|at| at.checked_add(SIGNATURE.len()))", "Some(found.at)"));
}

/// 自己試験: SHGetSpecialFolderPathA の成功が最後のエラーを 0 にする。
fn quiet_special_folder(repo: &mut Repo) {
    repo.edit(SPECIAL_RS, |text| text.replace("win.set_last_error(env, at.thread, WinError::NO_TOKEN)?;", "win.set_last_error(env, at.thread, WinError::SUCCESS)?;"));
}

/// 自己試験: 白黒の装置のビットマップで 0x80 の灰色を黒にする。
fn mono_gray_black(repo: &mut Repo) {
    repo.edit(DEVICE_RS, |text| text.replace("if brightness >= u32::from(MONO_WHITE) { WHITE } else { BLACK }", "if brightness > u32::from(MONO_WHITE) { WHITE } else { BLACK }"));
}

/// 自己試験: EnumWindows が古いウィンドウから呼ぶ。
fn oldest_window_first(repo: &mut Repo) {
    repo.edit(ENUMERATE_RS, |text| text.replace("let Some(hwnd) = enumeration.rest.pop() else {", "let Some(hwnd) = (!enumeration.rest.is_empty()).then(|| enumeration.rest.remove(0)) else {"));
}

/// 自己試験: 無いウィンドウの GetWindowThreadProcessId が Unsupported で止まる。
fn missing_window_refused(repo: &mut Repo) {
    repo.edit(ENUMERATE_RS, |text| text.replace("return win.fail(env, at.thread, WinError::INVALID_WINDOW_HANDLE, 0);", "return Err(unsupported(API, \"無いウィンドウ\"));"));
}

/// 自己試験: GetWindowTextA が入れ物の先頭を 0 にしない。
fn no_preclear(repo: &mut Repo) {
    repo.edit(WINTEXT_RS, |text| text.replace("if let Err(reply) = write_guest(win, env, at, buffer, &[0])? {", "if let Err(reply) = Ok::<(), Reply>(()) {"));
}

/// 自己試験: 負の大きさの WM_GETTEXT が何も書かない。
fn negative_silent(repo: &mut Repo) {
    repo.edit(WINTEXT_RS, |text| text.replace("return match write_guest(win, env, at, buffer, &[0])? {", "return match Ok::<Result<(), Reply>, End>(Ok(()))? {"));
}

/// 自己試験: # の名前を拒む。
fn hash_refused(repo: &mut Repo) {
    repo.edit(RESCURSOR_RS, |text| text.replace("Hash::Number => hashed_id(digits)", "Hash::Number => None"));
}

/// 自己試験: 白黒への灰色のブラシを白一色にする。
fn gray_solid(repo: &mut Repo) {
    repo.edit(DEVICE_RS, |text| text.replace("MONO_CHECKER_DARK | MONO_CHECKER_LIGHT => Ok([WHITE, BLACK]),", "MONO_CHECKER_DARK | MONO_CHECKER_LIGHT => Ok([WHITE, WHITE]),"));
}

/// 自己試験: 装置のビットマップを DIB と同じ大きさの規則で書く。
fn device_as_dib(repo: &mut Repo) {
    repo.edit(OBJECT_RS, |text| text.replace("Shape::Device(words) => return device_bitmap_object(win, env, at, &words, size, out),", "Shape::Device(words) => words,"));
}

/// 自己試験: NULL の HRSRC を拒む。
fn null_info_refused(repo: &mut Repo) {
    repo.edit(FINDRES_RS, |text| text.replace("return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);", "return Err(unsupported(\"LoadResource\", \"NULL\"));"));
}

/// 自己試験: GetSysColor の表を手で書く。
fn hand_syscolors(repo: &mut Repo) {
    repo.edit(BUILD_RS, |text| text.replace("indexed::system_colors(&fs::read_to_string(&dcstate)?)", "Ok::<String, String>(String::new())"));
}

/// 自己試験: NULL の DC を DC でないハンドルとして拒む。
fn null_dc_refused(repo: &mut Repo) {
    repo.edit(ATTRS_RS, |text| text.replace("return win.fail(env, at.thread, WinError::INVALID_HANDLE, fail);", "return Err(unsupported(api, \"NULL の DC\"));"));
}

/// 自己試験: 根の属性を拒む。
fn root_refused(repo: &mut Repo) {
    repo.edit(FOLDERS_RS, |text| text.replace("return Ok(Reply::Return(ROOT_ATTRIBUTES));", "return Err(unsupported(api, \"根の属性\"));"));
}

/// 自己試験: DOS の時刻を 2 秒の境目へ切り捨てる。
fn dos_floor(repo: &mut Repo) {
    repo.edit(DOSTIME_RS, |text| text.replace("let steps = ticks.div_ceil(STEP);", "let steps = ticks / STEP;"));
}

/// 自己試験: カーソルの組の項目の大きさが 32x64 でなければ拒む。
fn group_size_refused(repo: &mut Repo) {
    repo.edit(RESCURSOR_RS, |text| text.replace("Ok(word(group, GROUP_HEADER.saturating_add(12)))", "if word(group, GROUP_HEADER) != 32 {\n        return Err(unsupported(API, \"測っていない大きさの資源のカーソル\"));\n    }\n    Ok(word(group, GROUP_HEADER + 12))"));
}

/// 自己試験: 閉じた検索のハンドルの FindClose が ERROR_INVALID_HANDLE になる。
fn closed_find_invalid(repo: &mut Repo) {
    repo.edit(FIND_RS, |text| text.replace("return win.fail(env, at.thread, WinError::NOACCESS, FALSE);", "return win.fail(env, at.thread, WinError::INVALID_HANDLE, FALSE);"));
}

/// 自己試験: 検索の順を小文字の順にする。
fn lower_order(repo: &mut Repo) {
    repo.edit(PATH_RS, |text| text.replace("let upper: String = name.chars().map(upper).collect();", "let upper: String = name.to_lowercase();"));
}

/// 自己試験の壊し方。
/// 自己試験: 書体の列挙の表を手で書く。
fn hand_fonts(repo: &mut Repo) {
    repo.edit(FONTLIST_RS, |text| text.replace("include!(concat!(env!(\"OUT_DIR\"), \"/fontlist_table.rs\"));", "static FONT_ROWS: [Listed; 0] = [];\nstatic FONT_LISTS: [(u8, &str, &[u16]); 0] = [];"));
}

/// 自己試験: DC の作成時のフォントを DEFAULT_GUI_FONT にする。
fn gui_font_first(repo: &mut Repo) {
    repo.edit(GDI_RS, |text| text.replace("font: stock(SYSTEM_FONT)", "font: stock(17)"));
}

/// 自己試験: 消した DC を DC でないハンドルとして断る。
fn dead_dc_unsupported(repo: &mut Repo) {
    repo.edit(GDI_API_RS, |text| text.replace("if win.gdi.is_dead_dc(Hgdi(dc)) {", "if false {"));
}

/// 自己試験: 標準のパレットも Unsupported にする。
fn stock_palette_refused(repo: &mut Repo) {
    repo.edit(GDI_API_RS, |text| text.replace("if win.gdi.is_stock(object) && matches!(win.gdi.get(object), Some(Object::Palette(_))) {", "if false {"));
}

pub(crate) const BREAKS: [fn(&mut Repo); 46] = [hand_fonts, gui_font_first, dead_dc_unsupported, stock_palette_refused, hand_table, no_include, no_saw, per_thread, hand_palette, hand_stock, hand_icons, hand_spi, own_spi_once, hand_work_area, guessed_prefix, hand_oem, oem_identity, ascii_lower, unclamped_client, registered_name, quiet_class_icon, served_imports_only, exited_resume_fails, first_cpu_only, any_mask, every_compare_clears, echoed_length, exchange_returns_new, ansi_in_place, quiet_special_folder, mono_gray_black, oldest_window_first, closed_find_invalid, lower_order, missing_window_refused, root_refused, dos_floor, group_size_refused, no_preclear, negative_silent, hash_refused, gray_solid, device_as_dib, null_info_refused, hand_syscolors, null_dc_refused];

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "measured-indices",
    about: "GetSystemMetrics と GetDeviceCaps の表は Windows 実機の出力から build.rs が作り、一度だけの準備はプロセスごと",
    check: measured_indices,
    breaks: &BREAKS,
};
