/*
 * guest/crt/msvcrt/mbwide.c と mbwidth.c の証明 (CBMC)。Windows の結果と同じことは guest/crtmbchar.golden が見る。ここでは、932 の
 * 変換が行きと帰りで元に戻ることを、任意の値で示す。
 */
#define SAKE_PROOF 1
#include "../msvcrt/internal.h"

unsigned int nondet_unsigned(void);

static int mb_page = 932;

int _getmbcp(void) {
    return 932;
}

int _ismbblead(unsigned int c) {
    c &= 0xFFu;
    return (c >= 0x81 && c <= 0x9F) || (c >= 0xE0 && c <= 0xFC);
}

int _ismbbtrail(unsigned int c) {
    c &= 0xFFu;
    return c >= 0x40 && c <= 0xFC && c != 0x7F;
}

#include "../msvcrt/mbwide.c"
#include "../msvcrt/mbwidth.c"

/* 範囲: msvcrt の C (CBMC)。JIS の任意の区点は、シフト JIS にして戻すと元になる。 */
/* cbmc::proof unwind(2) */
void msvcrt_mbc_jis_round_trip(void) {
    unsigned int row = nondet_unsigned();
    unsigned int cell = nondet_unsigned();
    __CPROVER_assume(row >= 0x21 && row <= 0x7E && cell >= 0x21 && cell <= 0x7E);
    __CPROVER_assert(_mbcjmstojis(_mbcjistojms(row << 8 | cell)) == (row << 8 | cell), "元の区点に戻る");
}

/* 範囲: msvcrt の C (CBMC)。任意の値で、ひらがなにできる片仮名は戻る。 */
/* cbmc::proof unwind(2) */
void msvcrt_mbc_kana_round_trip(void) {
    unsigned int c = nondet_unsigned();
    unsigned int hira = _mbctohira(c);
    __CPROVER_assert(hira == c || _mbctokata(hira) == c, "片仮名に戻る");
}

/* 範囲: msvcrt の C (CBMC)。ASCII の字と半角カタカナは、全角にして戻すと元になる。 */
/* cbmc::proof unwind(96) */
void msvcrt_mbc_width_round_trip(void) {
    unsigned int c = nondet_unsigned();
    __CPROVER_assume((c >= 0x20 && c <= 0x7E) || (c >= 0xA1 && c <= 0xDF));
    __CPROVER_assert(_mbctombb(_mbbtombc(c)) == c, "半角に戻る");
}
