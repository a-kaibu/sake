/*
 * dwrite.dll を読み込んだプロセスに読み込まれている DLL の縦断シナリオ。体験版は GetModuleHandleA で他の DLL が読み込まれているかを
 * 問う。
 *
 * dwrite.dll を LoadLibraryA で読み込む前、読み込んだ後、工場を作って放した後、FreeLibrary で放した後に、KnownDLLs と描画の DLL の名前を
 * GetModuleHandleA で問い、読み込まれていればそのパスも書く。msvcrt は C のランタイムのゲストの DLL で後から読み込めないので問わない。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwrite.h"

typedef HRESULT(WINAPI *CREATEFN)(DWORD type, const GUID *iid, void **factory);

IMPORT HANDLE WINAPI LoadLibraryA(const char *name);
IMPORT HANDLE WINAPI GetModuleHandleA(const char *name);
IMPORT DWORD WINAPI GetModuleFileNameA(HANDLE module, char *name, DWORD size);
IMPORT BOOL WINAPI FreeLibrary(HANDLE module);
IMPORT void *WINAPI GetProcAddress(HANDLE module, const char *name);

static void known(const char *tag) {
    static const char *const names[] = {
        "advapi32.dll", "clbcatq.dll", "combase.dll", "comdlg32.dll", "coml2.dll", "difxapi.dll", "gdi32.dll", "gdi32full.dll",
        "gdiplus.dll", "imagehlp.dll", "imm32.dll", "kernel32.dll", "kernelbase.dll", "msctf.dll", "msvcp_win.dll",
        "normaliz.dll", "nsi.dll", "ntdll.dll", "ole32.dll", "oleaut32.dll", "psapi.dll", "rpcrt4.dll", "sechost.dll",
        "setupapi.dll", "shcore.dll", "shell32.dll", "shlwapi.dll", "ucrtbase.dll", "user32.dll", "win32u.dll", "wldap32.dll",
        "ws2_32.dll", "wow64.dll", "usp10.dll", "comctl32.dll", "uxtheme.dll", "d2d1.dll", "d3d11.dll", "d3d9.dll", "dxgi.dll",
        "windowscodecs.dll", "winmm.dll", "version.dll", "bcryptprimitives.dll",
    };
    char path[260];
    DWORD i;
    for (i = 0; i < sizeof names / sizeof names[0]; i++) {
        HANDLE module = GetModuleHandleA(names[i]);
        put(tag);
        put(" ");
        put(names[i]);
        put("=");
        put_hex((DWORD)(module != NULL));
        if (module != NULL && GetModuleFileNameA(module, path, sizeof path) != 0) {
            put(" path=");
            put(path);
        }
        put("\r\n");
    }
}

void entry(void) {
    HANDLE module;
    CREATEFN create;
    void *factory = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dwmods: start\r\n");
    known("before");
    module = LoadLibraryA("dwrite.dll");
    line("load", module != NULL);
    known("loaded");
    create = (CREATEFN)GetProcAddress(module, "DWriteCreateFactory");
    line("factory", (DWORD)create(0, &IID_FACTORY, &factory));
    known("factory");
    line("release", release(factory));
    known("released");
    line("free", (DWORD)FreeLibrary(module));
    line("still", GetModuleHandleA("dwrite.dll") != NULL);
    known("freed");
    put("dwmods: done\r\n");
    ExitProcess(42);
}
