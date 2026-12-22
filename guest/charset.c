/*
 * 文字セットの組の縦断シナリオ (gdi32 の TranslateCharsetInfo)。
 *
 * - TCI_SRCCHARSET (1): 文字セット 0 から 255 と、範囲の外。
 * - TCI_SRCCODEPAGE (2): コードページの一覧と、組の無いもの。
 * - TCI_SRCFONTSIG (3): fsCsb の一つのビットずつ、二つのビット、0。
 * - TCI_SRCLOCALE (0x1000) と他のフラグ、NULL の出力先と入力。
 */
#include "answer.h"

typedef struct {
    DWORD charset;
    DWORD codepage;
    DWORD usb[4];
    DWORD csb[2];
} CHARSETINFO;

IMPORT BOOL WINAPI TranslateCharsetInfo(DWORD *source, CHARSETINFO *info, DWORD flags);

static void ask(const char *name, DWORD key, DWORD *source, DWORD flags) {
    DWORD info[9];
    BOOL ok;
    DWORD error;
    untouched(info, 9);
    SetLastError(MARK);
    ok = TranslateCharsetInfo(source, (CHARSETINFO *)info, flags);
    error = GetLastError();
    put(name);
    put(" ");
    put_hex(key);
    put(" ok=");
    put_hex((DWORD)ok);
    put(" error=");
    put_hex(error);
    words(" info", info, 9);
}

/* 順番 0 と 1 の、0x9F までの言語と 0x1F までの地域のロケールを全て引き、一つを一行で書く: 番号、答え、コードページ、csb の二語。知らない番号
 * (ERROR_INVALID_PARAMETER) は書かない。 */
static void scan(void) {
    DWORD sort;
    DWORD sub;
    DWORD primary;
    for (sort = 0; sort <= 1; sort++) {
        for (primary = 0; primary < 0xA0; primary++) {
            for (sub = 0; sub < 0x20; sub++) {
                DWORD locale = sort << 16 | sub << 10 | primary;
                DWORD got[5];
                CHARSETINFO info;
                untouched(&info, sizeof info / 4);
                SetLastError(MARK);
                got[0] = locale;
                got[1] = (DWORD)TranslateCharsetInfo((DWORD *)locale, &info, 0x1000);
                if (GetLastError() == 87u) {
                    continue;
                }
                got[2] = info.codepage;
                got[3] = info.csb[0];
                got[4] = info.csb[1];
                words("known", got, 5);
            }
        }
    }
}

void entry(void) {
    static const DWORD pages[] = {0, 1, 3, 42, 437, 708, 720, 737, 775, 850, 852, 855, 857, 858, 860, 861, 862, 863, 864, 865, 866, 869, 874, 932, 936, 949, 950, 1200, 1250, 1251, 1252, 1253, 1254, 1255, 1256, 1257, 1258, 1361, 10000, 20127, 28591, 65001, 0xFFFF};
    static const DWORD locales[] = {0, 0x400, 0x409, 0x411, 0x412, 0x404, 0x804, 0x419, 0x41E, 0x41F, 0x42A, 0x439, 0x7F, 0x9F};
    static const DWORD flags[] = {0, 4, 5, 0x2000, 0x1001, 0xFFFFFFFFu};
    DWORD signature[2];
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i <= 257; i++) {
        ask("charset", i, (DWORD *)i, 1);
    }
    ask("charset", 0x180, (DWORD *)0x180, 1);
    ask("charset", 0x10080, (DWORD *)0x10080, 1);
    for (i = 0; i < sizeof pages / sizeof pages[0]; i++) {
        ask("codepage", pages[i], (DWORD *)pages[i], 2);
    }
    for (i = 0; i < 64; i++) {
        signature[0] = i < 32 ? 1u << i : 0;
        signature[1] = i < 32 ? 0 : 1u << (i - 32);
        ask("signature", i, signature, 3);
    }
    signature[0] = 0;
    signature[1] = 0;
    ask("signature.none", 0, signature, 3);
    signature[0] = 0x00020001u;
    ask("signature.two", signature[0], signature, 3);
    signature[0] = 0x00060000u;
    ask("signature.asia", signature[0], signature, 3);
    signature[0] = 0x80000001u;
    ask("signature.symbol", signature[0], signature, 3);
    for (i = 0; i < sizeof locales / sizeof locales[0]; i++) {
        ask("locale", locales[i], (DWORD *)locales[i], 0x1000);
    }
    scan();
    for (i = 0; i < sizeof flags / sizeof flags[0]; i++) {
        ask("flags", flags[i], (DWORD *)0x80, flags[i]);
    }
    ExitProcess(42);
}
