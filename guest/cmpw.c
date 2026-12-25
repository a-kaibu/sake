/*
 * lstrcmpW・lstrcmpiW・lstrlenW (kernel32) の縦断シナリオ。guest/lstrcmpa.c と同じ組と拡張子の組を W 版で比べ、答えと最後のエラー
 * (前に 1234 にする) を書く。プロセスで最初の比べる呼び出しは lstrcmpiW。lstrlenW は、終わりがページの終わりに掛かって
 * 読めない文字列と NULL も数える。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef const WCHAR *LPCWSTR;
IMPORT int WINAPI lstrcmpW(LPCWSTR a, LPCWSTR b);
IMPORT int WINAPI lstrcmpiW(LPCWSTR a, LPCWSTR b);
IMPORT int WINAPI lstrlenW(LPCWSTR text);

#define MARK 1234u

static const WCHAR *const pairs[][2] = {
    {L"CWDP", L"CWDP"}, {L"a", L"b"}, {L"b", L"a"}, {L"a", L"A"}, {L"A", L"a"}, {L"ab", L"aB"}, {L"AB", L"ab"},
    {L"a-b", L"ab"}, {L"-ab", L"ab"}, {L"a'b", L"ab"}, {L"co-op", L"coop"}, {L"a1", L"a10"}, {L"9", L"10"},
    {L"abc", L"ab"}, {L"", L"a"}, {L"", L""}, {L"a b", L"ab"}, {L"a_b", L"a.b"}, {L"Z", L"a"},
    {L"file.dat", L"FILE.DAT"}, {L".bsa", L".BSA"}, {L".ogg", L".bsa"}, {L"\x3055\x3051", L"\x3055\x3051"},
    {L"link", L"Link"}, {L"link", L"linker"},
};

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void both(const char *name, LPCWSTR a, LPCWSTR b) {
    put(name);
    put("\r\n");
    SetLastError(MARK);
    result("  lstrcmpW", (DWORD)lstrcmpW(a, b));
    SetLastError(MARK);
    result("  lstrcmpiW", (DWORD)lstrcmpiW(a, b));
}

void entry(void) {
    WCHAR *page;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("cmpw: start\r\n");
    SetLastError(MARK);
    result("first", (DWORD)lstrcmpiW(L"x", L"y"));
    SetLastError(MARK);
    result("second", (DWORD)lstrcmpiW(L"x", L"y"));
    for (i = 0; i < sizeof pairs / sizeof pairs[0]; i++) {
        line("pair", i);
        both("compare", pairs[i][0], pairs[i][1]);
    }
    both("null-first", NULL, L"a");
    both("null-second", L"a", NULL);
    both("null-both", NULL, NULL);
    both("null-empty", NULL, L"");
    SetLastError(MARK);
    result("length", (DWORD)lstrlenW(L"\x3055\x3051 abc"));
    SetLastError(MARK);
    result("length.empty", (DWORD)lstrlenW(L""));
    SetLastError(MARK);
    result("length.null", (DWORD)lstrlenW(NULL));
    page = (WCHAR *)VirtualAlloc(NULL, 0x2000, MEM_RESERVE, PAGE_READWRITE);
    VirtualAlloc(page, 0x1000, MEM_COMMIT, PAGE_READWRITE);
    for (i = 0; i < 0x800; i++) {
        page[i] = 'a';
    }
    SetLastError(MARK);
    result("length.edge", (DWORD)lstrlenW(page + 0x7F0));
    page[0x7FF] = 0;
    SetLastError(MARK);
    result("length.last", (DWORD)lstrlenW(page + 0x7F0));
    put("cmpw: end\r\n");
    ExitProcess(42);
}
