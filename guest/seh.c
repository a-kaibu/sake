/*
 * 構造化例外 (SEH) の配送の縦断シナリオ (guest/seh.h)。FS:[0] に積んだ例外ハンドラを Windows と同じ順と
 * 引数で呼ぶことを、ハンドラが見た値で確かめる:
 *
 * - 読み・書き・実行のアクセス違反、int3、0 での整数の割り算: 例外の記録 (番号、フラグ、引数) と
 *   CONTEXT (フラグ、汎用レジスタ、EIP・ESP、セグメント、EFLAGS、x87 の状態)。ハンドラが CONTEXT を
 *   書き換えて ExceptionContinueExecution を返すと、その状態で続く。
 * - ExceptionContinueSearch を返すと外側のハンドラへ進む。ハンドラを呼ぶ間は、FS:[0] は登録そのもの
 *   ではない (配送が入れ子の例外の登録を積む)。
 * - RaiseException の引数 (15 を超える数、NULL の引数)。続けられない例外を続けようとすると
 *   STATUS_NONCONTINUABLE_EXCEPTION、不正な答えは STATUS_INVALID_DISPOSITION で、元の例外を指す。
 * - ハンドラの中で上げた例外は、入れ子の印 (EXCEPTION_NESTED_CALL) を付けて同じハンドラにも届く。
 * - RtlUnwind: 内側のハンドラを STATUS_UNWIND と EXCEPTION_UNWINDING で呼んで外し、ReturnValue を返す。
 *   渡した記録には、その場で EXCEPTION_UNWINDING を立てる。
 * - 未処理の例外の関数 (SetUnhandledExceptionFilter) が EXCEPTION_CONTINUE_EXECUTION を返すと続く。
 */
#include "seh.h"

#define STATUS_ACCESS_VIOLATION 0xC0000005u

int _fltused = 0;

/* ハンドラが見た値。 */
static ExceptionRecord seen;
static Context context;
static DWORD calls;
static DWORD order;
static DWORD head_is_frame;
/* 例外の前の ESP (asm から書くので static にしない)。 */
DWORD fault_esp;

extern char raise_ret[], read_at[], read_end[], write_at[], write_end[], break_at[], divide_at[], divide_end[], call_back[];

/* 見た記録と CONTEXT を写し、CONTEXT の EIP を resume にして続ける。 */
static int keep(ExceptionRecord *record, Registration *frame, Context *ctx, DWORD resume) {
    seen = *record;
    context = *ctx;
    calls++;
    head_is_frame = head() == frame ? 1u : 0u;
    if (resume != 0) {
        ctx->eip = resume;
    }
    return CONTINUE_EXECUTION;
}

static int __cdecl on_read(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)dispatcher;
    ctx->eax = 0x1234;
    return keep(record, frame, ctx, (DWORD)read_end);
}

static __attribute__((noinline)) void do_read(void) {
    DWORD value;
    __asm__ volatile(
        "movl $0x11111111, %%ebx\n\t"
        "movl $0x22222222, %%esi\n\t"
        "movl $0x33333333, %%edi\n\t"
        "movl $0x44444444, %%ecx\n\t"
        "movl $0x55555555, %%edx\n\t"
        "movl $0x66, %%eax\n\t"
        "movl %%esp, _fault_esp\n\t"
        "_read_at:\n\t"
        "movl 0x10, %%eax\n\t"
        "_read_end:\n\t"
        : "=a"(value)
        :
        : "ebx", "ecx", "edx", "esi", "edi", "memory");
    line("read.resumed_eax", value);
}

static int __cdecl on_write(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)dispatcher;
    return keep(record, frame, ctx, (DWORD)write_end);
}

static __attribute__((noinline)) void do_write(void) {
    __asm__ volatile("_write_at:\n\tmovl $7, 0x20\n\t_write_end:\n\t" : : : "memory");
}

