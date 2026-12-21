/*
 * WinRT の初期化の縦断シナリオ (kernel32 の LoadLibraryExW・GetProcAddress、combase の RoInitialize・RoUninitialize・
 * CoInitializeEx、ole32 の CoInitialize・CoInitializeEx・CoUninitialize)。Unity 5.6 の実行ファイルは、起動で API の集まりの
 * 名前 (com・winrt・winrt-string) を旗 0 で読み、関数を引いてから RoInitialize(0) を呼ぶ。
 *
 * - load.<名前>.<旗>: 読んだ答えが NULL か、最後のエラー、LoadLibraryA("combase.dll") と同じハンドルか。
 * - proc.<名前>: GetProcAddress の答えが NULL か、最後のエラー。
 * - 他の行は、呼んだ答え (HRESULT) と最後のエラー。呼ぶ前に最後のエラーを 1234 にする。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef DWORD(WINAPI *INIT)(DWORD kind);
typedef void(WINAPI *UNINIT)(void);

IMPORT HANDLE WINAPI LoadLibraryExW(const unsigned short *name, HANDLE file, DWORD flags);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);
IMPORT DWORD WINAPI CoInitialize(LPVOID reserved);
IMPORT DWORD WINAPI CoInitializeEx(LPVOID reserved, DWORD kind);
IMPORT void WINAPI CoUninitialize(void);

#define MARK 1234u

static const char *const NAMES[] = {"api-ms-win-core-com-l1-1-1.dll", "api-ms-win-core-winrt-l1-1-0.dll", "api-ms-win-core-winrt-string-l1-1-0.dll"};
static const char *const PROCS[] = {
    "RoInitialize",          "RoUninitialize",        "RoGetActivationFactory",       "RoActivateInstance",  "RoGetAgileReference",
    "WindowsCompareStringOrdinal", "WindowsCreateString", "WindowsCreateStringReference", "WindowsDeleteString", "WindowsDuplicateString",
    "WindowsGetStringRawBuffer",
};

static INIT ro_init;
static UNINIT ro_uninit;

static void row(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static HANDLE load(DWORD index, DWORD flags) {
    unsigned short wide[64];
    DWORD i = 0;
    HANDLE module;
    do {
        wide[i] = (unsigned char)NAMES[index][i];
    } while (NAMES[index][i++] != 0);
    SetLastError(MARK);
    module = LoadLibraryExW(wide, NULL, flags);
    put("load.");
    put(NAMES[index]);
    row(flags == 0 ? ".0" : ".800", module == NULL);
    return module;
}

static void ro(const char *name, DWORD kind) {
    DWORD result;
    SetLastError(MARK);
    result = ro_init(kind);
    row(name, result);
}

static void ro_end(const char *name) {
    SetLastError(MARK);
    ro_uninit();
    row(name, 0);
}

static void co(const char *name, DWORD kind) {
    DWORD result;
    SetLastError(MARK);
    result = CoInitializeEx(NULL, kind);
    row(name, result);
}

static void co_end(const char *name) {
    SetLastError(MARK);
    CoUninitialize();
    row(name, 0);
}

/* 主スレッドが STA のままの、別のスレッド: 初期化していないスレッドでの種類ごとの答え。 */
static DWORD WINAPI multi(LPVOID unused) {
    (void)unused;
    co("mta.first", 0);
    co("mta.again", 0);
    co("mta.to_sta", 2);
    ro("mta.ro_sta", 0);
    ro("mta.ro_mta", 1);
    ro_end("mta.ro_end");
    co_end("mta.end.1");
    co_end("mta.end.2");
    co_end("mta.end.extra");
    return 0;
}

static DWORD WINAPI single(LPVOID unused) {
    (void)unused;
    co("sta.first", 2);
    co("sta.ole1dde", 6);
    co("sta.to_mta", 0);
    ro("sta.ro_mta", 1);
    ro("sta.ro_sta", 0);
    ro_end("sta.ro_end");
    co_end("sta.end.1");
    co_end("sta.end.2");
    ro("sta.ro_bad", 2);
    ro("sta.ro_mta_fresh", 1);
    ro_end("sta.ro_mta_end");
    ro_end("sta.ro_extra");
    return 0;
}

static void run(THREAD_START start) {
    HANDLE thread = CreateThread(NULL, 0, start, NULL, 0, NULL);
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
}

void entry(void) {
    HANDLE modules[3], combase;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("winrtinit: start\r\n");
    for (i = 0; i < 3; i++) {
        modules[i] = load(i, 0);
    }
    for (i = 0; i < 3; i++) {
        load(i, 0x800);
    }
    SetLastError(MARK);
    combase = LoadLibraryA("combase.dll");
    row("load.combase.dll", combase == NULL);
    for (i = 0; i < 3; i++) {
        put(NAMES[i]);
        line(".same", modules[i] == combase);
    }
    for (i = 0; i < sizeof PROCS / sizeof PROCS[0]; i++) {
        void *address;
        SetLastError(MARK);
        address = GetProcAddress(modules[2], PROCS[i]);
        put("proc.");
        row(PROCS[i], address == NULL);
    }
    ro_init = (INIT)GetProcAddress(modules[1], "RoInitialize");
    ro_uninit = (UNINIT)GetProcAddress(modules[1], "RoUninitialize");
    ro("ro.first", 0);
    ro("ro.again", 0);
    ro("ro.to_mta", 1);
    co("ro.co_sta", 2);
    co("ro.co_mta", 0);
    SetLastError(MARK);
    row("ro.co_init", CoInitialize(NULL));
    run(multi);
    run(single);
    co_end("ro.co_end.1");
    co_end("ro.co_end.2");
    ro_end("ro.end.1");
    ro_end("ro.end.2");
    ro_end("ro.end.extra");
    ro("ro.fresh_mta", 1);
    co("ro.fresh_mta.co_sta", 2);
    ro_end("ro.fresh_mta.end");
    put("winrtinit: exit\r\n");
    ExitProcess(42);
}
