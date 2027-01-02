/*
 * dbghelp のシンボルを探す道。SymInitialize の既定の道、A と W の読み書き、小さいバッファ。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT BOOL WINAPI SymInitialize(HANDLE process, LPCSTR path, BOOL invade);
IMPORT BOOL WINAPI SymInitializeW(HANDLE process, const WCHAR *path, BOOL invade);
IMPORT BOOL WINAPI SymCleanup(HANDLE process);
IMPORT BOOL WINAPI SymGetSearchPath(HANDLE process, char *path, DWORD length);
IMPORT BOOL WINAPI SymGetSearchPathW(HANDLE process, WCHAR *path, DWORD length);
IMPORT BOOL WINAPI SymSetSearchPath(HANDLE process, const char *path);
IMPORT BOOL WINAPI SymSetSearchPathW(HANDLE process, const WCHAR *path);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT DWORD WINAPI GetCurrentDirectoryA(DWORD length, char *path);
IMPORT BOOL WINAPI SetEnvironmentVariableA(LPCSTR name, LPCSTR value);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD error);

static char cwd[600];
static DWORD cwd_length;

static void number(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static void answered(const char *label, DWORD answer) {
    DWORD error = GetLastError();
    put(label);
    number("answer", answer);
    number("error", error);
    put("\r\n");
}

/* 道の中の現在のディレクトリは <cwd> と書く。 */
static void path_text(const char *text) {
    char one[2] = {0, 0};
    DWORD i = 0, j;
    while (text[i]) {
        for (j = 0; j < cwd_length && text[i + j] == cwd[j]; j++) {}
        if (cwd_length && j == cwd_length) {
            put("<cwd>");
            i += j;
            continue;
        }
        one[0] = text[i++];
        put(one);
    }
}

static char narrow[700];
static WCHAR wide[700];

static void shown(const char *label) {
    HANDLE process = GetCurrentProcess();
    BOOL ok;
    DWORD i;
    for (i = 0; i < 700; i++) narrow[i] = 0;
    SetLastError(0xdeadbeef);
    ok = SymGetSearchPath(process, narrow, 600);
    answered(label, (DWORD)ok);
    put(" a=[");
    path_text(narrow);
    put("]\r\n");
    for (i = 0; i < 700; i++) wide[i] = 0;
    SetLastError(0xdeadbeef);
    ok = SymGetSearchPathW(process, wide, 600);
    for (i = 0; i < 699 && wide[i]; i++) narrow[i] = (char)wide[i];
    narrow[i] = 0;
    answered(" wide", (DWORD)ok);
    put(" w=[");
    path_text(narrow);
    put("]\r\n");
}

/* 長さ length のバッファへ読み、書かれた所を示す。 */
static void sized(DWORD length) {
    HANDLE process = GetCurrentProcess();
    BOOL ok;
    DWORD i, error;
    for (i = 0; i < 16; i++) narrow[i] = 'z';
    for (i = 0; i < 16; i++) wide[i] = 'z';
    SetLastError(0xdeadbeef);
    ok = SymGetSearchPath(process, narrow, length);
    error = GetLastError();
    put("size");
    number("length", length);
    number("answer", (DWORD)ok);
    number("error", error);
    for (i = 0; i < 12; i++) {
        put(" ");
        put_hex((unsigned char)narrow[i]);
    }
    put("\r\n");
    SetLastError(0xdeadbeef);
    ok = SymGetSearchPathW(process, wide, length);
    error = GetLastError();
    put("wsize");
    number("length", length);
    number("answer", (DWORD)ok);
    number("error", error);
    for (i = 0; i < 12; i++) {
        put(" ");
        put_hex(wide[i]);
    }
    put("\r\n");
}

static void cleaned(const char *label) {
    SetLastError(0xdeadbeef);
    answered(label, (DWORD)SymCleanup(GetCurrentProcess()));
}

static void initialized(const char *label, const char *path) {
    HANDLE process = GetCurrentProcess();
    SetLastError(0xdeadbeef);
    answered(label, (DWORD)SymInitialize(process, path, FALSE));
}

void entry(void) {
    HANDLE process = GetCurrentProcess();
    static const WCHAR two[] = {'C', ':', '\\', 'o', 'n', 'e', ';', 't', 'w', 'o', 0};
    static const WCHAR empty[] = {0};
    out = GetStdHandle((DWORD)-11);
    cwd_length = GetCurrentDirectoryA(600, cwd);
    SetEnvironmentVariableA("_NT_SYMBOL_PATH", 0);
    SetEnvironmentVariableA("_NT_ALTERNATE_SYMBOL_PATH", 0);
    shown("unopened");
    SetLastError(0xdeadbeef);
    answered("set.unopened", (DWORD)SymSetSearchPathW(process, two));
    initialized("init", 0);
    shown("default");
    SetLastError(0xdeadbeef);
    answered("setw", (DWORD)SymSetSearchPathW(process, two));
    shown("two");
    sized(0);
    sized(1);
    sized(4);
    sized(10);
    sized(11);
    SetLastError(0xdeadbeef);
    answered("seta", (DWORD)SymSetSearchPath(process, "srv*C:\\cache;."));
    shown("narrow");
    SetLastError(0xdeadbeef);
    answered("set.null", (DWORD)SymSetSearchPathW(process, 0));
    shown("reset");
    SetLastError(0xdeadbeef);
    answered("set.empty", (DWORD)SymSetSearchPathW(process, empty));
    shown("emptied");
    SymCleanup(process);
    shown("cleaned");

    SetEnvironmentVariableA("_NT_SYMBOL_PATH", "C:\\sym;C:\\sym2");
    SetEnvironmentVariableA("_NT_ALTERNATE_SYMBOL_PATH", "C:\\alt");
    initialized("init.env", 0);
    shown("env");
    SymCleanup(process);
    initialized("init.given", "C:\\given");
    shown("given");
    SymCleanup(process);
    SetLastError(0xdeadbeef);
    answered("initw", (DWORD)SymInitializeW(process, two, FALSE));
    shown("wide.given");
    SetLastError(0xdeadbeef);
    answered("initw.again", (DWORD)SymInitializeW(process, 0, FALSE));
    SymCleanup(process);
    SetLastError(0xdeadbeef);
    answered("initw.null", (DWORD)SymInitializeW(process, 0, FALSE));
    shown("wide.default");
    SymCleanup(process);
    /* 二度始めたときの数え方と、道の置き換え。 */
    while (SymCleanup(process)) {}
    put("counted\r\n");
    initialized("a.first", "C:\\first");
    SetLastError(0xdeadbeef);
    answered("w.second", (DWORD)SymInitializeW(process, two, FALSE));
    shown("a.w");
    initialized("a.third", "C:\\third");
    shown("a.w.a");
    cleaned("clean1");
    shown("after1");
    cleaned("clean2");
    shown("after2");
    cleaned("clean3");
    cleaned("clean4");
    SetLastError(0xdeadbeef);
    answered("w.first", (DWORD)SymInitializeW(process, two, FALSE));
    initialized("a.second", "C:\\second");
    shown("w.a");
    cleaned("w.clean1");
    shown("w.after1");
    cleaned("w.clean2");
    sized(4);
    put("dbgpath: end\r\n");
    ExitProcess(42);
}
