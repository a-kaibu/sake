/*
 * ベクタ化された例外のハンドラ (AddVectoredExceptionHandler) と続ける時のハンドラ
 * (AddVectoredContinueHandler) の縦断シナリオ:
 *
 * - 呼ぶ順: 先頭か末尾への登録、FS:[0] の連なりのハンドラとの前後、未処理の例外の関数との前後。
 * - ハンドラの答え (続ける、探し続ける、他の値) と、書き換えた CONTEXT。
 * - 続ける時のハンドラを呼ぶ場合 (ベクタのハンドラ、連なりのハンドラ、未処理の例外の関数が続けると
 *   答えたとき) と、その答えが次を止めるか。
 * - 続けられない例外に続けると答えたとき。
 * - 外す (二度、NULL、他の一覧の番号)、同じ関数の二重の登録、呼ばれている間の登録と取り外し。
 * - ハンドラの中の例外。登録と取り外しの後のエラー番号。
 *
 * 番号 (ハンドラを指す値) そのものは書かない。
 */
#include "sehseen.h"

typedef long(WINAPI *Vectored)(Pointers *pointers);

IMPORT void *WINAPI AddVectoredExceptionHandler(DWORD first, Vectored handler);
IMPORT DWORD WINAPI RemoveVectoredExceptionHandler(void *handle);
IMPORT void *WINAPI AddVectoredContinueHandler(DWORD first, Vectored handler);
IMPORT DWORD WINAPI RemoveVectoredContinueHandler(void *handle);

#define MARK 1234u
#define CODE 0xE0000010u
#define INNER_CODE 0xE0000011u

extern char fault_end[];

/* 呼ばれた順の、名前の字と例外の番号。 */
static char trail[33];
static DWORD trail_length;
static DWORD raised_flags;

static void step(char name) {
    if (trail_length < 32) {
        trail[trail_length] = name;
        trail_length++;
        trail[trail_length] = 0;
    }
}

static void show_trail(const char *what) {
    put(what);
    put("=");
    put(trail);
    put("\r\n");
    trail_length = 0;
    trail[0] = 0;
}

/* 登録し、番号が NULL でないかとエラー番号を書く。 */
static void *add(const char *what, DWORD first, Vectored handler) {
    void *handle;
    SetLastError(MARK);
    handle = AddVectoredExceptionHandler(first, handler);
    put(what);
    line(".added", handle != NULL ? 1u : 0u);
    line("  error", GetLastError());
    return handle;
}

static void *add_continue(const char *what, DWORD first, Vectored handler) {
    void *handle;
    SetLastError(MARK);
    handle = AddVectoredContinueHandler(first, handler);
    put(what);
    line(".continue_added", handle != NULL ? 1u : 0u);
    line("  error", GetLastError());
    return handle;
}

static void drop(const char *what, void *handle) {
    DWORD removed;
    SetLastError(MARK);
    removed = RemoveVectoredExceptionHandler(handle);
    put(what);
    line(".removed", removed != 0 ? 1u : 0u);
    line("  error", GetLastError());
}

static void drop_continue(const char *what, void *handle) {
    DWORD removed;
    SetLastError(MARK);
    removed = RemoveVectoredContinueHandler(handle);
    put(what);
    line(".continue_removed", removed != 0 ? 1u : 0u);
    line("  error", GetLastError());
}

/* 探し続けるハンドラ。 */
static long WINAPI search_a(Pointers *pointers) {
    (void)pointers;
    step('a');
    return 0;
}

static long WINAPI search_b(Pointers *pointers) {
    (void)pointers;
    step('b');
    return 0;
}

static long WINAPI search_c(Pointers *pointers) {
    (void)pointers;
    step('c');
    return 0;
}

/* 続けるハンドラ。 */
static long WINAPI resume_v(Pointers *pointers) {
    (void)pointers;
    step('V');
    return EXCEPTION_CONTINUE_EXECUTION;
}

/* 決めた値を答えるハンドラ。 */
static DWORD given;

static long WINAPI give(Pointers *pointers) {
    (void)pointers;
    step('g');
    return (long)given;
}

/* 続ける時のハンドラ。 */
static long WINAPI after_x(Pointers *pointers) {
    raised_flags = pointers->record->flags;
    step('x');
    return 0;
}

static long WINAPI after_y(Pointers *pointers) {
    (void)pointers;
    step('y');
    return 0;
}

static long WINAPI after_stop(Pointers *pointers) {
    (void)pointers;
    step('s');
    return EXCEPTION_CONTINUE_EXECUTION;
}

/* 見たものを残し、CONTEXT を書き換えて続けるハンドラ。 */
static DWORD outer_head;
static DWORD head_kept;

static long WINAPI fix(Pointers *pointers) {
    step('f');
    seen = *pointers->record;
    context = *pointers->context;
    head_kept = (DWORD)head() == outer_head ? 1u : 0u;
    head_is_frame = 0;
    pointers->context->eax = 0x4321;
    pointers->context->eip = (DWORD)fault_end;
    return EXCEPTION_CONTINUE_EXECUTION;
}

