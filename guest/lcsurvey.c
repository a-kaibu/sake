/*
 * 地域ごとに、LCMapStringW(LCMAP_SORTKEY) のキーが不変の地域か日本語の地域と同じかを書くゲスト。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT int WINAPI LCMapStringW(DWORD locale, DWORD flags, const WCHAR *from, int count, WCHAR *to, int size);

#define LCMAP_SORTKEY 0x00000400u

static DWORD fold(DWORD hash, DWORD locale, DWORD flags, const WCHAR *text, int count) {
    unsigned char bytes[64];
    int i, n;
    n = LCMapStringW(locale, LCMAP_SORTKEY | flags, text, count, (WCHAR *)bytes, sizeof bytes);
    hash = (hash ^ (DWORD)n) * 16777619u;
    for (i = 0; i < n; i++) {
        hash = (hash ^ bytes[i]) * 16777619u;
    }
    return hash;
}

static DWORD letters(DWORD locale, DWORD flags) {
    static const char *const longer[] = {"dzs", "ccs", "ddz", "ddzs", "ssz", "ngh", "tty", "nny", "lly", "DZs", "Dzs"};
    DWORD hash = 2166136261u, k;
    WCHAR text[8];
    int a, b, i, caps;
    for (a = 0x20; a < 0x7F; a++) {
        text[0] = (WCHAR)a;
        hash = fold(hash, locale, flags, text, 1);
    }
    for (caps = 0; caps < 3; caps++) {
        for (a = 0; a < 26; a++) {
            for (b = 0; b < 26; b++) {
                text[0] = (WCHAR)((caps > 0 ? 'A' : 'a') + a);
                text[1] = (WCHAR)((caps > 1 ? 'A' : 'a') + b);
                hash = fold(hash, locale, flags, text, 2);
            }
        }
    }
    for (k = 0; k < sizeof longer / sizeof longer[0]; k++) {
        for (i = 0; longer[k][i] != 0; i++) {
            text[i] = (WCHAR)longer[k][i];
        }
        hash = fold(hash, locale, flags, text, i);
    }
    return hash;
}

typedef BOOL(WINAPI *LOCALE_PROC)(char *);
IMPORT BOOL WINAPI EnumSystemLocalesA(LOCALE_PROC proc, DWORD flags);

static DWORD whole(DWORD locale) {
    DWORD hash = 2166136261u, c;
    for (c = 1; c < 0x10000; c++) {
        WCHAR one = (WCHAR)c;
        hash = fold(hash, locale, 0, &one, 1);
    }
    return hash;
}

static DWORD plain_letters, plain_whole, ja_letters, ja_whole;

static void classify(DWORD locale) {
    DWORD short_hash = letters(locale, 0), long_hash = whole(locale);
    put_hex(locale);
    if (short_hash == plain_letters) {
        put(long_hash == plain_whole ? " F\r\n" : " A\r\n");
    } else if (short_hash == ja_letters) {
        put(long_hash == ja_whole ? " J\r\n" : " a\r\n");
    } else {
        put(" X\r\n");
    }
}

static BOOL WINAPI each(char *text) {
    DWORD value = 0;
    for (; *text != 0; text++) {
        value = value * 16 + (DWORD)(*text <= '9' ? *text - '0' : (*text | 32) - 'a' + 10);
    }
    classify(value);
    return 1;
}

void entry(void) {
    DWORD i;
    static const DWORD others[] = {0x0009, 0x0007, 0x000A, 0x000C, 0x0011, 0x0012, 0x0004, 0x0019, 0x007F};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("lcsurvey: start\r\n");
    plain_letters = letters(0x007F, 0);
    plain_whole = whole(0x007F);
    ja_letters = letters(0x0411, 0);
    ja_whole = whole(0x0411);
    EnumSystemLocalesA(each, 2);
    put("alternate\r\n");
    EnumSystemLocalesA(each, 4);
    put("neutral\r\n");
    for (i = 0; i < sizeof others / sizeof others[0]; i++) {
        classify(others[i]);
    }
    put("lcsurvey: end\r\n");
    ExitProcess(42);
}
