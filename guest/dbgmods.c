/*
 * dbghelp の読み込んだモジュールの列挙 (EnumerateLoadedModules64・W64・Ex)。
 */
#include "out.h"

typedef unsigned long long U64;
typedef unsigned short WCHAR;

IMPORT BOOL WINAPI EnumerateLoadedModules64(HANDLE process, void *callback, void *context);
IMPORT BOOL WINAPI EnumerateLoadedModulesW64(HANDLE process, void *callback, void *context);
IMPORT BOOL WINAPI EnumerateLoadedModulesEx(HANDLE process, void *callback, void *context);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD error);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT DWORD WINAPI GetModuleFileNameA(HANDLE module, char *name, DWORD size);

static DWORD calls, stop_after;
static U64 exe, kernel;

static void number(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

/* 名前を ASCII にして小文字で持つ。 */
static void narrow(const void *name, int wide, char *to) {
    unsigned i;
    for (i = 0; i < 511; i++) {
        unsigned c = wide ? ((const WCHAR *)name)[i] : ((const unsigned char *)name)[i];
        if (!c) break;
        to[i] = (char)(c >= 'A' && c <= 'Z' ? c + 32 : c);
    }
    to[i] = 0;
}

/* 道の有無と、末尾のファイル名を書く。 */
static void shape(const char *text) {
    const char *base = text, *p;
    int path = 0;
    for (p = text; *p; p++)
        if (*p == '\\') base = p + 1, path = 1;
    number("path", (DWORD)path);
    put(" name=");
    put(base);
}

static char context_mark;

static BOOL WINAPI seen(const void *name, U64 base, DWORD size, void *context, int wide) {
    char lower[512];
    narrow(name, wide, lower);
    calls++;
    if (base == exe || base == kernel) {
        number("call", calls == 1);
        put(base == exe ? " exe" : " kernel32");
        number("context", context == &context_mark);
        number("size", size > 0x1000);
        shape(lower);
        put("\r\n");
    }
    return calls != stop_after;
}

static BOOL WINAPI ansi(LPCSTR name, U64 base, DWORD size, void *context) {
    return seen(name, base, size, context, 0);
}

static BOOL WINAPI wide(const WCHAR *name, U64 base, DWORD size, void *context) {
    return seen(name, base, size, context, 1);
}

static void walk(const char *label, BOOL (WINAPI *enumerate)(HANDLE, void *, void *), HANDLE process, void *callback) {
    BOOL answer;
    calls = 0;
    put(label);
    put("\r\n");
    SetLastError(0xdeadbeef);
    answer = enumerate(process, callback, &context_mark);
    number("answer", (DWORD)answer);
    number("error", GetLastError());
    number("many", stop_after ? calls : calls >= 2);
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle((DWORD)-11);
    exe = (SIZE_T)GetModuleHandleA(0);
    kernel = (SIZE_T)GetModuleHandleA("kernel32.dll");
    walk("ansi", EnumerateLoadedModules64, GetCurrentProcess(), ansi);
    walk("wide", EnumerateLoadedModulesW64, GetCurrentProcess(), wide);
    walk("ex", EnumerateLoadedModulesEx, GetCurrentProcess(), ansi);
    stop_after = 1;
    walk("stop.first", EnumerateLoadedModules64, GetCurrentProcess(), ansi);
    stop_after = 2;
    walk("stop.second", EnumerateLoadedModulesW64, GetCurrentProcess(), wide);
    stop_after = 0;
    walk("null.process", EnumerateLoadedModules64, 0, ansi);
    walk("null.callback", EnumerateLoadedModules64, GetCurrentProcess(), 0);
    put("dbgmods: end\r\n");
    ExitProcess(42);
}
