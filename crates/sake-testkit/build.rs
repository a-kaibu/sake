//! guest/ のゲストを、i686 の Windows の実行ファイルとしてビルドする。
//!
//! 使う道具は clang、lld-link、llvm-dlltool で、`SAKE_LLVM_BIN` を指定すればそのディレクトリの
//! ものを使う。道具が無ければビルドを失敗させる (試験を黙って省かない)。生成物は `OUT_DIR` に置き、
//! リポジトリには入れない。

use sake_guestbuild::{compile, import_library, link_dll, link_exe};

/// ビルドするゲスト。
const GUESTS: [&str; 263] = ["headless", "exit_during_read", "benchclick", "dsound", "window", "gdi", "audio", "input", "gui", "ddraw", "ddcaps", "ddenum", "ddquery", "ddsurfq", "ddmode", "ddrest", "ddlegacy", "ddobj", "ddver", "ddflip", "ddpal", "dddc", "ddlock", "ddkey", "ddclip", "ddover", "ddstretch", "gdihatch", "gdipat", "gdiblend", "gditrans", "gdimask", "gdiplg", "gdigrad", "gdistr", "gdiline", "gdicurve", "gdipoly", "gdiround", "gdiframe", "gdibits", "gdistretch", "gditodev", "gdiget", "gdirect", "gdiarc", "gdirgn", "gdiclip", "gditext", "gdifont", "gdifontsys", "gdidraw",
    "gdiellrgn", "gdiellsweep", "gdiarcsweep", "gdiinv", "gditrrsweep", "gditrrv", "gditrr4", "gdirrc", "gditrr90", "gditrrv2", "gditrrdbg", "gdipenw", "gdirop2", "gdiellxor", "gditrrx", "gdi1bpp", "gdi1pen", "gdi1sp", "d3dver", "d3d7dev", "d3d7enum", "d3d7draw", "d3d7tri", "d3d7line", "d3d7fmt", "d3d7rt", "d3d7tex", "d3d7vp", "d3d7idx", "d3d7blend", "d3d7atest", "d3d7tss", "d3d7tex32", "d3d7light", "d3d7zbuf",
    "d3d7vert",
    "d3d7xform", "d3d7vb", "d3d7ckey", "d3d7pv", "d3d7misc", "d3d7fog", "d3d7csv", "d3d7pvs", "d3d7sb", "d3d7clip", "d3d7dps", "d3d7load",
    "gdirgn2", "gdixform", "gdipath", "compute", "tls", "critsec", "dll", "x87", "crt", "slots", "process", "environ", "crtstart", "seek", "cp932", "stdio", "printf", "threadexit", "jump", "locale", "locks", "atof", "signal", "abort", "amsgexit", "modules", "mutex", "clock", "dynamic", "mmtimer", "image", "owndc", "keyboard", "acp", "mbcs", "nls", "version", "frame", "sdlwindow", "screen", "cursor", "joystick", "heap", "semaphore", "track", "capture", "calendar", "tangent", "folders", "wavetext", "sjispath", "mfstack", "mfinvalid", "mfzero", "mfdenormal", "mfoverflow", "mfunderflow", "mfinexact", "seh", "sehunhandled", "sehsearch", "sehrefuse", "sehdisposition", "sehsafe", "sehnoseh", "sehbottom", "vmfail", "addr16", "vquery", "globalmem", "registry", "lstr", "lcdump", "deadlines", "loadex", "imgwrite", "loadstr", "metrics", "devcaps", "metricfirst", "sehunwindro", "sehbadtarget", "palette", "stock", "icons", "muldiv", "atoms", "spi", "heapcreate", "envw", "rescursor", "spifirst", "monitors", "ctype", "compcheck", "procid", "casemap", "namedmutex", "fonts", "curdir", "spikrkr", "windir", "sse", "xmunhandled", "resicon", "oemchar", "accel", "menu", "coinit", "timecaps", "charlower", "delphiapp", "suspended", "affinity", "krkrboot", "mixer", "tickcount", "mcistring", "filesec", "findfile", "krkrpaths", "devbitmap", "krkrmisc", "widefiles", "wndthread", "dostime", "wintext", "drawtext", "findres", "dcstate", "exename", "menustate", "setmenu", "setmenuerr", "killmenu", "showframed", "menuicon", "createerr", "iconerr", "onceadjust", "oncemetrics", "oncemenu", "iconfirst", "onceinfo", "oncepopup", "onceadjustex", "oncemisc", "iconadjust", "oncesetitem", "onceinput", "oncedraw", "oncepeek", "olepicture", "dibcaps", "translateaccel", "createfont", "insertmenu", "fontenum", "fontselect", "gdifont0", "kmisc", "pathcases", "membad"];
