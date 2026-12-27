/*
 * 名前の DLL を旗つきで読み込む縦断シナリオ (kernel32 の LoadLibraryExW)。Visual C++ 2015 以降の C の
 * 実行時 (winapi_thunks) は、起動で API セットの名前 (api-ms-win-core-fibers-l1-1-1 など) を
 * LOAD_LIBRARY_SEARCH_SYSTEM32 (0x800) で読み、ERROR_INVALID_PARAMETER なら旗 0 で読み直し、読めた
 * DLL から GetProcAddress で新しい関数 (FlsAlloc・InitializeCriticalSectionEx など) を引く。
 *
 * 名前ごとに、旗 0x800 と旗 0 で読み、ハンドルの有無と最後のエラー、ハンドルがどのモジュールか
 * (kernel32・kernelbase・ntdll・user32・advapi32 の GetModuleHandleA と同じか)、そのハンドルから
 * そのファイルの名前、C の実行時が引く関数 (FlsAlloc・InitializeCriticalSectionEx・GetCurrentPackageId など) が
 * 引けるか (引けなければ最後のエラー) を書き、FreeLibrary する。
 */
#include "out.h"

typedef const unsigned short *LPCWSTR;

IMPORT HANDLE WINAPI LoadLibraryExW(LPCWSTR name, HANDLE file, DWORD flags);
IMPORT HANDLE WINAPI GetModuleHandleA(const char *name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, const char *name);
IMPORT BOOL WINAPI FreeLibrary(HANDLE module);
IMPORT DWORD WINAPI GetModuleFileNameA(HANDLE module, char *name, DWORD size);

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
    "uxtheme",
    "uxtheme.dll",
    "comctl32",
    "comctl32.dll",
    "api-ms-win-core-fibers-l1-1-0",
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
    "shcore",
    "shcore.dll",
    "dwmapi.dll",
    "dbghelp.dll",
    "imm32.dll",
    "msimg32.dll",
    "version.dll",
    "shlwapi.dll",
    "psapi.dll",
    "dwrite.dll",
    "d2d1.dll",
    "wintrust.dll",
    "crypt32.dll",
    "nosuch-sake-module",
};

static const char *const procs[] = {
    "FlsAlloc",
    "InitializeCriticalSectionEx",
    "LCMapStringEx",
    "CompareStringEx",
    "GetCurrentPackageId",
    "AppPolicyGetProcessTerminationMethod",
    "AppPolicyGetThreadInitializationType",
    "RoInitialize",
    "SystemFunction036",
    "MessageBoxA",
};

static const char *const modules[] = {"kernel32.dll", "kernelbase.dll", "ntdll.dll", "user32.dll", "advapi32.dll"};

/* 起動したときと終わりに読み込んでいるかを見るモジュール。 */
static const char *const residents[] = {"kernel32.dll", "kernelbase.dll", "ntdll.dll", "user32.dll", "advapi32.dll", "kernel.appcore.dll", "combase.dll", "gdi32.dll", "msvcrt.dll", "shcore.dll", "dwmapi.dll", "imm32.dll", "crypt32.dll", "shlwapi.dll"};

static unsigned short wide[128];

static void widen(const char *text) {
    DWORD i = 0;
    while (text[i] != 0 && i + 1 < sizeof wide / sizeof wide[0]) {
        wide[i] = (unsigned char)text[i];
        i++;
    }
    wide[i] = 0;
}

/* モジュールのファイルの名前 (パスを除き、小文字にしたもの) を書く。 */
static void put_file(HANDLE module) {
    char path[260];
    DWORD length, start = 0, i;
    length = GetModuleFileNameA(module, path, sizeof path);
    path[length < sizeof path ? length : sizeof path - 1] = 0;
    put(" path=");
    put(path);
    for (i = 0; i < length; i++) {
        if (path[i] == '\\') {
            start = i + 1;
        }
    }
    for (i = start; i < length; i++) {
        if (path[i] >= 'A' && path[i] <= 'Z') {
            path[i] = (char)(path[i] - 'A' + 'a');
        }
    }
    path[length < sizeof path ? length : sizeof path - 1] = 0;
    put(" file=");
    put(&path[start]);
}

/* 読み込んでいるモジュールと、その GetModuleFileNameA のパスをそのまま書く。 */
static void resident(const char *tag) {
    DWORD i, length;
    char path[260];
    for (i = 0; i < sizeof residents / sizeof residents[0]; i++) {
        HANDLE module = GetModuleHandleA(residents[i]);
        put(tag);
        put(" ");
        put(residents[i]);
        if (module == NULL) {
            put(" absent\r\n");
            continue;
        }
        length = GetModuleFileNameA(module, path, sizeof path);
        path[length < sizeof path ? length : sizeof path - 1] = 0;
        put(" path=");
        put(path);
        put("\r\n");
    }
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
        put_file(module);
        for (i = 0; i < sizeof procs / sizeof procs[0]; i++) {
            put(" ");
            put(procs[i]);
            SetLastError(MARK);
            if (GetProcAddress(module, procs[i]) != NULL) {
                put("=found");
            } else {
                put("=missing:");
                put_hex(GetLastError());
            }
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
    resident("start");
    for (i = 0; i < sizeof names / sizeof names[0]; i++) {
        load(names[i], SEARCH_SYSTEM32);
        load(names[i], 0);
    }
    resident("end");
    put("loadexw: end\r\n");
    ExitProcess(42);
}
