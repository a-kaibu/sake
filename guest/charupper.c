/*
 * 大文字への写しの縦断シナリオ (user32 の CharUpperA・CharUpperBuffA・CharUpperW)。guest/charlower.c の大文字の側。
 * ShiinaRio の体験版 (2011) は文字列を CharUpperA で大文字にする。
 *
 * - a1.0xR0: w w w w: CharUpperA に一つの文字 (上位の語が 0 のポインタ) を渡した答えの下位のバイト (16 バイトずつ)。
 *   a1.high: 全ての答えの下位のバイトより上の OR。
 * - as.0xR0: w w w w: CharUpperA に 1 バイトの文字列を渡して写した後のバイト (0x00 は写さず 0)。as.answer: 答えが元の
 *   ポインタと同じだった数。
 * - ab.*: CharUpperBuffA の答えと書いた中身 (長さ 0・3・終わりの 0 を越える長さ、NULL と長さ 0)。
 * - one.*・str.*: CharUpperA の答えと最後のエラー (NULL、空の文字列、932 の全角の ａｂ、終わりの先頭のバイト)。
 *   ab.wide: CharUpperBuffA に全角の ａｂ の 4 バイト。
 * - w1.AAAA=BBBB: CharUpperW に一つの文字を渡した答えが LCMapStringW(0x400, LCMAP_UPPERCASE) と違う単位。
 *   ws.AAAA=BBBB: CharUpperW に 256 単位ずつの文字列 (0 の代わりに 1) を渡して写した後が LCMapStringW と違う単位。
 *   w1.high: 一つの文字の答えの上位の語の OR。ws.answer: 文字列を渡した答えが元のポインタと同じだった数 (256 回のうち)。
 *   wone.null: CharUpperW(NULL) の答え。
 *
 * 各行の前に最後のエラーを 1234 にする。CI の Windows は ANSI が 1252。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT char *WINAPI CharUpperA(char *text);
IMPORT DWORD WINAPI CharUpperBuffA(char *text, DWORD length);
IMPORT WCHAR *WINAPI CharUpperW(WCHAR *text);
IMPORT int WINAPI LCMapStringW(DWORD locale, DWORD flags, const WCHAR *text, int len, WCHAR *dest, int dest_len);

#define MARK 1234u
#define LCMAP_UPPERCASE 0x200u
#define CHUNK 256u

static const char HEX[] = "0123456789abcdef";
static char text[16];

static void put_hex4(DWORD value) {
    char digits[5];
    int i;
    for (i = 0; i < 4; i++) {
        digits[i] = HEX[(value >> (4 * (3 - i))) & 0xFu];
    }
    digits[4] = 0;
    put(digits);
}

static void answer(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put(" text=");
    put_hex((DWORD)(unsigned char)text[0] | (DWORD)(unsigned char)text[1] << 8 | (DWORD)(unsigned char)text[2] << 16 |
            (DWORD)(unsigned char)text[3] << 24);
    put("\r\n");
}

static void reset(void) {
    int i;
    for (i = 0; i < 16; i++) {
        text[i] = (char)(0xC0 + i);
    }
    SetLastError(MARK);
}

static void table_single(void) {
    unsigned row;
    unsigned column;
    DWORD high = 0;
    for (row = 0; row < 16; row++) {
        DWORD words[4] = {0, 0, 0, 0};
        for (column = 0; column < 16; column++) {
            DWORD byte = row * 16 + column;
            DWORD got = (DWORD)CharUpperA((char *)byte);
            high |= got & 0xFFFFFF00u;
            words[column / 4] |= (got & 0xFFu) << (8 * (column % 4));
        }
        put("a1.");
        put_hex(row * 16);
        put(":");
        for (column = 0; column < 4; column++) {
            put(" ");
            put_hex(words[column]);
        }
        put("\r\n");
    }
    line("a1.high", high);
}

static void table_string(void) {
    unsigned row;
    unsigned column;
    DWORD same = 0;
    for (row = 0; row < 16; row++) {
        DWORD words[4] = {0, 0, 0, 0};
        for (column = 0; column < 16; column++) {
            unsigned byte = row * 16 + column;
            text[0] = (char)byte;
            text[1] = 0;
            if (byte != 0) {
                if (CharUpperA(text) == text) {
                    same++;
                }
            }
            words[column / 4] |= (DWORD)(unsigned char)text[0] << (8 * (column % 4));
        }
        put("as.");
        put_hex(row * 16);
        put(":");
        for (column = 0; column < 4; column++) {
            put(" ");
            put_hex(words[column]);
        }
        put("\r\n");
    }
    line("as.answer", same);
}

static void calls(void) {
    reset();
    answer("one.null", (DWORD)CharUpperA(0));
    reset();
    text[0] = 0;
    answer("str.empty", (DWORD)CharUpperA(text) == (DWORD)text);
    reset();
    text[4] = 0;
    answer("str.four", (DWORD)CharUpperA(text) == (DWORD)text);
    reset();
    answer("ab.0", CharUpperBuffA(text, 0));
    reset();
    text[1] = 0;
    answer("ab.3", CharUpperBuffA(text, 3));
    reset();
    text[4] = 0;
    answer("ab.2", CharUpperBuffA(text, 2));
    reset();
    answer("ab.null0", CharUpperBuffA(0, 0));
    /* 932 の全角の ａｂ (82 81 82 82) と、終わりの先頭のバイト (82 0)。1252 では 4 つの一バイトの文字。 */
    reset();
    text[0] = (char)0x82;
    text[1] = (char)0x81;
    text[2] = (char)0x82;
    text[3] = (char)0x82;
    text[4] = 0;
    answer("str.wide", (DWORD)CharUpperA(text) == (DWORD)text);
    reset();
    text[0] = (char)0x82;
    text[1] = (char)0x81;
    text[2] = (char)0x82;
    text[3] = (char)0x82;
    answer("ab.wide", CharUpperBuffA(text, 4));
    reset();
    text[0] = 'a';
    text[1] = (char)0x82;
    text[2] = 0;
    answer("str.lead_end", (DWORD)CharUpperA(text) == (DWORD)text);
}

