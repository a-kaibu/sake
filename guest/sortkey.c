/*
 * 並べ方の重みを問うゲスト。LCMapStringA の LCMAP_SORTKEY で、ASCII の一文字ずつ (0x01 から 0x7F) の並べ方の
 * キーと、組み合わせた文字列 (ハイフン・アポストロフィ・空白・大文字と小文字・数字) のキーを、大文字と小文字を
 * 区別するときと区別しない (NORM_IGNORECASE) ときで書く。CompareStringA・lstrcmpA・lstrcmpiA は同じキーの
 * 順に並べる。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT int WINAPI LCMapStringA(DWORD locale, DWORD flags, LPCSTR source, int source_length, char *target, int target_length);
IMPORT int WINAPI CompareStringA(DWORD locale, DWORD flags, LPCSTR a, int a_length, LPCSTR b, int b_length);

#define LOCALE_USER_DEFAULT 0x0400u
#define LCMAP_SORTKEY 0x00000400u
#define NORM_IGNORECASE 0x00000001u

static const char *const texts[] = {
    "a", "A", "ab", "aB", "Ab", "AB", "a-b", "-ab", "ab-", "a--b", "a'b", "'ab", "a b", " ab",
    "co-op", "coop", "co op", "a1", "1a", "10", "9", "a.b", "a_b", "file.dat", "FILE.DAT", "abc", "abd",
};

static void key(const char *text, int count, DWORD flags) {
    unsigned char out_key[128];
    int i, n;
    n = LCMapStringA(LOCALE_USER_DEFAULT, LCMAP_SORTKEY | flags, text, count, (char *)out_key, sizeof out_key);
    put_hex((DWORD)n);
    put(" [");
    for (i = 0; i < n; i++) {
        static const char digits[] = "0123456789abcdef";
        char pair[3];
        pair[0] = digits[out_key[i] >> 4];
        pair[1] = digits[out_key[i] & 15];
        pair[2] = 0;
        put(pair);
    }
    put("]");
}

void entry(void) {
    char one[2];
    DWORD c, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sortkey: start\r\n");
    for (c = 1; c < 0x80; c++) {
        one[0] = (char)c;
        one[1] = 0;
        put("char.");
        put_hex(c);
        put(" case=");
        key(one, 1, 0);
        put(" nocase=");
        key(one, 1, NORM_IGNORECASE);
        put("\r\n");
    }
    for (i = 0; i < sizeof texts / sizeof texts[0]; i++) {
        put("text.[");
        put(texts[i]);
        put("] case=");
        key(texts[i], -1, 0);
        put(" nocase=");
        key(texts[i], -1, NORM_IGNORECASE);
        put("\r\n");
    }
    put("sortkey: end\r\n");
    ExitProcess(42);
}
