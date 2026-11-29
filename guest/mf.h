/*
 * 待つ x87 の例外 (#MF) の縦断シナリオの共通部分。ゲストごとに MF_FLAGS (状態語の例外のフラグと SF) を
 * 決めて読み込む:
 *
 * - 隠していない 0 での割り算 (1 を 0 で割る FDIV) は、その命令では止まらず、例外を待たせる (状態語の ES と B)。
 *   待たない命令 (FNSTSW・FNCLEX) も止まらない。
 * - FLDENV で MF_FLAGS の例外を全て隠さずに立て、待つ命令 (FWAIT) を始めると #MF になり、Windows は
 *   それを STATUS_FLOAT_* の例外にする。例外ハンドラが無いので、プロセスはその番号で終わる。
 *   立てた例外のうちどれの番号になるか (順位) を、ゲストごとに確かめる。
 */
#include "out.h"

int _fltused = 0;

/* FNSTENV・FLDENV の像 (32 ビットの形、28 バイト)。 */
typedef struct {
    DWORD control;
    DWORD status;
    DWORD tags;
    DWORD rest[4];
} Env;

static unsigned short status_word(void) {
    unsigned short status;
    __asm__ volatile("fnstsw %0" : "=m"(status));
    return status;
}

void entry(void) {
    Env env;
    unsigned short control = 0x037B; /* 0 での割り算だけを隠さない */
    float zero = 0.0f;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    __asm__ volatile("fninit\n\tfldcw %0\n\tfld1\n\tfdivs %1" : : "m"(control), "m"(zero));
    line("divide.status", status_word());
    __asm__ volatile("fnclex");
    line("cleared.status", status_word());
    __asm__ volatile("fninit\n\tfnstenv %0" : "=m"(env));
    env.control = (env.control & ~0x3Fu) | 0x40u;
    env.status = MF_FLAGS;
    __asm__ volatile("fldenv %0" : : "m"(env));
    line("pending.status", status_word());
    __asm__ volatile("fwait");
    line("after.wait", 1);
    ExitProcess(42);
}