static int __cdecl on_execute(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)dispatcher;
    keep(record, frame, ctx, 0);
    /* 呼んだ所へ戻す。 */
    ctx->eip = *(DWORD *)ctx->esp;
    ctx->esp += 4;
    return CONTINUE_EXECUTION;
}

static __attribute__((noinline)) void do_execute(void) {
    __asm__ volatile("movl $0x30, %%eax\n\tcall *%%eax\n\t_call_back:\n\t" : : : "eax", "ecx", "edx", "memory");
}

static int __cdecl on_break(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)dispatcher;
    line("break.eip_from_int3", ctx->eip - (DWORD)break_at);
    return keep(record, frame, ctx, (DWORD)break_at + 1);
}

static __attribute__((noinline)) void do_break(void) {
    __asm__ volatile("_break_at:\n\tint3\n\t" : : : "memory");
}

static int __cdecl on_divide(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)dispatcher;
    return keep(record, frame, ctx, (DWORD)divide_end);
}

static __attribute__((noinline)) void do_divide(void) {
    __asm__ volatile("xorl %%ecx, %%ecx\n\tmovl $5, %%eax\n\txorl %%edx, %%edx\n\t_divide_at:\n\tdivl %%ecx\n\t_divide_end:\n\t" : : : "eax", "ecx", "edx", "memory");
}

static void show_record(const char *what, int with_address) {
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

/* CONTEXT の x87 の部分 (FloatSave) と、FXSAVE の形の拡張の部分 (ExtendedRegisters) の頭。 */
static void show_fpu(void) {
    line("  context.fpu.control", context.fpu.control);
    line("  context.fpu.status", context.fpu.status);
    line("  context.fpu.tags", context.fpu.tags);
    line("  context.fpu.error_selector", context.fpu.error_selector);
    line("  context.fpu.data_selector", context.fpu.data_selector);
    line("  context.fpu.cr0_npx", context.fpu.cr0_npx);
    line("  context.fx.control", *(unsigned short *)(context.extended + 0));
    line("  context.fx.status", *(unsigned short *)(context.extended + 2));
    line("  context.fx.tags", context.extended[4]);
    line("  context.fx.opcode", *(unsigned short *)(context.extended + 6));
    line("  context.fx.selectors", *(DWORD *)(context.extended + 12));
    line("  context.mxcsr", *(DWORD *)(context.extended + 24));
    line("  context.mxcsr_mask", *(DWORD *)(context.extended + 28));
}

static void show_context(void) {
    line("  context.flags", context.flags);
    line("  context.edi", context.edi);
    line("  context.esi", context.esi);
    line("  context.ebx", context.ebx);
    line("  context.ecx", context.ecx);
    line("  context.edx", context.edx);
    line("  context.eax", context.eax);
    line("  context.eip_at_fault", context.eip == (DWORD)read_at ? 1u : 0u);
    line("  context.esp_at_fault", context.esp == fault_esp ? 1u : 0u);
    line("  context.eflags", context.eflags & 0x0CD7u);
    line("  context.cs", context.cs);
    line("  context.ss", context.ss);
    line("  context.ds", context.ds);
    line("  context.es", context.es);
    line("  context.fs", context.fs);
    line("  context.gs", context.gs);
    show_fpu();
    for (int i = 0; i < 6; i++) {
        line("  context.dr", context.dr[i]);
    }
}

/* 待つ x87 の例外 (#MF): ハンドラが FloatSave の状態語の例外を消して続けると、状態語はどうなるか。 */
extern char wait_at[], wait_end[];
static DWORD wait_eip;

static int __cdecl on_wait(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)dispatcher;
    wait_eip = ctx->eip == (DWORD)wait_at ? 1u : 0u;
    ctx->fpu.status &= ~0x80BFu;
    return keep(record, frame, ctx, (DWORD)wait_end);
}