/// DLL のゲスト (依存の先から)。guest/<名前>.def が export を決め、import ライブラリも作る。
const GUEST_DLLS: [&str; 2] = ["dllbase", "dllmod"];
/// DLL のゲストの、別の DLL への転送の export。.def に書くと lld-link が i386 の名前の飾り (先頭の
/// `_`) を転送先に付けてしまうので、コマンド行の /export で渡す。
const FORWARDS: [(&str, &str); 2] = [
    ("dllmod", "/export:forwarded_thread_id=KERNEL32.GetCurrentThreadId"),
    ("dllmod", "/export:forwarded_count=dllbase.log_count"),
];
/// SEH のハンドラを置くゲスト。lld-link は既定で /SAFESEH を付け、登録したハンドラの表が空なら像に
/// IMAGE_DLLCHARACTERISTICS_NO_SEH を立てる。Windows はその像のハンドラを全て拒むので、表を持たない
/// 像として作る (SafeSEH の表と NO_SEH は sehsafe と sehnoseh で確かめる)。
const NO_SAFESEH: [&str; 10] = ["seh", "sehunhandled", "sehsearch", "sehrefuse", "sehdisposition", "addr16", "sehunwindro", "sehbadtarget", "sse", "membad"];
/// 実行ファイルのゲストの、別の DLL への転送の export (実行ファイル自身の export の転送を確かめる)。
const EXE_FORWARDS: [(&str, &str); 1] = [("dynamic", "/export:dynamic_forward=KERNEL32.GetLastError")];
/// DLL のゲストが望む基底 (どれも同じなので、一つを除いて再配置される)。
const DLL_BASE: &str = "/base:0x10000000";
/// import ライブラリを作る C のランタイムの DLL (guest/crt/<名前>.def)。
const RUNTIMES: [&str; 1] = ["msvcrt"];
/// import ライブラリを作る DLL。
const DLLS: [&str; 13] = ["kernel32", "user32", "gdi32", "winmm", "ddraw", "advapi32", "ole32", "oleaut32", "comctl32", "version", "shell32", "mpr", "dsound"];

fn build() -> Result<(), String> {
    let (out, guest) = sake_guestbuild::dirs()?;
    let mut libs = Vec::new();
    for dll in DLLS {
        let lib = out.join(format!("{dll}.lib"));
        import_library(&guest.join(format!("{dll}.def")), &lib)?;
        libs.push(lib);
    }
    // C のランタイム (sake では sake-crt の DLL、Windows 実機では OS の DLL) の import ライブラリ。
    for runtime in RUNTIMES {
        let lib = out.join(format!("{runtime}.lib"));
        import_library(&guest.join("crt").join(format!("{runtime}.def")), &lib)?;
        libs.push(lib);
    }
    for name in GUEST_DLLS {
        let obj = compile(&guest, &out, name)?;
        let dll = out.join(format!("{name}.dll"));
        let lib = out.join(format!("{name}.lib"));
        let mut extra = vec![DLL_BASE];
        extra.extend(FORWARDS.iter().filter(|(dll, _)| *dll == name).map(|(_, export)| *export));
        link_dll(&[obj], &libs, &guest.join(format!("{name}.def")), &dll, &lib, &extra)?;
        libs.push(lib);
    }
    for name in GUESTS {
        let mut objects = vec![compile(&guest, &out, name)?];
        objects.extend(sake_guestbuild::resources(&guest, &out, name)?);
        let exe = out.join(format!("{name}.exe"));
        let mut extra: Vec<&str> = if NO_SAFESEH.contains(&name) { vec!["/SAFESEH:NO"] } else { Vec::new() };
        extra.extend(EXE_FORWARDS.iter().filter(|(exe, _)| *exe == name).map(|(_, export)| *export));
        link_exe(&objects, &libs, &exe, &extra)?;
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    sake_guestbuild::main("ゲストをビルドできない", build)
}
