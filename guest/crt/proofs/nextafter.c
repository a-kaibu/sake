/*
 * guest/crt/msvcrt/nextafter.c の証明 (CBMC)。Windows の結果と同じことは guest/crtnext.golden が見る。ここでは、任意の二つの
 * NaN でない数で、等しくなければ答えが x の隣の数で、y の側に在ることを示す。
 */
#define SAKE_PROOF 1
#include "../msvcrt/internal.h"

DWORD nondet_dword(void);

static int error;

void set_errno(int value) {
    error = value;
}

void *memcpy(void *to, const void *from, size_t n) {
    size_t at;
    for (at = 0; at < n; at++) {
        ((char *)to)[at] = ((const char *)from)[at];
    }
    return to;
}

#include "../msvcrt/nextafter.c"

/* 数の順の番号 (+0 と -0 は同じ 0)。 */
static long long ordinal(unsigned long long bits) {
    long long size = (long long)(bits & ~DOUBLE_SIGN);
    return (bits & DOUBLE_SIGN) != 0 ? -size : size;
}

static unsigned long long any_bits(void) {
    return ((unsigned long long)nondet_dword() << 32) | nondet_dword();
}

/* 範囲: msvcrt の C (CBMC)。任意の二つの数。 */
/* cbmc::proof unwind(9) */
void msvcrt_nextafter_adjacent(void) {
    unsigned long long from = any_bits();
    unsigned long long to = any_bits();
    unsigned long long got;
    double x;
    double y;
    double answer;
    __CPROVER_assume(!not_number(from) && !not_number(to));
    memcpy(&x, &from, sizeof(x));
    memcpy(&y, &to, sizeof(y));
    answer = _nextafter(x, y);
    memcpy(&got, &answer, sizeof(got));
    __CPROVER_assert(!not_number(got), "数の隣は数");
    if (ordinal(from) == ordinal(to)) {
        __CPROVER_assert(got == from, "等しければ x");
    } else {
        __CPROVER_assert(ordinal(got) - ordinal(from) == (ordinal(from) < ordinal(to) ? 1 : -1), "y の側の隣");
    }
    __CPROVER_assert((error == ERANGE) == ((got & ~DOUBLE_SIGN) == DOUBLE_INFINITE && from != got), "無限大へ出た時だけ");
}
