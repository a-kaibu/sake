/*
 * 処理されない構造化例外の縦断シナリオ (guest/seh.h): 積んだハンドラが ExceptionContinueSearch を返し、
 * 未処理の例外の関数が無ければ、プロセスは例外の番号 (STATUS_ACCESS_VIOLATION) で終わる。ハンドラが
 * 呼ばれる回数とフラグを書く (終わる前に巻き戻しでもう一度呼ばれるか)。
 */
#include "seh.h"

static DWORD order;

static int __cdecl on_search(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)frame;
    (void)ctx;
    (void)dispatcher;
    order++;
    line("handler.order", order);
    line("handler.code", record->code);
    line("handler.flags", record->flags);
    return CONTINUE_SEARCH;
}

static __attribute__((noinline)) void do_read(void) {
    DWORD value;
    __asm__ volatile("movl 0x10, %0" : "=r"(value) : : "memory");
    line("after.read", value);
}

void entry(void) {
    Registration frame;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    attempt(&frame, on_search, do_read);
    line("after.attempt", 1);
    ExitProcess(42);
}
