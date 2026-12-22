/*
 * 932 の一つだけのバイト (後ろの無い 2 バイトの文字の前半・片仮名・割り当ての無いバイト) の並べ方の縦断シナリオ (kernel32 の
 * CompareStringA・LCMapStringA、日本語版の Windows で測る)。体験版 206195984562 (WinRAR の自己解凍書庫) は、書庫の中の名前を一文字
 * 目のバイトだけで CompareStringA (NORM_IGNORECASE | SORT_STRINGSORT) に渡す。
 *
 * 0x80 から 0xFF の全てのバイトについて、並べ方のキーと、見本の文字との答え (1 が前、2 が同じ、3 が後) を書く。
 */
#include "out.h"

IMPORT int WINAPI CompareStringA(DWORD locale, DWORD flags, LPCSTR a, int a_length, LPCSTR b, int b_length);
IMPORT int WINAPI LCMapStringA(DWORD locale, DWORD flags, LPCSTR text, int length, LPVOID out, int size);

#define LOCALE_USER_DEFAULT 0x0400u
#define NORM_IGNORECASE 0x00000001u
#define SORT_STRINGSORT 0x00001000u
#define LCMAP_SORTKEY 0x00000400u
#define MARK 1234u

static const char *const samples[] = {
    "", "\001", "-", "'", " ", "*", "\\", "0", "9", "a", "Z", "\201\105", "\202\240", "\203\101", "\203\223", "\210\237", "\352\244", "\261",
};
#define SAMPLES ((int)(sizeof samples / sizeof samples[0]))

static void byte(DWORD number) {
    static const DWORD FLAGS[3] = {0, NORM_IGNORECASE | SORT_STRINGSORT, SORT_STRINGSORT};
    unsigned char key[64];
    char text[2];
    int length;
    int i;
    int k;
    text[0] = (char)number;
    text[1] = 0;
    put("byte ");
    put_hex(number);
    for (k = 0; k < 3; k++) {
        put(" order=");
        for (i = 0; i < SAMPLES; i++) {
            char digit[2];
            digit[0] = (char)('0' + CompareStringA(LOCALE_USER_DEFAULT, FLAGS[k], text, 1, samples[i], -1));
            digit[1] = 0;
            put(digit);
        }
    }
    SetLastError(MARK);
    length = LCMapStringA(LOCALE_USER_DEFAULT, LCMAP_SORTKEY, text, 1, key, sizeof key);
    put(" error=");
    put_hex(GetLastError());
    put(" key=");
    for (i = 0; i < length; i++) {
        put(" ");
        put_hex(key[i]);
    }
    put("\r\n");
}

/* 前半だけのバイトが、文字の後ろに続くときと、前半のバイトどうしの順。 */
static void pairs(void) {
    static const char *const texts[] = {"a\202", "a", "a*", "\202", "\203", "\352", "\202\240\202", "\202\240", "\202\240a"};
    int i;
    int k;
    for (i = 0; i < 9; i++) {
        put("pair.");
        put_hex((DWORD)i);
        put(" order=");
        for (k = 0; k < 9; k++) {
            char digit[2];
            digit[0] = (char)('0' + CompareStringA(LOCALE_USER_DEFAULT, NORM_IGNORECASE | SORT_STRINGSORT, texts[i], -1, texts[k], -1));
            digit[1] = 0;
            put(digit);
        }
        put("\r\n");
    }
}

void entry(void) {
    DWORD number;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("lonebyte: start\r\n");
    for (number = 0x80; number < 0x100; number++) {
        byte(number);
    }
    pairs();
    put("lonebyte: end\r\n");
    ExitProcess(42);
}
