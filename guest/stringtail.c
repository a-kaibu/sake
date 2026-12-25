/*
 * SORT_STRINGSORT の CompareStringA で、片方が先に終わり、もう片方の残りがハイフン・アポストロフィ・制御文字だけの組の縦断シナリオ
 * (kernel32)。大文字と小文字・濁点・全角と半角の違いを、残りの向きの両方で比べる。どの組も答え (1 が前、2 が同じ、3 が後) を書く。
 */
#include "out.h"

IMPORT int WINAPI CompareStringA(DWORD locale, DWORD flags, LPCSTR a, int a_length, LPCSTR b, int b_length);

#define LOCALE_USER_DEFAULT 0x0400u
#define NORM_IGNORECASE 0x00000001u
#define SORT_STRINGSORT 0x00001000u

static const char *const texts[] = {
    "a", "A", "a-", "A-", "a--", "A--", "a'", "A'", "a-'", "a'-", "A'-", "a\001", "A\001", "a\177", "A\177", "a\001-", "a- ", "A- ",
    "a ", "A ", "a-b", "A-b", "ab-", "AB", "ab", "aB-", "Ab-", "a-B", "a.", "A.", "a_", "-", "--", "-'", "'", "", "\001", "-a", "-A", "-a-",
    "-A-", "\202\267", "\202\270", "\202\267-", "\202\270-", "\202\275", "\202\275-", "\203\137", "\203\137-", "\203\137'",
    "a-\001", "A-\001", "a-b-", "A-b-", "a-B-",
};
#define TEXTS ((int)(sizeof texts / sizeof texts[0]))

static void all(DWORD flags) {
    int i;
    int k;
    put("flags=");
    put_hex(flags);
    put("\r\n");
    for (i = 0; i < TEXTS; i++) {
        put("text.");
        put_hex((DWORD)i);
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
    put("stringtail: start\r\n");
    all(SORT_STRINGSORT);
    all(SORT_STRINGSORT | NORM_IGNORECASE);
    put("stringtail: end\r\n");
    ExitProcess(42);
}
