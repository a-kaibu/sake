/*
 * guest/crt/msvcrt/control.c の、制御語と float.h の番号の対応の証明 (CBMC)。ビルドする DLL と同じ表と関数を取り込む。CBMC は
 * Windows の宣言の印を読まない。
 */
#define __declspec(mark)
#define __stdcall
#define __cdecl
#include "../msvcrt/control.c"

unsigned int nondet_word(void);

#define PRECISION 0x0300u
#define PRECISION_NAMES 0x00030000u
#define X87_NAMES 0x000F031Fu
#define SSE_CONTROLLED 0xFFC0u

/* 番号に直した x87 の制御語は、同じ制御語に戻る (決めの無い精度の 01 だけは 64 ビットの 11 になる)。逆も同じ (24 ビットに
 * なる番号の精度の 11 だけが違う)。 */
/* cbmc::proof unwind(14) */
void control_x87_names(void) {
    unsigned int word = nondet_word() & X87_CONTROLLED;
    unsigned int names = nondet_word() & X87_NAMES;
    unsigned int same = (word & PRECISION) == 0x0100u ? word | PRECISION : word;
    unsigned int kept = (names & PRECISION_NAMES) == PRECISION_NAMES ? names & ~0x00010000u : names;
    __CPROVER_assert(bits_of(x87_fields, COUNT(x87_fields), names_of(x87_fields, COUNT(x87_fields), word)) == same, "制御語は番号を通って戻る");
    __CPROVER_assert(names_of(x87_fields, COUNT(x87_fields), bits_of(x87_fields, COUNT(x87_fields), names)) == kept, "番号は制御語を通って戻る");
}

/* 番号に直した MXCSR の制御の欄は同じ欄に戻り、逆も同じ。 */
/* cbmc::proof unwind(14) */
void control_sse_names(void) {
    unsigned int word = nondet_word() & SSE_CONTROLLED;
    unsigned int names = nondet_word() & SSE_NAMES;
    __CPROVER_assert(bits_of(sse_fields, COUNT(sse_fields), names_of(sse_fields, COUNT(sse_fields), word)) == word, "制御語は番号を通って戻る");
    __CPROVER_assert(names_of(sse_fields, COUNT(sse_fields), bits_of(sse_fields, COUNT(sse_fields), names)) == names, "番号は制御語を通って戻る");
}