static __attribute__((noinline)) void do_wait(void) {
    unsigned short control = 0x037B;
    float zero = 0.0f;
    unsigned short status;
    __asm__ volatile("fninit\n\tfldcw %1\n\tfld1\n\tfdivs %2\n\t_wait_at:\n\tfwait\n\t_wait_end:\n\tfnstsw %0" : "=m"(status) : "m"(control), "m"(zero) : "memory");
    line("wait.status_after", status);
    __asm__ volatile("fninit");
}

/* 内側は探し続け、外側が処理する。 */
static DWORD inner_order, outer_order;

static int __cdecl on_inner(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)record;
    (void)frame;
    (void)ctx;
    (void)dispatcher;
    inner_order = ++order;
    return CONTINUE_SEARCH;
}

static int __cdecl on_outer(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)dispatcher;
    outer_order = ++order;
    return keep(record, frame, ctx, (DWORD)write_end);
}

static void inner_body(void) {
    Registration inner;
    attempt(&inner, on_inner, do_write);
}

static int __cdecl on_raise(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)dispatcher;
    return keep(record, frame, ctx, 0);
}

static __attribute__((noinline)) void raise_two(void) {
    DWORD arguments[2] = {7, 9};
    /* 戻り先 (_raise_ret) を例外のアドレスと比べるため、asm で呼ぶ。 */
    __asm__ volatile(
        "pushl %0\n\t"
        "pushl $2\n\t"
        "pushl $0\n\t"
        "pushl $0xE0000001\n\t"
        "call *\"__imp__RaiseException@16\"\n\t"
        "_raise_ret:\n\t"
        :
        : "r"(arguments)
        : "eax", "ecx", "edx", "memory");
    line("raise.returned", 1);
}

static void raise_many(void) {
    DWORD arguments[20];
    for (DWORD i = 0; i < 20; i++) {
        arguments[i] = 0x100 + i;
    }
    RaiseException(0xE0000002u, 0, 20, arguments);
}

static void raise_null(void) {
    RaiseException(0xE0000003u, 0x10u, 3, NULL);
}

/* 続けられない例外と不正な答え: 二つ目の例外の記録を見てから抜け出す。 */
static DWORD answer;
static DWORD first_code;
static DWORD inner_code;
static DWORD unwound_flags;
static DWORD handled;

static int __cdecl on_refused(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)ctx;
    (void)dispatcher;
    handled++;
    if (handled == 1) {
        first_code = record->code;
        return (int)answer;
    }
    seen = *record;
    inner_code = record->record != NULL ? record->record->code : 0;
    RtlUnwind(frame, NULL, record, 0);
    unwound_flags = record->flags;
    resume_at(frame);
}

static void raise_noncontinuable(void) {
    RaiseException(0xE0000004u, EXCEPTION_NONCONTINUABLE, 0, NULL);
    line("noncontinuable.returned", 1);
}

/* 入れ子: ハンドラの中で別の例外を上げる。 */
static DWORD nested_flags;
static DWORD nested_calls;

static int __cdecl on_nested(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)frame;
    (void)ctx;
    (void)dispatcher;
    nested_calls++;
    if (record->code == 0xE0000005u) {
        RaiseException(0xE0000006u, 0, 0, NULL);
        return CONTINUE_EXECUTION;
    }
    nested_flags = record->flags;
    return CONTINUE_EXECUTION;
}

static void raise_nested(void) {
    RaiseException(0xE0000005u, 0, 0, NULL);
}

/* RtlUnwind: 内側の二つのハンドラが呼ばれる順と記録。 */
static DWORD unwind_codes[2], unwind_flags[2], unwind_params[2], unwind_seen;

static int __cdecl on_unwind(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)frame;
    (void)ctx;
    (void)dispatcher;
    if (unwind_seen < 2) {
        unwind_codes[unwind_seen] = record->code;
        unwind_flags[unwind_seen] = record->flags;
        unwind_params[unwind_seen] = record->params;
    }
    unwind_seen++;
    return CONTINUE_SEARCH;
}

static long WINAPI on_filter(Pointers *pointers) {
    seen = *pointers->record;
    calls++;
    pointers->context->eip = (DWORD)write_end;
    return EXCEPTION_CONTINUE_EXECUTION;
}

