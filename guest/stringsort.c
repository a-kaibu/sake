/*
 * 記号を文字と同じに並べる SORT_STRINGSORT の縦断シナリオ (kernel32 の CompareStringA・LCMapStringA)。体験版 206195984562
 * (WinRAR の自己解凍書庫) は、使用許諾の欄の HTML の札を SORT_STRINGSORT | NORM_IGNORECASE の CompareStringA で比べる。
 *
 * - プロセスで最初の CompareStringA とその後の最後のエラー。
 * - ASCII の一文字ずつ (0x01 から 0x7F) の並べ方のキーのうち、SORT_STRINGSORT で変わるものと、その数。
 * - 組み合わせた文字列のキーと、全ての組を比べた答え (1 が前、2 が同じ、3 が後)。
 */
#include "out.h"

IMPORT int WINAPI LCMapStringA(DWORD locale, DWORD flags, LPCSTR source, int source_length, char *target, int target_length);
IMPORT int WINAPI CompareStringA(DWORD locale, DWORD flags, LPCSTR a, int a_length, LPCSTR b, int b_length);

#define LOCALE_USER_DEFAULT 0x0400u
#define LCMAP_SORTKEY 0x00000400u
#define NORM_IGNORECASE 0x00000001u
#define SORT_STRINGSORT 0x00001000u
#define MARK 1234u

/* 最後の三つは、一文字ずつの重みを guest/sortkeyja.c で測った漢字・かな・全角の記号の間にハイフンを置いたもの。 */
static const char *const texts[] = {
    "", "a", "A", "ab", "AB", "a-b", "A-B", "-ab", "ab-", "a--b", "a'b", "'ab", "a b", "a-", "-", "'", "--", "<ul><l", "<html>",
    "<HTML>", "<!-- x", "a.b", "a_b", "co-op", "coop", "a\001b", "a1", "\221I-\221\360", "\202\242-\202\314", "\201u-\201v",
};
#define TEXTS ((int)(sizeof texts / sizeof texts[0]))

static int key(const char *text, int count, DWORD flags, unsigned char *target) {
    return LCMapStringA(LOCALE_USER_DEFAULT, LCMAP_SORTKEY | flags, text, count, (char *)target, 128);
}

static void put_key(const unsigned char *bytes, int count) {
    static const char digits[] = "0123456789abcdef";
    int i;
    put_hex((DWORD)count);
    put(" [");
    for (i = 0; i < count; i++) {
        char pair[3];
        pair[0] = digits[bytes[i] >> 4];
        pair[1] = digits[bytes[i] & 15];
        pair[2] = 0;
        put(pair);
    }
    put("]");
}

static void compare(const char *name, DWORD flags, const char *a, int a_length, const char *b, int b_length) {
    int answer;
    DWORD error;
    SetLastError(MARK);
    answer = CompareStringA(LOCALE_USER_DEFAULT, flags, a, a_length, b, b_length);
    error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)answer);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void characters(DWORD flags) {
    unsigned char plain[128];
    unsigned char string[128];
    DWORD changed = 0;
    int c;
    for (c = 1; c < 0x80; c++) {
        char one = (char)c;
        int i;
        int a = key(&one, 1, flags, plain);
        int b = key(&one, 1, flags | SORT_STRINGSORT, string);
        int same = a == b;
        for (i = 0; i < a && same; i++) {
            same = plain[i] == string[i];
        }
        if (!same) {
            changed++;
            put("char.");
            put_hex((DWORD)c);
            put(" plain=");
            put_key(plain, a);
            put(" string=");
            put_key(string, b);
            put("\r\n");
        }
    }
    put("changed=");
    put_hex(changed);
    put("\r\n");
}

static void all(DWORD flags) {
    int i;
    int k;
    put("flags=");
    put_hex(flags);
    put("\r\n");
    for (i = 0; i < TEXTS; i++) {
        unsigned char bytes[128];
        put("text.");
        put_hex((DWORD)i);
        put(" key=");
        put_key(bytes, key(texts[i], -1, flags, bytes));
        put(" order=");
        for (k = 0; k < TEXTS; k++) {
            char digit[2];
            digit[0] = (char)('0' + CompareStringA(LOCALE_USER_DEFAULT, flags, texts[i], -1, texts[k], -1));
            digit[1] = 0;
            put(digit);
        }
        put("\r\n");
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("stringsort: start\r\n");
    compare("first", SORT_STRINGSORT | NORM_IGNORECASE, "<ul><li>", 6, "<html>", 6);
    compare("second", SORT_STRINGSORT | NORM_IGNORECASE, "<HTML><body>", 6, "<html>", 6);
    compare("same", SORT_STRINGSORT, "a-b", 3, "a-b", 3);
    compare("word", 0, "a-b", 3, "ab", 2);
    compare("string", SORT_STRINGSORT, "a-b", 3, "ab", 2);
    characters(0);
    characters(NORM_IGNORECASE);
    all(SORT_STRINGSORT);
    all(SORT_STRINGSORT | NORM_IGNORECASE);
    put("stringsort: end\r\n");
    ExitProcess(42);
}
