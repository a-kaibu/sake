/*
 * 構造化例外 (SEH) の縦断シナリオの、ハンドラが見た値を残して書く部分 (guest/seh.h)。続けられない
 * 例外と不正な答えのハンドラ (二つ目の例外を見てから抜け出す) も置く。
 */
#ifndef SAKE_GUEST_SEHSEEN_H
#define SAKE_GUEST_SEHSEEN_H

#include "seh.h"

/* RtlUnwind を (target, NULL, record, value) で呼ぶ。Windows 実機の RtlUnwind は呼び出し元へ戻るとき
 * EBX・ESI・EDI を保たない (中で捉えた値に戻す) ので、C のランタイムの _global_unwind2 と同じく呼ぶ側で
 * 保つ。戻り値は EAX (ReturnValue)。 */
DWORD __cdecl unwind_to(Registration *target, ExceptionRecord *record, DWORD value);
__asm__(".text\n"
        ".globl _unwind_to\n"
        "_unwind_to:\n\t"
        "pushl %ebp\n\t"
        "pushl %ebx\n\t"
        "pushl %esi\n\t"
        "pushl %edi\n\t"
        "pushl 28(%esp)\n\t"
        "pushl 28(%esp)\n\t"
        "pushl $0\n\t"
        "pushl 32(%esp)\n\t"
        "call *\"__imp__RtlUnwind@16\"\n\t"
        "popl %edi\n\t"
        "popl %esi\n\t"
        "popl %ebx\n\t"
        "popl %ebp\n\t"
        "ret\n");

/* ハンドラが見た値。 */
static ExceptionRecord seen;
static Context context;
static DWORD calls;
static DWORD head_is_frame;

/* 見た記録と CONTEXT を写し、CONTEXT の EIP を resume にして続ける。 */
static inline int keep(ExceptionRecord *record, Registration *frame, Context *ctx, DWORD resume) {
    seen = *record;
    context = *ctx;
    calls++;
    head_is_frame = head() == frame ? 1u : 0u;
    if (resume != 0) {
        ctx->eip = resume;
    }
    return CONTINUE_EXECUTION;
}

/* 見た記録を書く。with_address なら例外のアドレスも書く (実行のたびに変わらない所だけ)。 */
static inline void show_record(const char *what, int with_address) {
    put(what);
    put(":\r\n");
    line("  code", seen.code);
    line("  flags", seen.flags);
    line("  record_null", seen.record == NULL ? 1u : 0u);
    line("  params", seen.params);
    for (DWORD i = 0; i < seen.params && i < 15; i++) {
        line("  info", seen.info[i]);
    }
    if (with_address) {
        line("  address", (DWORD)seen.address);
    }
    line("  head_is_frame", head_is_frame);
}

/* 続けられない例外と不正な答え: 一つ目の例外に answer を返し、二つ目の例外の記録を見てから抜け出す。
 * 呼ばれるたびに番号と回数を書く (どこまで進んだかを実機の出力で見る)。 */
static DWORD answer;
static DWORD first_code;
static DWORD inner_code;
static DWORD unwound_flags;
static DWORD handled;

static inline int __cdecl on_refused(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)ctx;
    (void)dispatcher;
    handled++;
    line("refused.call", handled);
    line("refused.code", record->code);
    line("refused.flags", record->flags);
    if (handled == 1) {
        first_code = record->code;
        return (int)answer;
    }
    if (handled > 3) {
        /* 抜け出せずに例外が続く: 回数を終了コードにして終える。 */
        ExitProcess(handled);
    }
    seen = *record;
    inner_code = record->record != NULL ? record->record->code : 0;
    line("refused.unwind", 1);
    unwind_to(frame, record, 0);
    unwound_flags = record->flags;
    line("refused.unwound", unwound_flags);
    line("refused.head_is_frame", head() == frame ? 1u : 0u);
    resume_at(frame);
}

/* 抜け出した後に、見たものを書く。 */
static inline void show_refused(const char *what, DWORD escaped) {
    put(what);
    put(":\r\n");
    line("  escaped", escaped);
    line("  first", first_code);
    show_record("  second", 0);
    line("  inner_code", inner_code);
    line("  unwound_flags", unwound_flags);
}

#endif
