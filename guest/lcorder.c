/*
 * CompareStringA・CompareStringW と LCMapStringA(LCMAP_SORTKEY) に、利用者の既定でない地域を渡したときの
 * 答えを問うゲスト。地域ごとに、決めた文字列の組の順 (CSTR_* の数字) と最後のエラー、ASCII の文字列の
 * 並べ方のキーを書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT int WINAPI LCMapStringA(DWORD locale, DWORD flags, LPCSTR source, int source_length, char *target, int target_length);
IMPORT int WINAPI CompareStringA(DWORD locale, DWORD flags, LPCSTR a, int a_length, LPCSTR b, int b_length);
IMPORT int WINAPI CompareStringW(DWORD locale, DWORD flags, const WCHAR *a, int a_length, const WCHAR *b, int b_length);

#define LCMAP_SORTKEY 0x00000400u
#define NORM_IGNORECASE 0x00000001u

static const DWORD locales[] = {
    0x0400, 0x0800, 0x0000, 0x0C00, 0x1000, 0x007F, 0x0009, 0x0409, 0x0809, 0x0011, 0x0411, 0x0407, 0x10407,
    0x040C, 0x0410, 0x0C0A, 0x0413, 0x0416, 0x0816, 0x0419, 0x0804, 0x0404, 0x0C04, 0x041E, 0x0401, 0x040D,
    0x0408, 0x041D, 0x040B, 0x0415, 0x041F, 0x0424, 0x0418, 0x0422, 0x0421, 0x040F, 0x0436, 0x30404, 0x10411,
    0x20804, 0x1007F, 0x7777, 0xFFFF,
};

static const char *const pairs[][2] = {
    {"a", "A"}, {"a", "b"}, {"B", "a"}, {"coop", "co-op"}, {"co-op", "cop"}, {"a b", "ab"}, {"a_b", "ab"},
    {"ch", "cz"}, {"ch", "h"}, {"ll", "lm"}, {"aa", "z"}, {"i", "I"}, {"v", "w"}, {"y", "ue"}, {"z", "s"},
    {"dz", "e"}, {"ny", "nz"}, {"a1", "a10"}, {"10", "9"}, {"abc", "abc"}, {"1", "a"}, {"'ab", "ab"},
};

/* 日本語の地域で重みを測った仮名と記号の組。 */
static const WCHAR foreign[][2][3] = {
    {{0x3057}, {0x305f}}, {{0x30d5}, {0x30eb}}, {{0x3089}, {0x308c}}, {{0x30c0}, {0x306b}}, {{0x3001}, {0x300d}},
    {{0x3057}, {'z'}}, {{0x30d5, 0x30a9}, {0x30d5, 0x30eb}}, {{0x305f}, {0x3057}},
};

static void digit(int value);

static void others(DWORD locale, DWORD flags) {
    DWORD i;
    SetLastError(0);
    for (i = 0; i < sizeof foreign / sizeof foreign[0]; i++) {
        digit(CompareStringW(locale, flags, foreign[i][0], -1, foreign[i][1], -1));
    }
    put(" ");
    put_hex(GetLastError());
}

static const char probe[] = "Ab cd-ch_ll.aa'ij 10!zs";

static void digit(int value) {
    char text[2];
    text[0] = (char)('0' + value);
    text[1] = 0;
    put(text);
}

static void widen(const char *from, WCHAR *to) {
    while ((*to++ = (WCHAR)(unsigned char)*from++) != 0) {
    }
}

static void orders(DWORD locale, DWORD flags, int wide) {
    DWORD i;
    WCHAR first[16], second[16];
    SetLastError(0);
    for (i = 0; i < sizeof pairs / sizeof pairs[0]; i++) {
        if (wide) {
            widen(pairs[i][0], first);
            widen(pairs[i][1], second);
            digit(CompareStringW(locale, flags, first, -1, second, -1));
        } else {
            digit(CompareStringA(locale, flags, pairs[i][0], -1, pairs[i][1], -1));
        }
    }
    put(" ");
    put_hex(GetLastError());
}

static void key(DWORD locale, DWORD flags) {
    unsigned char bytes[256];
    int i, n;
    SetLastError(0);
    n = LCMapStringA(locale, LCMAP_SORTKEY | flags, probe, -1, (char *)bytes, sizeof bytes);
    put_hex((DWORD)n);
    put(" ");
    put_hex(GetLastError());
    put(" [");
    for (i = 0; i < n; i++) {
        static const char digits[] = "0123456789abcdef";
        char pair[3];
        pair[0] = digits[bytes[i] >> 4];
        pair[1] = digits[bytes[i] & 15];
        pair[2] = 0;
        put(pair);
    }
    put("]");
}

static const DWORD japanese[] = {0x0400, 0x0411, 0x0409, 0x007F};

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("lcorder: start\r\n");
    for (i = 0; i < sizeof locales / sizeof locales[0]; i++) {
        put("lcid ");
        put_hex(locales[i]);
        put("\r\n  a ");
        orders(locales[i], 0, 0);
        put(" nocase ");
        orders(locales[i], NORM_IGNORECASE, 0);
        put("\r\n  w ");
        orders(locales[i], 0, 1);
        put(" nocase ");
        orders(locales[i], NORM_IGNORECASE, 1);
        put("\r\n  key ");
        key(locales[i], 0);
        put("\r\n  keynocase ");
        key(locales[i], NORM_IGNORECASE);
        put("\r\n");
    }
    for (i = 0; i < sizeof japanese / sizeof japanese[0]; i++) {
        put("foreign ");
        put_hex(japanese[i]);
        put(" ");
        others(japanese[i], 0);
        put(" nocase ");
        others(japanese[i], NORM_IGNORECASE);
        put("\r\n");
    }
    put("lcorder: end\r\n");
    ExitProcess(42);
}
