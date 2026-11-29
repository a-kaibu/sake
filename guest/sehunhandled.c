/*
 * 処理されない構造化例外の縦断シナリオ (guest/seh.h): 積んだハンドラが ExceptionContinueSearch を返し、
 * 未処理の例外の関数 (SetUnhandledExceptionFilter) が EXCEPTION_EXECUTE_HANDLER を返すと、プロセスは
 * 例外の番号 (STATUS_ACCESS_VIOLATION) で終わる。ハンドラと関数が呼ばれる順と、その時のフラグを書く
 * (終わる前に、スレッドの一番外の __except が巻き戻しでハンドラをもう一度呼ぶか)。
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

static long WINAPI on_filter(Pointers *pointers) {
    order++;
    line("filter.order", order);
    line("filter.code", pointers->record->code);
    line("filter.flags", pointers->record->flags);
    return EXCEPTION_EXECUTE_HANDLER;
}

static __attribute__((noinline)) void do_write(void) {
    __asm__ volatile("movl $7, 0x20" : : : "memory");
    line("after.write", 1);
}

void entry(void) {
    Registration frame;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetUnhandledExceptionFilter(on_filter);
    attempt(&frame, on_search, do_write);
    line("after.attempt", 1);
    ExitProcess(42);
}
