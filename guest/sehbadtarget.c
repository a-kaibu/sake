/*
 * 連なりに無い行き先で RtlUnwind を呼ぶ縦断シナリオ (guest/sehseen.h): 行き先の登録が 6 (スタックの外で、
 * 揃っていない値) のとき、RtlUnwind は連なりのハンドラを巻き戻しの印で呼んで外すか、例外を上げるか。
 * ハンドラは呼ばれるたびに番号とフラグを書き、巻き戻しでなければ RtlUnwind で抜け出す。
 */
#include "sehseen.h"

static DWORD handled;

static int __cdecl on_any(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)ctx;
    (void)dispatcher;
    handled++;
    line("handler.call", handled);
    line("handler.code", record->code);
    line("handler.flags", record->flags);
    line("handler.head_is_frame", head() == frame ? 1u : 0u);
    if (handled > 4) {
        ExitProcess(handled);
    }
    if ((record->flags & 6u) != 0) {
        return CONTINUE_SEARCH;
    }
    line("handler.params", record->params);
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static void unwind_bad(void) {
    ExceptionRecord record;
    record.code = 0xE0000006u;
    record.flags = 0;
    record.record = NULL;
    record.address = NULL;
    record.params = 0;
    line("bad.value", unwind_to((Registration *)6, &record, 7));
    line("bad.flags", record.flags);
    line("bad.head_is_six", head() == (Registration *)6 ? 1u : 0u);
}

void entry(void) {
    Registration frame;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("escaped", attempt(&frame, on_any, unwind_bad));
    line("handled", handled);
    ExitProcess(42);
}
