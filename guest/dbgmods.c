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

/* 道を書く DLL。並びは走らせるたびに変わるので、集めてから決まった順に書く。 */
static const char *const wanted[] = { "ntdll.dll", "kernel32.dll", "kernelbase.dll", "dbghelp.dll", "ucrtbase.dll", "msvcp_win.dll", "combase.dll", "oleaut32.dll", "rpcrt4.dll" };
#define WANTED (sizeof wanted / sizeof wanted[0])
static char paths[WANTED][512];

static void collect(const void *name, int wide_name) {
    char text[512];
    const char *base, *p;
    unsigned i, j;
    for (i = 0; i < 511; i++) {
        unsigned c = wide_name ? ((const WCHAR *)name)[i] : ((const unsigned char *)name)[i];
        if (!c) break;
        text[i] = (char)c;
    }
    text[i] = 0;
    base = text;
    for (p = text; *p; p++)
        if (*p == '\\') base = p + 1;
    for (i = 0; i < WANTED; i++) {
        const char *w = wanted[i];
        for (j = 0; base[j] && (base[j] | 32) == (w[j] | 32); j++) {}
        if (!base[j] && !w[j])
            for (j = 0; j < 512; j++) paths[i][j] = text[j < 511 ? j : 511];
    }
}

static BOOL WINAPI seen(const void *name, U64 base, DWORD size, void *context, int wide) {
    char lower[512];
    narrow(name, wide, lower);
    calls++;
    collect(name, wide);
    if (base == exe || base == kernel) {
        number("call", calls == 1);
        put(base == exe ? " exe" : " kernel32");
        number("context", context == &context_mark);
        number("size", size >= 0x1000);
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

/* x64 の呼び出しの道を通す試験は、名前で直に呼ぶ所を数える。 */
static BOOL WINAPI narrow_names(HANDLE process, void *callback, void *context) {
    return EnumerateLoadedModules64(process, callback, context);
}

static BOOL WINAPI wide_names(HANDLE process, void *callback, void *context) {
    return EnumerateLoadedModulesW64(process, callback, context);
}

static BOOL WINAPI extended_names(HANDLE process, void *callback, void *context) {
    return EnumerateLoadedModulesEx(process, callback, context);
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
    walk("ansi", narrow_names, GetCurrentProcess(), ansi);
    walk("wide", wide_names, GetCurrentProcess(), wide);
    walk("ex", extended_names, GetCurrentProcess(), ansi);
    stop_after = 1;
    walk("stop.first", narrow_names, GetCurrentProcess(), ansi);
    stop_after = 2;
    walk("stop.second", wide_names, GetCurrentProcess(), wide);
    stop_after = 0;
    for (DWORD i = 0; i < WANTED; i++) {
        put("path ");
        put(wanted[i]);
        put(" ");
        put(paths[i]);
        put("\r\n");
    }
    walk("null.process", narrow_names, 0, ansi);
    walk("null.callback", narrow_names, GetCurrentProcess(), 0);
    put("dbgmods: end\r\n");
    ExitProcess(42);
}