static void wide(void) {
    static WCHAR chunk[CHUNK + 1];
    static WCHAR raised[CHUNK + 1];
    static WCHAR mapped[CHUNK + 1];
    DWORD first;
    DWORD high = 0;
    DWORD same = 0;
    for (first = 0; first < 0x10000u; first += CHUNK) {
        DWORD i;
        for (i = 0; i < CHUNK; i++) {
            chunk[i] = (WCHAR)(first + i);
            raised[i] = (WCHAR)(first + i);
        }
        if (first == 0) {
            chunk[0] = 1;
            raised[0] = 1;
        }
        chunk[CHUNK] = 0;
        raised[CHUNK] = 0;
        LCMapStringW(0x400u, LCMAP_UPPERCASE, chunk, (int)CHUNK, mapped, (int)CHUNK);
        if (CharUpperW(raised) == raised) {
            same++;
        }
        for (i = 0; i < CHUNK; i++) {
            DWORD unit = first + i;
            if (raised[i] != mapped[i]) {
                put("ws.");
                put_hex4(chunk[i]);
                put("=");
                put_hex4(raised[i]);
                put("\r\n");
            }
            if (unit != 0) {
                DWORD single = (DWORD)CharUpperW((WCHAR *)unit);
                high |= single & 0xFFFF0000u;
                if ((WCHAR)single != mapped[i]) {
                    put("w1.");
                    put_hex4(unit);
                    put("=");
                    put_hex4(single & 0xFFFFu);
                    put("\r\n");
                }
            }
        }
    }
    line("w1.high", high);
    line("ws.answer", same);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("charupper: start\r\n");
    table_single();
    table_string();
    calls();
    wide();
    reset();
    answer("wone.null", (DWORD)CharUpperW(0));
    put("charupper: exit\r\n");
    ExitProcess(42);
}
