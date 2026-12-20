/*
 * 前の文字の縦断シナリオ (user32 の CharPrevA)。RealLive の体験版 (c02c) はパスの文字列を後ろから CharPrevA でたどる。
 *
 * 5 つのバイト列 (ASCII、932 の全角の文字、終わりの先頭のバイト、2 バイト目が `\` の全角、先頭のバイトが続くもの) について、
 * 初めから終わりの 0 の 1 つ後までの各位置 `cur` で CharPrevA(初め, cur) が返す位置の初めからの差と最後のエラーを書く
 * (`case.N cur=K prev=P error=E`)。他に初めより前の `cur` (CharPrevA(初め + 2, 初め)) と、NULL の初め (CharPrevA(NULL, 位置))。
 * 各呼び出しの前に最後のエラーを 1234 にする。CI の Windows は ANSI が 1252、日本語版 Windows 実機は 932 (charprev.ja-golden)。
 */
#include "out.h"

IMPORT char *WINAPI CharPrevA(const char *start, const char *current);

#define MARK 1234u
#define CASES 5

static const char CASE0[] = "ab\\c";
static const char CASE1[] = "a\x82\xa0" "b";
static const char CASE2[] = "ab\x82";
static const char CASE3[] = "\x83\x5c\\\x95\x5c";
static const char CASE4[] = "\x82\x82\x82" "a";
static const char *const TEXTS[CASES] = {CASE0, CASE1, CASE2, CASE3, CASE4};
static const DWORD LENGTHS[CASES] = {sizeof CASE0 - 1, sizeof CASE1 - 1, sizeof CASE2 - 1, sizeof CASE3 - 1, sizeof CASE4 - 1};

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

void entry(void) {
    DWORD c;
    DWORD k;
    const char *got;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("charprev: start\r\n");
    for (c = 0; c < CASES; c++) {
        const char *text = TEXTS[c];
        for (k = 0; k <= LENGTHS[c] + 1; k++) {
            SetLastError(MARK);
            got = CharPrevA(text, text + k);
            put_value("case", c);
            put_value(" cur", k);
            put_value(" prev", (DWORD)(got - text));
            put_value(" error", GetLastError());
            put("\r\n");
        }
    }
    SetLastError(MARK);
    got = CharPrevA(CASE0 + 2, CASE0);
    put_value("before prev", (DWORD)(got - CASE0));
    put_value(" error", GetLastError());
    put("\r\n");
    put("charprev: end\r\n");
    ExitProcess(42);
}