/* 続ける時のハンドラが CONTEXT を書き換える。 */
static long WINAPI after_fix(Pointers *pointers) {
    step('z');
    pointers->context->eax = 0x8765;
    return 0;
}

/* 登録のハンドラ (連なり)。 */
static int __cdecl chain_resume(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)record;
    (void)frame;
    (void)ctx;
    (void)dispatcher;
    step('S');
    return CONTINUE_EXECUTION;
}

static int __cdecl chain_escape(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)ctx;
    (void)dispatcher;
    step('E');
    line("  escape.code", record->code);
    line("  escape.flags", record->flags);
    line("  escape.inner", record->record != NULL ? record->record->code : 0u);
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static long WINAPI unhandled(Pointers *pointers) {
    (void)pointers;
    step('U');
    return EXCEPTION_CONTINUE_EXECUTION;
}

static void raise_plain(void) {
    RaiseException(CODE, 0, 0, NULL);
}

static void raise_final(void) {
    RaiseException(CODE, EXCEPTION_NONCONTINUABLE, 0, NULL);
}

static __attribute__((noinline)) void do_fault(void) {
    DWORD value;
    __asm__ volatile(
        "movl $0x66, %%eax\n\t"
        "movl 0x10, %%eax\n\t"
        "_fault_end:\n\t"
        : "=a"(value)
        :
        : "ecx", "edx", "memory", "cc");
    line("  resumed_eax", value);
}

/* 登録の順。 */
static void orders(void) {
    Registration frame;
    void *a = add("order.a", 0, search_a);
    void *b = add("order.b", 0, search_b);
    void *c = add("order.c", 1, search_c);
    line("order.escaped", attempt(&frame, chain_resume, raise_plain));
    show_trail("order.trail");
    drop("order.b", b);
    attempt(&frame, chain_resume, raise_plain);
    show_trail("order.without_b");
    drop("order.b_again", b);
    drop("order.null", NULL);
    drop("order.a", a);
    drop("order.c", c);
    attempt(&frame, chain_resume, raise_plain);
    show_trail("order.empty");
    a = add("order.large_first", 0x80000000u, search_a);
    b = add("order.second", 7, search_b);
    attempt(&frame, chain_resume, raise_plain);
    show_trail("order.nonzero");
    drop("order.a", a);
    drop("order.b", b);
}

/* 同じ関数の二重の登録。 */
static void twice(void) {
    Registration frame;
    void *one = add("twice.one", 0, search_a);
    void *two = add("twice.two", 0, search_a);
    line("twice.same", one == two ? 1u : 0u);
    attempt(&frame, chain_resume, raise_plain);
    show_trail("twice.trail");
    drop("twice.one", one);
    attempt(&frame, chain_resume, raise_plain);
    show_trail("twice.after");
    drop("twice.two", two);
}

/* 答え。 */
static void answers(void) {
    static const DWORD values[] = {0xFFFFFFFFu, 0, 1, 2, 5, 0xFFFFFFFEu, 0x80000000u, 0x7FFFFFFFu};
    Registration frame;
    void *g = add("answer.g", 1, give);
    void *a = add("answer.a", 0, search_a);
    void *x = add_continue("answer.x", 0, after_x);
    for (DWORD i = 0; i < sizeof values / sizeof values[0]; i++) {
        given = values[i];
        line("answer.value", given);
        attempt(&frame, chain_resume, raise_plain);
        show_trail("  trail");
    }
    drop("answer.g", g);
    drop("answer.a", a);
    drop_continue("answer.x", x);
}

/* 続ける時のハンドラ。 */
static void continues(void) {
    Registration frame;
    void *x = add_continue("continue.x", 0, after_x);
    void *y = add_continue("continue.y", 1, after_y);
    void *stop;
    void *v;
    attempt(&frame, chain_resume, raise_plain);
    show_trail("continue.chain");
    v = add("continue.v", 0, resume_v);
    attempt(&frame, chain_resume, raise_plain);
    show_trail("continue.vectored");
    drop("continue.v", v);
    SetUnhandledExceptionFilter(unhandled);
    raise_plain();
    show_trail("continue.unhandled");
    SetUnhandledExceptionFilter(NULL);
    stop = add_continue("continue.stop", 1, after_stop);
    attempt(&frame, chain_resume, raise_plain);
    show_trail("continue.stopped");
    line("continue.escaped", attempt(&frame, chain_escape, raise_plain));
    show_trail("continue.escape");
    /* 他の一覧の番号。 */
    drop("continue.crossed", stop);
    v = add("continue.v", 0, search_a);
    drop_continue("continue.crossed", v);
    drop("continue.v", v);
    drop_continue("continue.stop", stop);
    drop_continue("continue.stop_again", stop);
    drop_continue("continue.y", y);
    drop_continue("continue.x", x);
    drop_continue("continue.null", NULL);
}

