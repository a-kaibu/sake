/*
 * 続けられない例外を続けようとする縦断シナリオ (guest/sehseen.h): EXCEPTION_NONCONTINUABLE を付けて
 * 上げた例外にハンドラが ExceptionContinueExecution を返すと、配送は STATUS_NONCONTINUABLE_EXCEPTION
 * (続けられない、元の例外を指す) を上げ、同じハンドラに届く。ハンドラは RtlUnwind で抜け出す。
 */
#include "sehseen.h"

static void raise_noncontinuable(void) {
    RaiseException(0xE0000004u, EXCEPTION_NONCONTINUABLE, 0, NULL);
    line("noncontinuable.returned", 1);
}

void entry(void) {
    Registration frame;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    answer = CONTINUE_EXECUTION;
    show_refused("noncontinuable", attempt(&frame, on_refused, raise_noncontinuable));
    ExitProcess(42);
}
