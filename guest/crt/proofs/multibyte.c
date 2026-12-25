/*
 * guest/crt/msvcrt/multibyte.c の証明 (CBMC)。Windows の結果と同じことは guest/crtmbs.golden が見る。ここでは、任意の短い
 * 文字列と大きさで、変換が大きさより先へ書かないことと、数えた長さが文字列の長さであることを示す。
 */
#define SAKE_PROOF 1
#include "../msvcrt/internal.h"

DWORD nondet_dword(void);
size_t nondet_size(void);

static int reports;
static int error;

void invalid_parameter(void) {
    reports++;
}

void set_errno(int value) {
    error = value;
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

#include "../msvcrt/multibyte.c"

#define ROOM 4

/* 範囲: msvcrt の C (CBMC)。3 字までの任意の文字列を、任意の大きさ (4 まで) へ変える。 */
/* cbmc::proof unwind(5) */
void msvcrt_multibyte_room(void) {
    char bytes[ROOM];
    WCHAR units[ROOM];
    WCHAR wide[ROOM];
    char narrow[ROOM];
    size_t size = nondet_size();
    size_t at;
    size_t got;
    __CPROVER_assume(size <= ROOM);
    for (at = 0; at < ROOM; at++) {
        bytes[at] = (char)nondet_dword();
        units[at] = (WCHAR)nondet_dword();
        wide[at] = '~';
        narrow[at] = '~';
    }
    bytes[ROOM - 1] = 0;
    units[ROOM - 1] = 0;
    got = mbstowcs(wide, bytes, size);
    __CPROVER_assert(got <= size && got < ROOM, "書いた長さは大きさまで");
    __CPROVER_assert(mbstowcs(NULL, bytes, size) == strlen(bytes), "数えるだけなら全部の長さ");
    for (at = size; at < ROOM; at++) {
        __CPROVER_assert(wide[at] == '~', "大きさより先は変えない");
    }
    got = wcstombs(narrow, units, size);
    __CPROVER_assert(got == (size_t)-1 || got <= size, "書いた長さは大きさまで");
    __CPROVER_assert((got == (size_t)-1) == (error == EILSEQ), "失敗はバイトにできない単位だけ");
    for (at = size; at < ROOM; at++) {
        __CPROVER_assert(narrow[at] == '~', "大きさより先は変えない");
    }
    __CPROVER_assert(wcstombs(NULL, units, 0) == wcslen(units), "数えるだけなら値を見ない");
    __CPROVER_assert(reports == 0, "引数の誤りは無い");
}
