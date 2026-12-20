/*
 * 名前の DLL を旗つきで読み込む縦断シナリオ (kernel32 の LoadLibraryExW)。Visual C++ 2015 以降の C の
 * 実行時 (winapi_thunks) は、起動で API セットの名前 (api-ms-win-core-fibers-l1-1-1 など) を
 * LOAD_LIBRARY_SEARCH_SYSTEM32 (0x800) で読み、ERROR_INVALID_PARAMETER なら旗 0 で読み直し、読めた
 * DLL から GetProcAddress で新しい関数 (FlsAlloc・InitializeCriticalSectionEx など) を引く。
 *
 * 名前ごとに、旗 0x800 と旗 0 で読み、ハンドルの有無と最後のエラー、ハンドルがどのモジュールか
 * (kernel32・kernelbase・ntdll・user32・advapi32 の GetModuleHandleA と同じか)、そのハンドルから
 * FlsAlloc・InitializeCriticalSectionEx・LCMapStringEx・CompareStringEx が引けるかを書き、FreeLibrary する。
 */
#include "out.h"

typedef const unsigned short *LPCWSTR;

IMPORT HANDLE WINAPI LoadLibraryExW(LPCWSTR name, HANDLE file, DWORD flags);
IMPORT HANDLE WINAPI GetModuleHandleA(const char *name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, const char *name);
IMPORT BOOL WINAPI FreeLibrary(HANDLE module);

#define MARK 1234u
#define SEARCH_SYSTEM32 0x800u

static const char *const names[] = {
    "kernel32",
    "kernel32.dll",
    "KERNEL32.DLL",
    "kernelbase",
    "user32",
    "advapi32",
    "api-ms-win-appmodel-runtime-l1-1-1",
    "api-ms-win-appmodel-runtime-l1-1-2",
    "api-ms-win-core-datetime-l1-1-1",
    "api-ms-win-core-fibers-l1-1-1",
    "api-ms-win-core-file-l1-2-2",
    "api-ms-win-core-file-l2-1-1",
    "api-ms-win-core-localization-l1-2-1",
    "api-ms-win-core-localization-obsolete-l1-2-0",
    "api-ms-win-core-processthreads-l1-1-2",
    "api-ms-win-core-string-l1-1-0",
    "api-ms-win-core-synch-l1-2-0",
    "api-ms-win-core-synch-l1-2-0.dll",
    "api-ms-win-core-sysinfo-l1-2-1",
    "api-ms-win-core-winrt-l1-1-0",
    "api-ms-win-core-xstate-l2-1-0",
    "api-ms-win-rtcore-ntuser-window-l1-1-0",
    "api-ms-win-security-systemfunctions-l1-1-0",
    "ext-ms-win-kernel32-package-current-l1-1-0",
    "ext-ms-win-ntuser-dialogbox-l1-1-0",
    "ext-ms-win-ntuser-windowstation-l1-1-0",
    "nosuch-sake-module",
};

static const char *const procs[] = {"FlsAlloc", "InitializeCriticalSectionEx", "LCMapStringEx", "CompareStringEx"};

static const char *const modules[] = {"kernel32.dll", "kernelbase.dll", "ntdll.dll", "user32.dll", "advapi32.dll"};

static unsigned short wide[128];

static void widen(const char *text) {
    DWORD i = 0;
    while (text[i] != 0 && i + 1 < sizeof wide / sizeof wide[0]) {
        wide[i] = (unsigned char)text[i];
        i++;
    }
    wide[i] = 0;
}

static void load(const char *name, DWORD flags) {
    HANDLE module;
    DWORD error, i;
    widen(name);
    SetLastError(MARK);
    module = LoadLibraryExW(wide, NULL, flags);
    error = GetLastError();
    put(name);
    put(flags == 0 ? " flags=0" : " flags=0x800");
    put(module == NULL ? " null" : " loaded");
    put(" error=");
    put_hex(error);
    if (module != NULL) {
        put(" is=");
        for (i = 0; i < sizeof modules / sizeof modules[0]; i++) {
            if (module == GetModuleHandleA(modules[i])) {
                put(modules[i]);
                break;
            }
        }
        if (i == sizeof modules / sizeof modules[0]) {
            put("other");
        }
        for (i = 0; i < sizeof procs / sizeof procs[0]; i++) {
            put(" ");
            put(procs[i]);
            put(GetProcAddress(module, procs[i]) != NULL ? "=found" : "=missing");
        }
        put(" freed=");
        put_hex((DWORD)FreeLibrary(module));
    }
    put("\r\n");
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("loadexw: start\r\n");
    for (i = 0; i < sizeof names / sizeof names[0]; i++) {
        load(names[i], SEARCH_SYSTEM32);
        load(names[i], 0);
    }
    put("loadexw: end\r\n");
    ExitProcess(42);
}
