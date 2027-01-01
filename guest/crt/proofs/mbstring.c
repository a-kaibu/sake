/*
 * guest/crt/msvcrt/mbstring.c と mbstring2.c の証明 (CBMC)。Windows の結果と同じことは guest/crtmbstr.golden が見る。ここでは、
 * 任意の短い文字列と任意の先行バイトで、数と位置が文字列の中に収まり、写しが大きさより先へ書かないことを示す。
 */
#define SAKE_PROOF 1
#include "../msvcrt/internal.h"

DWORD nondet_dword(void);
size_t nondet_size(void);

static int reports;
static unsigned char lead[256];
static ThreadData data;

void invalid_parameter(void) {
    reports++;
}

ThreadData *thread_data(void) {
    return &data;
}

int _ismbblead(unsigned int c) {
    return lead[c & 0xFFu];
}

int _getmbcp(void) {
    return 932;
}

size_t strlen(const char *s) {
    size_t n = 0;
    while (s[n] != 0) {
        n++;
    }
    return n;
}

void *memcpy(void *to, const void *from, size_t n) {
    size_t at;
    for (at = 0; at < n; at++) {
        ((char *)to)[at] = ((const char *)from)[at];
    }
    return to;
}

void *memset(void *to, int value, size_t n) {
    size_t at;
    for (at = 0; at < n; at++) {
        ((char *)to)[at] = (char)value;
    }
    return to;
}

#include "../msvcrt/mbstring.c"
#include "../msvcrt/mbstring2.c"

#define ROOM 4

static void any_string(mbchar *s) {
    size_t at;
    for (at = 0; at < ROOM; at++) {
        s[at] = (mbchar)nondet_dword();
        /* 先行バイトは 0 ではない。 */
        lead[s[at]] = s[at] != 0 && (nondet_dword() & 1u);
    }
    s[ROOM - 1] = 0;
}

/* 範囲: msvcrt の C (CBMC)。3 バイトまでの任意の文字列の、数と位置。 */
/* cbmc::proof unwind(8) */
void msvcrt_mbs_positions(void) {
    mbchar s[ROOM];
    size_t length;
    size_t at = nondet_size();
    const mbchar *back;
    any_string(s);
    length = strlen((const char *)s);
    __CPROVER_assert(_mbslen(s) <= length, "文字の数はバイト数まで");
    __CPROVER_assert(_mbsnbcnt(s, nondet_size()) <= length, "バイト数は文字列の中");
    __CPROVER_assume(at >= 1 && at <= length);
    back = _mbsdec(s, s + at);
    __CPROVER_assert((size_t)back + 1 == (size_t)s + at || (size_t)back + 2 == (size_t)s + at, "前の文字は一つか二つ手前");
    __CPROVER_assert(reports == 0, "知らせない");
}

/* 範囲: msvcrt の C (CBMC)。任意の大きさ (4 まで) の写しは、大きさより先を変えない。 */
/* cbmc::proof unwind(8) */
void msvcrt_mbs_copy_room(void) {
    mbchar s[ROOM];
    mbchar to[ROOM + 1];
    size_t size = nondet_size();
    size_t at;
    any_string(s);
    __CPROVER_assume(size <= ROOM);
    for (at = 0; at <= ROOM; at++) {
        to[at] = '~';
    }
    _mbsnbcpy(to, s, size);
    for (at = size; at <= ROOM; at++) {
        __CPROVER_assert(to[at] == '~', "大きさより先は変えない");
    }
    __CPROVER_assert(_mbsnbcmp(to, s, _mbsnbcnt(s, _mbsnccnt(s, size))) == 0, "写した文字は同じ");
}