void entry(void) {
    Registration frame;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("initial.head_is_end", head() == (Registration *)0xFFFFFFFFu ? 1u : 0u);

    attempt(&frame, on_read, do_read);
    show_record("read", 1);
    line("  address_at_fault", seen.address == (void *)read_at ? 1u : 0u);
    show_context();

    attempt(&frame, on_write, do_write);
    show_record("write", 0);
    line("  address_at_fault", seen.address == (void *)write_at ? 1u : 0u);

    attempt(&frame, on_execute, do_execute);
    show_record("execute", 1);

    attempt(&frame, on_break, do_break);
    show_record("break", 0);
    line("  address_at_int3", seen.address == (void *)break_at ? 1u : 0u);

    attempt(&frame, on_divide, do_divide);
    show_record("divide", 0);
    line("  address_at_div", seen.address == (void *)divide_at ? 1u : 0u);

    attempt(&frame, on_wait, do_wait);
    show_record("wait", 0);
    line("  address_at_wait", seen.address == (void *)wait_at ? 1u : 0u);
    line("  eip_at_wait", wait_eip);
    show_fpu();

    order = 0;
    attempt(&frame, on_outer, inner_body);
    line("search.inner_order", inner_order);
    line("search.outer_order", outer_order);
    line("search.code", seen.code);

    attempt(&frame, on_raise, raise_two);
    show_record("raise", 0);
    line("  address_is_return", seen.address == (void *)raise_ret ? 1u : 0u);
    line("  address_is_function", seen.address == (void *)RaiseException ? 1u : 0u);
    attempt(&frame, on_raise, raise_many);
    show_record("raise.many", 0);
    attempt(&frame, on_raise, raise_null);
    show_record("raise.null", 0);

    answer = CONTINUE_EXECUTION;
    handled = 0;
    line("noncontinuable.escaped", attempt(&frame, on_refused, raise_noncontinuable));
    line("noncontinuable.first", first_code);
    show_record("noncontinuable", 0);
    line("  inner_code", inner_code);
    line("  unwound_flags", unwound_flags);

    answer = 7;
    handled = 0;
    line("disposition.escaped", attempt(&frame, on_refused, raise_two));
    line("disposition.first", first_code);
    show_record("disposition", 0);
    line("  inner_code", inner_code);

    nested_calls = 0;
    attempt(&frame, on_nested, raise_nested);
    line("nested.calls", nested_calls);
    line("nested.flags", nested_flags);

    {
        /* 内側ほど低いアドレス (RtlUnwind は行き先より外側の登録を拒む)。 */
        Registration chain[3];
        DWORD value;
        for (int i = 0; i < 3; i++) {
            chain[i].handler = (void *)on_unwind;
        }
        chain[2].next = head();
        chain[1].next = &chain[2];
        chain[0].next = &chain[1];
        set_head(&chain[0]);
        unwind_seen = 0;
        value = RtlUnwind(&chain[2], NULL, NULL, 0x777);
        line("unwind.value", value);
        line("unwind.calls", unwind_seen);
        line("unwind.code0", unwind_codes[0]);
        line("unwind.flags0", unwind_flags[0]);
        line("unwind.params0", unwind_params[0]);
        line("unwind.code1", unwind_codes[1]);
        line("unwind.flags1", unwind_flags[1]);
        line("unwind.head_is_target", head() == &chain[2] ? 1u : 0u);
        set_head(chain[2].next);
    }

    calls = 0;
    line("filter.previous_null", SetUnhandledExceptionFilter(on_filter) == NULL ? 1u : 0u);
    do_write();
    line("filter.calls", calls);
    line("filter.code", seen.code);
    line("filter.info0", seen.info[0]);
    SetUnhandledExceptionFilter(NULL);
    line("final.head_is_end", head() == (Registration *)0xFFFFFFFFu ? 1u : 0u);
    ExitProcess(42);
}
