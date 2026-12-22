/*
 * 全ての export が xaudio2_9.dll への回送の xaudio2_8.dll から名前を引き当てたときの、最後のエラーと、xaudio2_9.dll とその
 * import の DLL が読み込まれているか。
 *
 * 行は「した事: 結果 (0 でなければ 1) 最後のエラー (呼ぶ前は 1234 = 4d2) 読み込まれている WATCHED の DLL と、全ての DLL の数」。
 * 数は、実機でも走らせるたびに有ったり無かったりする apphelp を除く。
 */
#include "out.h"

IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT BOOL WINAPI FreeLibrary(HANDLE module);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT BOOL WINAPI EnumProcessModules(HANDLE process, HANDLE *modules, DWORD size, DWORD *needed);

#define MARK 1234u

static const char *const WATCHED[] = {
    "xaudio2_8.dll", "xaudio2_9.dll", "avrt.dll", "combase.dll", "mmdevapi.dll", "msvcp_win.dll", "rpcrt4.dll", "sechost.dll", "shcore.dll", "ucrtbase.dll",
};

static void row(const char *what, DWORD result) {
    static HANDLE modules[400];
    DWORD error = GetLastError();
    DWORD needed = 0;
    DWORD i;
    put(what);
    put(": ");
    put_hex(result != 0);
    put(" ");
    put_hex(error);
    for (i = 0; i < sizeof WATCHED / sizeof WATCHED[0]; i++) {
        if (GetModuleHandleA(WATCHED[i]) != NULL) {
            put(" ");
            put(WATCHED[i]);
        }
    }
    EnumProcessModules(GetCurrentProcess(), modules, sizeof modules, &needed);
    put(" count ");
    put_hex(needed / 4u - (GetModuleHandleA("apphelp.dll") != NULL));
    put("\r\n");
    SetLastError(MARK);
}

static HANDLE load(const char *what, const char *name) {
    HANDLE module = LoadLibraryA(name);
    row(what, (DWORD)module);
    return module;
}

static void find(const char *what, HANDLE module, const char *name) {
    row(what, (DWORD)GetProcAddress(module, name));
}

void entry(void) {
    HANDLE eight, nine;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(MARK);
    row("start", 0);
    eight = load("load 8", "xaudio2_8.dll");
    find("missing name", eight, "NoSuchFunction");
    find("first name", eight, "X3DAudioInitialize");
    find("second name", eight, "XAudio2Create");
    find("first name again", eight, "X3DAudioInitialize");
    nine = load("load 9", "xaudio2_9.dll");
    row("free 9", (DWORD)FreeLibrary(nine));
    eight = load("load 8 again", "xaudio2_8.dll");
    row("free 8", (DWORD)FreeLibrary(eight));
    row("free 8 again", (DWORD)FreeLibrary(eight));
    eight = load("reload 8", "xaudio2_8.dll");
    find("name after reload", eight, "XAudio2Create");
    row("free reloaded 8", (DWORD)FreeLibrary(eight));
    nine = load("load 9 first", "xaudio2_9.dll");
    eight = load("load 8 after 9", "xaudio2_8.dll");
    find("name with 9 loaded", eight, "XAudio2Create");
    row("free 9 under 8", (DWORD)FreeLibrary(nine));
    row("free 8 at last", (DWORD)FreeLibrary(eight));
    put("loadfwd: end\r\n");
    ExitProcess(42);
}
