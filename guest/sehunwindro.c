/*
 * 書けない記録で RtlUnwind を呼ぶ縦断シナリオ (guest/sehseen.h): 巻き戻しの印を立てる記録が読めるが書けない
 * 所 (実行ファイルの見出し、GetModuleHandleA(NULL)) なら、RtlUnwind は書き込みの access violation を上げる。
 * ハンドラは見た記録 (番号、フラグ、引数の数、読み書きの別、書いた所の見出しからの差) を残し、RtlUnwind で
 * 抜け出す。巻き戻しで呼ばれた回数も書く。
 */
#include "sehseen.h"

IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);

static ExceptionRecord *readonly;
static DWORD unwinding;
static DWORD unwind_flags;

static int __cdecl on_fault(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)ctx;
    (void)dispatcher;
    if ((record->flags & 6u) != 0) {
        unwinding++;
        unwind_flags = record->flags;
        return CONTINUE_SEARCH;
    }
    seen = *record;
    calls++;
    head_is_frame = head() == frame ? 1u : 0u;
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static void unwind_readonly(void) {
    Registration *frame = head();
    unwind_to(frame, readonly, 7);
    line("readonly.returned", 1);
}

void entry(void) {
    Registration frame;
    DWORD escaped;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    readonly = (ExceptionRecord *)GetModuleHandleA(NULL);
    escaped = attempt(&frame, on_fault, unwind_readonly);
    line("escaped", escaped);
    line("calls", calls);
    line("code", seen.code);
    line("flags", seen.flags);
    line("record_null", seen.record == NULL ? 1u : 0u);
    line("params", seen.params);
    line("access", seen.params > 0 ? seen.info[0] : 0xFFFFFFFFu);
    line("offset", seen.params > 1 ? seen.info[1] - (DWORD)readonly : 0xFFFFFFFFu);
    line("head_is_frame", head_is_frame);
    line("unwinding", unwinding);
    line("unwind_flags", unwind_flags);
    line("header_flags", readonly->flags);
    ExitProcess(42);
}
