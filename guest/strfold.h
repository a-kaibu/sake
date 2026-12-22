/*
 * StrStrIW が同じとみなす字を、全ての単位について測る道具 (Windows 実機だけで走らせる)。単位の範囲を `FOLD_FROM` から
 * `FOLD_TO` の前までに分ける (一つの範囲で 30 秒ほど)。
 *
 * `class`: U+0001 から U+FFFF を並べた列から各単位を探し、初めの場所の単位 (同じとみなす字のうち最も小さいもの) が自分で
 * ないものを書く。`<初め>-<終わり> =<値>` は全て同じ値、`<初め>-<終わり> +<値>` は初めの値から 1 ずつ増える値。
 */
#include "out.h"

IMPORT unsigned short *WINAPI StrStrIW(const unsigned short *text, const unsigned short *wanted);

typedef unsigned short U;

static U all[65536];
static U class_of[65536];

static void hex4(DWORD value) {
    char digits[5];
    int i;
    for (i = 0; i < 4; i++) {
        DWORD nibble = (value >> (12 - 4 * i)) & 0xFu;
        digits[i] = (char)(nibble < 10 ? '0' + nibble : 'a' + (nibble - 10));
    }
    digits[4] = 0;
    put(digits);
}

void entry(void) {
    DWORD i;
    U needle[2];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 1; i < 65536u; i++) {
        all[i - 1u] = (U)i;
    }
    needle[1] = 0;
    for (i = FOLD_FROM; i < FOLD_TO; i++) {
        U *place;
        needle[0] = (U)i;
        place = StrStrIW(all, needle);
        class_of[i] = place == NULL ? 0 : *place;
    }
    put("class\r\n");
    for (i = FOLD_FROM; i < FOLD_TO;) {
        DWORD end = i;
        BOOL rising = FALSE;
        if (class_of[i] == i) {
            i++;
            continue;
        }
        while (end + 1u < FOLD_TO && class_of[end + 1u] == class_of[i] && class_of[end + 1u] != end + 1u) {
            end++;
        }
        if (end == i) {
            while (end + 1u < FOLD_TO && class_of[end + 1u] == class_of[i] + (end + 1u - i) && class_of[end + 1u] != end + 1u) {
                end++;
            }
            rising = end != i;
        }
        hex4(i);
        put("-");
        hex4(end);
        put(rising ? " +" : " =");
        hex4(class_of[i]);
        put("\r\n");
        i = end + 1u;
    }
    ExitProcess(42);
}
