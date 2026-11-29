/*
 * ハンドラが不正な答えを返す縦断シナリオ (guest/sehseen.h): ExceptionContinueExecution・
 * ExceptionContinueSearch・ExceptionNestedException の他の値を返すと、配送は
 * STATUS_INVALID_DISPOSITION (続けられない、元の例外を指す) を上げ、同じハンドラに届く。
 */
#include "sehseen.h"

static void raise_plain(void) {
    RaiseException(0xE0000007u, 0, 0, NULL);
    line("disposition.returned", 1);
}

void entry(void) {
    Registration frame;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    answer = 7;
    show_refused("disposition", attempt(&frame, on_refused, raise_plain));
    ExitProcess(42);
}
