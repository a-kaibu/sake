/*
 * Notepad++ が import する DLL を全て読み込んだ後に、d2d1 と dwrite が読み込まれていないかと、LOAD_LIBRARY_SEARCH_SYSTEM32 で
 * 初めて読み込んだときの最後のエラー (kernel32 の LoadLibraryExW、Scintilla の起動)。
 */
#include "out.h"

typedef const unsigned short *LPCWSTR;

IMPORT HANDLE WINAPI LoadLibraryExW(LPCWSTR name, HANDLE file, DWORD flags);
IMPORT HANDLE WINAPI LoadLibraryA(const char *name);
IMPORT HANDLE WINAPI GetModuleHandleA(const char *name);

#define MARK 1234u
#define SEARCH_SYSTEM32 0x800u

static const char *const imported[] = {
    "comctl32.dll",
    "shlwapi.dll",
    "shell32.dll",
    "version.dll",
    "crypt32.dll",
    "wintrust.dll",
    "imm32.dll",
    "msimg32.dll",
    "uxtheme.dll",
    "dwmapi.dll",
    "kernel32.dll",
    "user32.dll",
    "gdi32.dll",
    "comdlg32.dll",
    "advapi32.dll",
    "ole32.dll",
    "oleaut32.dll",
    "bcrypt.dll",
};

/* sake が名前では作らない DLL は import して読み込ませる (呼ばない)。 */
IMPORT BOOL WINAPI SymInitialize(HANDLE process, const char *path, BOOL invade);
IMPORT BOOL WINAPI IsNetworkAlive(DWORD *flags);
IMPORT BOOL WINAPI InternetGetConnectedState(DWORD *flags, DWORD reserved);
static void *volatile linked[] = {(void *)SymInitialize, (void *)IsNetworkAlive, (void *)InternetGetConnectedState};

static void loaded(const char *name) {
    put("loaded.");
    put(name);
    put("=");
    put_hex(GetModuleHandleA(name) != NULL);
    put("\r\n");
}

static void load(const char *label, LPCWSTR name) {
    HANDLE got;
    DWORD error;
    SetLastError(MARK);
    got = LoadLibraryExW(name, NULL, SEARCH_SYSTEM32);
    error = GetLastError();
    put("load.");
    put(label);
    put("=");
    put_hex(got != NULL);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    (void)linked[0];
    for (i = 0; i < sizeof(imported) / sizeof(imported[0]); i++) {
        LoadLibraryA(imported[i]);
    }
    load("shcore", L"shcore.dll");
    loaded("d2d1.dll");
    loaded("dwrite.dll");
    load("d2d1", L"d2d1.dll");
    loaded("dwrite.dll");
    load("dwrite", L"dwrite.dll");
    ExitProcess(42);
}
