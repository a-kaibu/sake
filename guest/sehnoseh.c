/*
 * IMAGE_DLLCHARACTERISTICS_NO_SEH の像の縦断シナリオ (guest/seh.h): lld-link の既定の /SAFESEH は、
 * 登録したハンドラの表が空の像に NO_SEH を立てる。Windows はその像のハンドラを全て拒む (連なりが
 * 壊れたとして、未処理の例外の関数も呼ばずに例外の番号で終わる)。
 */
#include "seh.h"

static int __cdecl on_rejected(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)frame;
    (void)dispatcher;
    line("handler.code", record->code);
    ctx->eip += 6;
    return CONTINUE_EXECUTION;
}

static long WINAPI on_filter(Pointers *pointers) {
    line("filter.code", pointers->record->code);
    line("filter.flags", pointers->record->flags);
    return EXCEPTION_EXECUTE_HANDLER;
}

/* 6 バイトの命令 (movl 0x10, %ecx) で読みのアクセス違反を起こす。 */
static __attribute__((noinline)) void do_read(void) {
    __asm__ volatile("movl 0x10, %%ecx\n\t" : : : "ecx", "memory");
}

void entry(void) {
    Registration frame;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("before", 1);
    SetUnhandledExceptionFilter(on_filter);
    attempt(&frame, on_rejected, do_read);
    line("after", 1);
    ExitProcess(42);
}
