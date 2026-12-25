/*
 * guest/crt/msvcrt/collate.c の証明 (CBMC)。Windows の結果と同じことは guest/crtcoll.golden が見る。ここでは、任意の短い文字列と
 * 大きさで、変形が大きさより先へ書かないことと、照合が -1・0・1 で左右を入れ替えると逆になることを示す。
 */
#define SAKE_PROOF 1
#include "../msvcrt/internal.h"

DWORD nondet_dword(void);
size_t nondet_size(void);

static int reports;

void invalid_parameter(void) {
    reports++;
}

void c_locale_only(const char *function, const void *locale) {
    (void)function;
    (void)locale;
}

size_t strlen(const char *s) {
    size_t n = 0;
    while (s[n] != 0) {
        n++;
    }
    return n;
}

size_t wcslen(const WCHAR *s) {
    size_t n = 0;
    while (s[n] != 0) {
        n++;
    }
    return n;
}

#include "../msvcrt/collate.c"

#define ROOM 4

/* 範囲: msvcrt の C (CBMC)。3 字までの任意の二つの文字列と、任意の大きさ (4 まで)。 */
/* cbmc::proof unwind(5) */
void msvcrt_collate_room(void) {
    char a[ROOM];
    char b[ROOM];
    char to[ROOM];
    size_t size = nondet_size();
    size_t at;
    int order;
    __CPROVER_assume(size <= ROOM);
    for (at = 0; at < ROOM; at++) {
        a[at] = (char)nondet_dword();
        b[at] = (char)nondet_dword();
        to[at] = '~';
    }
    a[ROOM - 1] = 0;
    b[ROOM - 1] = 0;
    order = strcoll(a, b);
    __CPROVER_assert(order == -1 || order == 0 || order == 1, "順は -1・0・1");
    __CPROVER_assert(order == -strcoll(b, a), "入れ替えれば逆");
    __CPROVER_assert(strxfrm(to, a, size) == strlen(a), "返すのは元の長さ");
    for (at = size; at < ROOM; at++) {
        __CPROVER_assert(to[at] == '~', "大きさより先は変えない");
    }
    __CPROVER_assert(reports == 0, "引数の誤りは無い");
}