/* CONTEXT の書き換えと、ハンドラが見る記録と連なりの先頭。 */
static void contexts(void) {
    Registration frame;
    void *f = add("context.f", 1, fix);
    void *z;
    outer_head = (DWORD)head();
    do_fault();
    show_trail("context.trail");
    show_record("context.fault", 0);
    line("  context.flags", context.flags);
    line("  context.eax", context.eax);
    line("  context.eip_is_address", context.eip == (DWORD)seen.address ? 1u : 0u);
    line("  head_kept", head_kept);
    z = add_continue("context.z", 1, after_fix);
    do_fault();
    show_trail("context.after");
    drop_continue("context.z", z);
    drop("context.f", f);
    (void)frame;
}

/* 続けられない例外。 */
static void finals(void) {
    Registration frame;
    void *x = add_continue("final.x", 0, after_x);
    void *a = add("final.a", 0, search_a);
    void *v;
    line("final.search", attempt(&frame, chain_escape, raise_final));
    show_trail("final.search_trail");
    drop("final.a", a);
    given = 0xFFFFFFFFu;
    v = add("final.v", 0, give);
    raised_flags = 0xFFFFFFFFu;
    line("final.vectored", attempt(&frame, chain_escape, raise_final));
    line("final.flags_seen", raised_flags);
    show_trail("final.vectored_trail");
    drop("final.v", v);
    drop_continue("final.x", x);
}

/* 呼ばれている間の登録と取り外し。 */
static void *self_handle;
static void *other_handle;
static void *late_handle;
static DWORD removed_self;
static DWORD removed_other;
static DWORD late_first;

static long WINAPI remove_self(Pointers *pointers) {
    (void)pointers;
    step('r');
    removed_self = RemoveVectoredExceptionHandler(self_handle);
    return 0;
}

static long WINAPI remove_other(Pointers *pointers) {
    (void)pointers;
    step('o');
    if (other_handle != NULL) {
        removed_other = RemoveVectoredExceptionHandler(other_handle);
        other_handle = NULL;
    }
    return 0;
}

static long WINAPI add_late(Pointers *pointers) {
    (void)pointers;
    step('l');
    if (late_handle == NULL) {
        late_handle = AddVectoredExceptionHandler(late_first, search_c);
    }
    return 0;
}

static void changes(void) {
    Registration frame;
    void *b;
    void *o;
    void *l;
    self_handle = add("change.self", 0, remove_self);
    b = add("change.b", 0, search_b);
    attempt(&frame, chain_resume, raise_plain);
    show_trail("change.self_trail");
    line("change.self_removed", removed_self != 0 ? 1u : 0u);
    attempt(&frame, chain_resume, raise_plain);
    show_trail("change.self_after");

    /* 次に呼ばれるはずのハンドラを外す。 */
    o = add("change.o", 1, remove_other);
    other_handle = b;
    attempt(&frame, chain_resume, raise_plain);
    show_trail("change.next_trail");
    line("change.next_removed", removed_other != 0 ? 1u : 0u);
    /* 先に呼ばれたハンドラを外す。 */
    other_handle = add("change.before", 1, search_a);
    b = add("change.b", 0, search_b);
    attempt(&frame, chain_resume, raise_plain);
    show_trail("change.before_trail");
    line("change.before_removed", removed_other != 0 ? 1u : 0u);
    attempt(&frame, chain_resume, raise_plain);
    show_trail("change.before_after");
    drop("change.o", o);

    for (late_first = 0; late_first < 2; late_first++) {
        l = add("change.l", 1, add_late);
        attempt(&frame, chain_resume, raise_plain);
        show_trail("change.late_trail");
        attempt(&frame, chain_resume, raise_plain);
        show_trail("change.late_after");
        drop("change.l", l);
        drop("change.late", late_handle);
        late_handle = NULL;
    }
    drop("change.b", b);
}

/* ハンドラの中の例外。 */
static DWORD nested_depth;
static DWORD nested_flags[4];
static DWORD nested_has_record[4];

static long WINAPI nest(Pointers *pointers) {
    DWORD at = nested_depth;
    step('n');
    if (at < 4) {
        nested_flags[at] = pointers->record->flags;
        nested_has_record[at] = pointers->record->record != NULL ? 1u : 0u;
    }
    nested_depth++;
    if (pointers->record->code == CODE) {
        RaiseException(INNER_CODE, 0, 0, NULL);
        step('N');
        return 0;
    }
    return EXCEPTION_CONTINUE_EXECUTION;
}

static void nests(void) {
    Registration frame;
    void *n = add("nest.n", 0, nest);
    void *x = add_continue("nest.x", 0, after_x);
    attempt(&frame, chain_resume, raise_plain);
    show_trail("nest.trail");
    line("nest.depth", nested_depth);
    for (DWORD i = 0; i < nested_depth && i < 4; i++) {
        line("nest.flags", nested_flags[i]);
        line("nest.has_record", nested_has_record[i]);
    }
    drop_continue("nest.x", x);
    drop("nest.n", n);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    orders();
    twice();
    answers();
    continues();
    contexts();
    finals();
    changes();
    nests();
    ExitProcess(42);
}
