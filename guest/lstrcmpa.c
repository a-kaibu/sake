/*
 * lstrcmpA (大文字と小文字を区別する比べ方) の縦の測定 (体験版 f5b8 は "CWDP" 同士を比べる)。プロセスで最初の比べる呼び出しを
 * lstrcmpA にして最後のエラーを書き、ASCII の組 (同じ・前・後・大文字と小文字・ハイフン・アポストロフィ・数字・長さ違い) の答えと
 * 最後のエラー、同じ組の CompareStringA(LOCALE_USER_DEFAULT, 0) の答えから 2 を引いた値、NULL の組の答えと最後のエラーを書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT int WINAPI lstrcmpA(LPCSTR a, LPCSTR b);
IMPORT int WINAPI CompareStringA(DWORD locale, DWORD flags, LPCSTR a, int a_length, LPCSTR b, int b_length);

#define MARK 1234u
#define LOCALE_USER_DEFAULT 0x0400u

static const char *const pairs[][2] = {
    {"CWDP", "CWDP"}, {"a", "b"}, {"b", "a"}, {"a", "A"}, {"A", "a"}, {"ab", "aB"}, {"AB", "ab"}, {"a-b", "ab"},
    {"-ab", "ab"}, {"a'b", "ab"}, {"co-op", "coop"}, {"a1", "a10"}, {"9", "10"}, {"abc", "ab"}, {"", "a"},
    {"", ""}, {"a b", "ab"}, {"a_b", "a.b"}, {"Z", "a"}, {"file.dat", "FILE.DAT"},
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

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("lstrcmpa: start\r\n");
    SetLastError(MARK);
    result("first", (DWORD)lstrcmpA("CWDP", "CWDP"));
    SetLastError(MARK);
    result("second", (DWORD)lstrcmpA("CWDP", "CWDP"));
    for (i = 0; i < sizeof pairs / sizeof pairs[0]; i++) {
        put("pair ");
        put(pairs[i][0]);
        put(" | ");
        put(pairs[i][1]);
        put("\r\n");
        SetLastError(MARK);
        result("  lstrcmpA", (DWORD)lstrcmpA(pairs[i][0], pairs[i][1]));
        SetLastError(MARK);
        result("  compare-2", (DWORD)(CompareStringA(LOCALE_USER_DEFAULT, 0, pairs[i][0], -1, pairs[i][1], -1) - 2));
    }
    SetLastError(MARK);
    result("null-first", (DWORD)lstrcmpA(NULL, "a"));
    SetLastError(MARK);
    result("null-second", (DWORD)lstrcmpA("a", NULL));
    SetLastError(MARK);
    result("null-both", (DWORD)lstrcmpA(NULL, NULL));
    SetLastError(MARK);
    result("null-empty", (DWORD)lstrcmpA(NULL, ""));
    put("lstrcmpa: end\r\n");
    ExitProcess(42);
}
