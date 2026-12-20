/*
 * 小文字への写しと次の文字の縦断シナリオ (user32 の CharLowerA・CharLowerBuffA・CharLowerW・CharNextA)。
 * 吉里吉里2 (Delphi の SysUtils) はファイルの名前を CharLowerA で小文字にする。
 *
 * - a1.0xR0: w w w w: CharLowerA に一つの文字 (上位の語が 0 のポインタ) を渡した答えの下位のバイト (16 バイトずつ)。
 *   a1.high: 全ての答えの下位のバイトより上の OR。
 * - as.0xR0: w w w w: CharLowerA に 1 バイトの文字列を渡して写した後のバイト (0x00 は写さず 0)。as.answer: 答えが元の
 *   ポインタと同じだった数。
 * - ab.*: CharLowerBuffA の答えと書いた中身 (長さ 0・3・終わりの 0 を越える長さ、NULL と長さ 0)。
 * - one.*・str.*: CharLowerA の答えと最後のエラー (NULL、空の文字列、932 の全角の ＡＢ、終わりの先頭のバイト)。
 *   ab.wide: CharLowerBuffA に全角の ＡＢ の 4 バイト。
 * - w1.AAAA=BBBB: CharLowerW に一つの文字を渡した答えが LCMapStringW(0x400, LCMAP_LOWERCASE) と違う単位。
 *   ws.AAAA=BBBB: CharLowerW に 256 単位ずつの文字列 (0 の代わりに 1) を渡して写した後が LCMapStringW と違う単位。
 *   w1.high: 一つの文字の答えの上位の語の OR。ws.answer: 文字列を渡した答えが元のポインタと同じだった数 (256 回のうち)。
 *   wone.null: CharLowerW(NULL) の答え。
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
    /* 932 の全角の ＡＢ (82 60 82 61) と、終わりの先頭のバイト (82 0)。1252 では 4 つの一バイトの文字。 */
    reset();
    text[0] = (char)0x82;
    text[1] = (char)0x60;
    text[2] = (char)0x82;
    text[3] = (char)0x61;
    text[4] = 0;
    answer("str.wide", (DWORD)CharLowerA(text) == (DWORD)text);
    reset();
    text[0] = (char)0x82;
    text[1] = (char)0x60;
    text[2] = (char)0x82;
    text[3] = (char)0x61;
    answer("ab.wide", CharLowerBuffA(text, 4));
    reset();
    text[0] = 'A';
    text[1] = (char)0x82;
    text[2] = 0;
    answer("str.lead_end", (DWORD)CharLowerA(text) == (DWORD)text);
}

static void wide(void) {
    static WCHAR chunk[CHUNK + 1];
    static WCHAR lowered[CHUNK + 1];
    static WCHAR mapped[CHUNK + 1];
    DWORD first;
    DWORD high = 0;
    DWORD same = 0;
    for (first = 0; first < 0x10000u; first += CHUNK) {
        DWORD i;
        for (i = 0; i < CHUNK; i++) {
            chunk[i] = (WCHAR)(first + i);
            lowered[i] = (WCHAR)(first + i);
        }
        if (first == 0) {
            chunk[0] = 1;
            lowered[0] = 1;
        }
        chunk[CHUNK] = 0;
        lowered[CHUNK] = 0;
        LCMapStringW(0x400u, LCMAP_LOWERCASE, chunk, (int)CHUNK, mapped, (int)CHUNK);
        if (CharLowerW(lowered) == lowered) {
            same++;
        }
        for (i = 0; i < CHUNK; i++) {
            DWORD unit = first + i;
            if (lowered[i] != mapped[i]) {
                put("ws.");
                put_hex4(chunk[i]);
                put("=");
                put_hex4(lowered[i]);
                put("\r\n");
            }
            if (unit != 0) {
                DWORD single = (DWORD)CharLowerW((WCHAR *)unit);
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
    reset();
    answer("wone.null", (DWORD)CharLowerW(0));
    ExitProcess(42);
}
