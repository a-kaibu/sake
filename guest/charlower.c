/*
 * 小文字への写しと次の文字の縦断シナリオ (user32 の CharLowerA・CharLowerBuffA・CharLowerW・CharNextA)。
 * 吉里吉里2 (Delphi の SysUtils) はファイルの名前を CharLowerA で小文字にする。
 *
 * - a1.0xR0: w w w w: CharLowerA に一つの文字 (上位の語が 0 のポインタ) を渡した答えの下位のバイト (16 バイトずつ)。
 *   a1.high: 全ての答えの下位のバイトより上の OR。
 * - as.0xR0: w w w w: CharLowerA に 1 バイトの文字列を渡して写した後のバイト (0x00 は写さず 0)。as.answer: 答えが元の
 *   ポインタと同じだった数。
 * - ab.*: CharLowerBuffA の答えと書いた中身 (長さ 0・3・終わりの 0 を越える長さ、NULL と長さ 0)。
 * - one.*・str.*: CharLowerA の答えと最後のエラー (NULL、空の文字列)。
 * - w1.AAAA=BBBB: CharLowerW に一つの文字を渡した答えが LCMapStringW(0x400, LCMAP_LOWERCASE) と違う単位。
 *   ws.AAAA=BBBB: CharLowerW に 1 単位の文字列を渡して写した後が LCMapStringW と違う単位。w1.high: 答えの上位の語の OR。
 * - next.*: CharNextA が返す位置の、元からの差 (普通の文字・終わりの 0・932 の先頭のバイト)。
 *
 * 各行の前に最後のエラーを 1234 にする。CI の Windows は ANSI が 1252。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT char *WINAPI CharLowerA(char *text);
IMPORT DWORD WINAPI CharLowerBuffA(char *text, DWORD length);
IMPORT WCHAR *WINAPI CharLowerW(WCHAR *text);
IMPORT char *WINAPI CharNextA(const char *text);
IMPORT int WINAPI LCMapStringW(DWORD locale, DWORD flags, const WCHAR *text, int len, WCHAR *dest, int dest_len);

#define MARK 1234u
#define LCMAP_LOWERCASE 0x100u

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
            DWORD got = (DWORD)CharLowerA((char *)byte);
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
                if (CharLowerA(text) == text) {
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
    answer("one.null", (DWORD)CharLowerA(0));
    reset();
    text[0] = 0;
    answer("str.empty", (DWORD)CharLowerA(text) == (DWORD)text);
    reset();
    text[4] = 0;
    answer("str.four", (DWORD)CharLowerA(text) == (DWORD)text);
    reset();
    answer("ab.0", CharLowerBuffA(text, 0));
    reset();
    text[1] = 0;
    answer("ab.3", CharLowerBuffA(text, 3));
    reset();
    text[4] = 0;
    answer("ab.2", CharLowerBuffA(text, 2));
    reset();
    answer("ab.null0", CharLowerBuffA(0, 0));
}

static void wide(void) {
    static WCHAR one[2];
    static WCHAR mapped[2];
    DWORD unit;
    DWORD high = 0;
    for (unit = 1; unit < 0x10000u; unit++) {
        DWORD single = (DWORD)CharLowerW((WCHAR *)unit);
        WCHAR expected;
        high |= single & 0xFFFF0000u;
        one[0] = (WCHAR)unit;
        one[1] = 0;
        mapped[0] = (WCHAR)unit;
        LCMapStringW(0x400u, LCMAP_LOWERCASE, one, 1, mapped, 1);
        expected = mapped[0];
        if ((WCHAR)single != expected) {
            put("w1.");
            put_hex4(unit);
            put("=");
            put_hex4(single & 0xFFFFu);
            put("\r\n");
        }
        CharLowerW(one);
        if (one[0] != expected) {
            put("ws.");
            put_hex4(unit);
            put("=");
            put_hex4(one[0]);
            put("\r\n");
        }
    }
    line("w1.high", high);
}

static void next(const char *name, const char *bytes) {
    const char *got;
    int i;
    for (i = 0; i < 4; i++) {
        text[i] = bytes[i];
    }
    SetLastError(MARK);
    got = CharNextA(text);
    answer(name, (DWORD)(got - text));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    table_single();
    table_string();
    calls();
    wide();
    next("next.plain", "ab\0\0");
    next("next.end", "\0b\0\0");
    next("next.lead", "\x81\x40\0\0");
    next("next.lead_end", "\x81\0\0\0");
    ExitProcess(42);
}
