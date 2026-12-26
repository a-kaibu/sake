/*
 * x64 の例外の配送と巻き戻し (Windows の ntdll の RtlDispatchException・RtlUnwindEx・RtlUnwind と、C の __try の言語の
 * ハンドラ __C_specific_handler)。x64 の kernelbase.dll に入り、ゲストの中で動く。
 *
 * 互換層が受けた例外はベクタ化されたハンドラを呼んだ後、CONTEXT と EXCEPTION_RECORD をスタックに置いて
 * KiUserExceptionDispatcher へ移る (crates/sake/src/win/win64/exception.rs)。関数の表を引くのと 1 段の巻き戻しは
 * RtlLookupFunctionEntry と RtlVirtualUnwind (互換層)。
 *
 * どの動きも Windows 実機と同じになることを guest/x64seh.golden で確かめる。
 */

typedef unsigned long long QWORD;
typedef unsigned int DWORD;
typedef unsigned char BYTE;
typedef int LONG;

#define IMPORT __declspec(dllimport)
#define NULL ((void *)0)

#define EXCEPTION_NONCONTINUABLE 0x01
#define EXCEPTION_UNWINDING 0x02
#define EXCEPTION_EXIT_UNWIND 0x04
#define EXCEPTION_STACK_INVALID 0x08
#define EXCEPTION_NESTED_CALL 0x10
#define EXCEPTION_TARGET_UNWIND 0x20
#define EXCEPTION_COLLIDED_UNWIND 0x40
#define EXCEPTION_UNWIND 0x66

#define STATUS_UNWIND 0xC0000027u
#define STATUS_UNWIND_CONSOLIDATE 0x80000029u
#define STATUS_NONCONTINUABLE_EXCEPTION 0xC0000025u
#define STATUS_INVALID_DISPOSITION 0xC0000026u
#define STATUS_BAD_STACK 0xC0000028u
#define STATUS_INVALID_UNWIND_TARGET 0xC0000029u

#define UNW_FLAG_EHANDLER 1
#define UNW_FLAG_UHANDLER 2

enum { CONTINUE_EXECUTION, CONTINUE_SEARCH, NESTED_EXCEPTION, COLLIDED_UNWIND };

typedef struct {
    DWORD code;
    DWORD flags;
    void *record;
    void *address;
    DWORD count;
    QWORD info[15];
} RECORD;

typedef struct {
    __declspec(align(16)) BYTE bytes[0x4D0];
} CONTEXT;

#define RAX(context) (*(QWORD *)((context)->bytes + 0x78))
#define RSP(context) (*(QWORD *)((context)->bytes + 0x98))
#define RIP(context) (*(QWORD *)((context)->bytes + 0xF8))

typedef struct {
    DWORD begin;
    DWORD end;
    DWORD unwind;
} FUNCTION;

typedef struct DISPATCHER {
    QWORD control;
    QWORD base;
    FUNCTION *function;
    QWORD frame;
    QWORD target;
    CONTEXT *context;
    void *handler;
    BYTE *data;
    void *history;
    DWORD scope;
    DWORD fill;
} DISPATCHER;

IMPORT void RtlCaptureContext(CONTEXT *context);
/* 互換層の口 (guest/sake.def): CONTEXT の状態へ移る。 */
IMPORT void SakeRestoreContext(CONTEXT *context, RECORD *record);
IMPORT FUNCTION *RtlLookupFunctionEntry(QWORD pc, QWORD *base, void *history);
IMPORT void *RtlVirtualUnwind(DWORD type, QWORD base, QWORD pc, FUNCTION *function, CONTEXT *context, BYTE **data, QWORD *frame, void *pointers);
IMPORT void RaiseException(DWORD code, DWORD flags, DWORD count, const QWORD *arguments);
/* 互換層の口 (guest/sake.def): 未処理の例外の関数と、例外を覚えてプロセスを番号で終える口。 */
IMPORT LONG (*SakeTopFilter(void))(void *pointers);
IMPORT void SakeUnhandled(const RECORD *record);

/* 構造体の写しと 0 埋めにコンパイラが呼ぶ関数 (CRT を持たないので自分で置く)。 */
void *memcpy(void *to, const void *from, QWORD bytes) {
    void *at = to;
    __asm__ volatile("rep movsb" : "+D"(at), "+S"(from), "+c"(bytes) : : "memory");
    return to;
}

void *memset(void *to, int value, QWORD bytes) {
    void *at = to;
    __asm__ volatile("rep stosb" : "+D"(at), "+c"(bytes) : "a"(value) : "memory");
    return to;
}

/*
 * 言語のハンドラを呼ぶ枠。枠自身にもハンドラを付け、ハンドラの中で起きた例外の配送 (入れ子の例外) と、ハンドラを
 * 越える巻き戻し (衝突した巻き戻し) が、呼んでいた所の DISPATCHER_CONTEXT を知れるようにする。
 */
int execute_for_exception(RECORD *record, void *frame, CONTEXT *context, DISPATCHER *dispatcher);
int execute_for_unwind(RECORD *record, void *frame, CONTEXT *context, DISPATCHER *dispatcher);
#define EXECUTE(name, handler) \
    ".def " name "; .scl 2; .type 32; .endef\n" \
    ".seh_proc " name "\n" \
    name ":\n" \
    "subq $0x28, %rsp\n.seh_stackalloc 0x28\n" \
    ".seh_endprologue\n" \
    "movq %r9, 0x20(%rsp)\n" \
    "callq *0x30(%r9)\n" \
    "nop\n" \
    "addq $0x28, %rsp\n" \
    "retq\n" \
    ".seh_handler " handler ", @except, @unwind\n" \
    ".seh_endproc\n"
__asm__(".text\n" EXECUTE("execute_for_exception", "nested_handler") EXECUTE("execute_for_unwind", "collided_handler"));

/*
 * 互換層が例外を配る入口。RSP の上に 32 バイトの置き場と機械の枠 (例外が起きた所の RIP と RSP) があり、巻き戻しは
 * そこから例外が起きた関数へ続く。
 */
void KiUserExceptionDispatcher(void);
__asm__(".text\n"
        ".def KiUserExceptionDispatcher; .scl 2; .type 32; .endef\n"
        ".seh_proc KiUserExceptionDispatcher\n"
        "KiUserExceptionDispatcher:\n"
        ".seh_pushframe\n"
        ".seh_stackalloc 0x20\n"
        ".seh_endprologue\n"
        "callq sake_dispatch_exception\n"
        "int3\n"
        ".seh_endproc\n");

/* 例外の配送の枠のハンドラ: ハンドラの中の例外なら、そのハンドラを呼んでいた枠を知らせる。 */
int nested_handler(RECORD *record, void *frame, CONTEXT *context, DISPATCHER *dispatcher) {
    DISPATCHER *saved = *(DISPATCHER **)((BYTE *)frame + 0x20);
    (void)context;
    if (record->flags & EXCEPTION_UNWIND) {
        return CONTINUE_SEARCH;
    }
    dispatcher->frame = saved->frame;
    return NESTED_EXCEPTION;
}

/* 巻き戻しの枠のハンドラ: ハンドラを越える配送と巻き戻しは、越えた巻き戻しが居た枠から続ける (Windows の
 * RtlpUnwindHandler。guest/x64seh.golden の collided の flags に入れ子の印が無い)。 */
int collided_handler(RECORD *record, void *frame, CONTEXT *context, DISPATCHER *dispatcher) {
    DISPATCHER *saved = *(DISPATCHER **)((BYTE *)frame + 0x20);
    CONTEXT *buffer = dispatcher->context;
    (void)record;
    (void)context;
    *buffer = *saved->context;
    dispatcher->control = saved->control;
    dispatcher->base = saved->base;
    dispatcher->function = saved->function;
    dispatcher->frame = saved->frame;
    dispatcher->handler = saved->handler;
    dispatcher->data = saved->data;
    dispatcher->history = saved->history;
    dispatcher->scope = saved->scope;
    return COLLIDED_UNWIND;
}

/* スレッドのスタックの `bytes` バイトが `at` から収まるか。 */
static int on_stack(QWORD at, QWORD bytes) {
    QWORD low, high;
    __asm__("movq %%gs:0x10, %0" : "=r"(low));
    __asm__("movq %%gs:0x08, %0" : "=r"(high));
    return at >= low && at < high && high - at >= bytes && !(at & 7);
}

/* スタックに積んだ戻り先だけを持つ、関数の表に載らない関数 (葉) を 1 段戻る。 */
static void pop_leaf(CONTEXT *context) {
    RIP(context) = *(const QWORD *)RSP(context);
    RSP(context) += 8;
}

/*
 * 巻き戻しの次の段の関数。葉の関数は一番内側か、機械の枠から戻った所にしか無いので、イメージの外の番地がそれより
 * 外に現れたら、そこで連なりは終わる (互換層がプログラムを呼んだ境)。
 */
typedef struct {
    QWORD base;
    FUNCTION *function;
    int leaf;
} STEP;

static int next_step(CONTEXT *context, STEP *step) {
    step->leaf = 0;
    if (!RIP(context) || !on_stack(RSP(context), 8)) {
        return 0;
    }
    /* どのイメージの番地でもなければ ImageBase は書かれないので、先に 0 にする。 */
    step->base = 0;
    step->function = RtlLookupFunctionEntry(RIP(context), &step->base, NULL);
    if (!step->function) {
        step->leaf = 1;
    }
    return 1;
}

/*
 * STATUS_UNWIND_CONSOLIDATE の記録の関数 (1 番目の引数) を、行き先の枠の上で呼び、返した番地から続ける (C++ の catch の
 * 本体は、投げた物の残るスタックの上で動く)。関数を呼ぶ間は機械の枠を積み、巻き戻しが行き先の枠へ続くようにする。
 * 枠の不揮発のレジスタは、行き先の CONTEXT の値にしておく。
 */
void consolidate_frames(CONTEXT *context, RECORD *record);
__asm__(".text\n"
        ".def consolidate_frames; .scl 2; .type 32; .endef\n"
        ".seh_proc consolidate_frames\n"
        "consolidate_frames:\n"
        "andq $-16, %rsp\n"
        "pushq $0x2b\n"
        "pushq 0x98(%rcx)\n"
        "movl 0x44(%rcx), %eax\n"
        "pushq %rax\n"
        "pushq $0x33\n"
        "pushq 0xf8(%rcx)\n"
        ".seh_pushframe\n"
        "subq $0x28, %rsp\n.seh_stackalloc 0x28\n"
        ".seh_endprologue\n"
        "movq %rcx, 0x20(%rsp)\n"
        "movq 0x90(%rcx), %rbx\n"
        "movq 0xa0(%rcx), %rbp\n"
        "movq 0xa8(%rcx), %rsi\n"
        "movq 0xb0(%rcx), %rdi\n"
        "movq 0xd8(%rcx), %r12\n"
        "movq 0xe0(%rcx), %r13\n"
        "movq 0xe8(%rcx), %r14\n"
        "movq 0xf0(%rcx), %r15\n"
        "movups 0x200(%rcx), %xmm6\n"
        "movups 0x210(%rcx), %xmm7\n"
        "movups 0x220(%rcx), %xmm8\n"
        "movups 0x230(%rcx), %xmm9\n"
        "movups 0x240(%rcx), %xmm10\n"
        "movups 0x250(%rcx), %xmm11\n"
        "movups 0x260(%rcx), %xmm12\n"
        "movups 0x270(%rcx), %xmm13\n"
        "movups 0x280(%rcx), %xmm14\n"
        "movups 0x290(%rcx), %xmm15\n"
        "movq %rdx, %rcx\n"
        "callq *0x20(%rdx)\n"
        "movq 0x20(%rsp), %rcx\n"
        "movq %rax, 0xf8(%rcx)\n"
        "xorl %edx, %edx\n"
        "callq *__imp_SakeRestoreContext(%rip)\n"
        "int3\n"
        ".seh_endproc\n");

__declspec(dllexport) void RtlRestoreContext(CONTEXT *context, RECORD *record) {
    if (record && record->code == STATUS_UNWIND_CONSOLIDATE && record->count) {
        consolidate_frames(context, record);
    }
    SakeRestoreContext(context, record);
}

static void raise_status(DWORD status) {
    RaiseException(status, EXCEPTION_NONCONTINUABLE, 0, NULL);
}

/* 例外を、呼んだ関数の連なりの言語のハンドラへ配る (RtlDispatchException)。続けるハンドラがあれば真。 */
static int dispatch(RECORD *record, const CONTEXT *context) {
    CONTEXT walk = *context;
    CONTEXT next;
    DISPATCHER dispatcher;
    QWORD nested = 0;
    STEP step;
    int machine = 1;
    while (next_step(&walk, &step)) {
        BYTE *data = NULL;
        QWORD frame = 0, control = RIP(&walk);
        void *handler;
        if (step.leaf) {
            if (!step.base && !machine) {
                break;
            }
            pop_leaf(&walk);
            machine = 0;
            continue;
        }
        machine = step.base + step.function->begin == (QWORD)KiUserExceptionDispatcher;
        next = walk;
        handler = RtlVirtualUnwind(UNW_FLAG_EHANDLER, step.base, control, step.function, &next, &data, &frame, NULL);
        if (!on_stack(frame, 0)) {
            record->flags |= EXCEPTION_STACK_INVALID;
            return 0;
        }
        if (handler) {
            dispatcher = (DISPATCHER){control, step.base, step.function, frame, 0, &next, handler, data, NULL, 0, 0};
            for (;;) {
                int answer = execute_for_exception(record, (void *)frame, (CONTEXT *)context, &dispatcher);
                if (answer == CONTINUE_EXECUTION) {
                    if (record->flags & EXCEPTION_NONCONTINUABLE) {
                        raise_status(STATUS_NONCONTINUABLE_EXCEPTION);
                    }
                    return 1;
                }
                if (answer == CONTINUE_SEARCH) {
                    break;
                }
                if (answer == NESTED_EXCEPTION) {
                    record->flags |= EXCEPTION_NESTED_CALL;
                    if (dispatcher.frame > nested) {
                        nested = dispatcher.frame;
                    }
                    break;
                }
                if (answer != COLLIDED_UNWIND) {
                    raise_status(STATUS_INVALID_DISPOSITION);
                }
                /* 衝突した巻き戻し: `next` は巻き戻しが居た枠の状態になっている。その枠から配送を続ける。 */
                frame = dispatcher.frame;
                walk = next;
                data = NULL;
                handler = RtlVirtualUnwind(UNW_FLAG_EHANDLER, dispatcher.base, dispatcher.control, dispatcher.function, &next, &data, &frame, NULL);
                if (!handler) {
                    break;
                }
                dispatcher.handler = handler;
                dispatcher.data = data;
                dispatcher.context = &next;
            }
        }
        if (nested && frame == nested) {
            record->flags &= ~(DWORD)EXCEPTION_NESTED_CALL;
            nested = 0;
        }
        walk = next;
    }
    return 0;
}

/* どのハンドラも受けない例外: 未処理の例外の関数が続けると答えなければ、プロセスを例外の番号で終える。 */
static void unhandled(RECORD *record, CONTEXT *context) {
    struct {
        RECORD *record;
        CONTEXT *context;
    } pointers = {record, context};
    LONG (*filter)(void *) = SakeTopFilter();
    if (filter && filter(&pointers) == -1) {
        RtlRestoreContext(context, NULL);
    }
    SakeUnhandled(record);
}

__attribute__((used)) void sake_dispatch_exception(RECORD *record, CONTEXT *context) {
    if (dispatch(record, context)) {
        RtlRestoreContext(context, NULL);
    }
    unhandled(record, context);
}

__declspec(dllexport) void RtlUnwindEx(void *target_frame, void *target_ip, RECORD *record, void *value, CONTEXT *context, void *history) {
    CONTEXT current;
    CONTEXT next;
    DISPATCHER dispatcher;
    RECORD local = {STATUS_UNWIND, 0, NULL, NULL, 0, {0}};
    QWORD target = (QWORD)target_frame;
    STEP step;
    int machine = 1;
    (void)context;
    RtlCaptureContext(&current);
    if (!record) {
        local.address = __builtin_return_address(0);
        record = &local;
    }
    record->flags |= EXCEPTION_UNWINDING | (target ? 0 : EXCEPTION_EXIT_UNWIND);
    while (next_step(&current, &step)) {
        BYTE *data = NULL;
        QWORD frame = 0, control = RIP(&current);
        void *handler;
        if (step.leaf) {
            if (!step.base && !machine) {
                break;
            }
            pop_leaf(&current);
            machine = 0;
            continue;
        }
        machine = step.base + step.function->begin == (QWORD)KiUserExceptionDispatcher;
        next = current;
        handler = RtlVirtualUnwind(UNW_FLAG_UHANDLER, step.base, control, step.function, &next, &data, &frame, NULL);
        if (!on_stack(frame, 0)) {
            raise_status(STATUS_BAD_STACK);
        }
        if (target && frame > target) {
            raise_status(STATUS_INVALID_UNWIND_TARGET);
        }
        if (handler) {
            dispatcher = (DISPATCHER){control, step.base, step.function, frame, (QWORD)target_ip, &current, handler, data, history, 0, 0};
            for (;;) {
                int answer;
                if (frame == target) {
                    record->flags |= EXCEPTION_TARGET_UNWIND;
                }
                RAX(&current) = (QWORD)value;
                answer = execute_for_unwind(record, (void *)frame, &current, &dispatcher);
                record->flags &= ~(DWORD)(EXCEPTION_TARGET_UNWIND | EXCEPTION_COLLIDED_UNWIND);
                if (answer == CONTINUE_SEARCH) {
                    break;
                }
                if (answer != COLLIDED_UNWIND) {
                    raise_status(STATUS_INVALID_DISPOSITION);
                }
                /* 衝突した巻き戻し: `current` は越えた巻き戻しが居た枠の状態になっている。そのハンドラを続きから呼ぶ。 */
                record->flags |= EXCEPTION_COLLIDED_UNWIND;
                frame = dispatcher.frame;
                next = current;
                data = NULL;
                RtlVirtualUnwind(UNW_FLAG_UHANDLER, dispatcher.base, dispatcher.control, dispatcher.function, &next, &data, &frame, NULL);
                dispatcher.context = &current;
                dispatcher.target = (QWORD)target_ip;
            }
        }
        if (frame == target) {
            RAX(&current) = (QWORD)value;
            RIP(&current) = (QWORD)target_ip;
            RtlRestoreContext(&current, record);
        }
        current = next;
    }
    /* 行き先の枠が無いか、最後まで巻き戻した (終了の巻き戻し): 未処理の例外と同じ扱い。 */
    SakeUnhandled(record);
}

__declspec(dllexport) void RtlUnwind(void *target_frame, void *target_ip, RECORD *record, void *value) {
    CONTEXT context;
    RtlUnwindEx(target_frame, target_ip, record, value, &context, NULL);
}

typedef struct {
    DWORD count;
    struct {
        DWORD begin;
        DWORD end;
        DWORD handler;
        DWORD jump;
    } scopes[];
} SCOPES;

/* C の __try の言語のハンドラ。表の順 (内側が先) に、例外が起きた所を含む範囲のフィルタか __finally を呼ぶ。 */
__declspec(dllexport) int __C_specific_handler(RECORD *record, void *frame, CONTEXT *context, DISPATCHER *dispatcher) {
    const SCOPES *table = (const SCOPES *)dispatcher->data;
    QWORD base = dispatcher->base;
    DWORD pc = (DWORD)(dispatcher->control - base);
    DWORD i;
    if (!(record->flags & EXCEPTION_UNWIND)) {
        struct {
            RECORD *record;
            CONTEXT *context;
        } pointers = {record, context};
        for (i = dispatcher->scope; i < table->count; i++) {
            LONG verdict = 1;
            if (pc < table->scopes[i].begin || pc >= table->scopes[i].end || !table->scopes[i].jump) {
                continue;
            }
            if (table->scopes[i].handler != 1) {
                verdict = ((LONG(*)(void *, void *))(base + table->scopes[i].handler))(&pointers, frame);
            }
            if (verdict < 0) {
                return CONTINUE_EXECUTION;
            }
            if (verdict > 0) {
                RtlUnwindEx(frame, (void *)(base + table->scopes[i].jump), record, (void *)(QWORD)record->code, dispatcher->context, dispatcher->history);
            }
        }
    } else {
        DWORD target = (DWORD)(dispatcher->target - base);
        for (i = dispatcher->scope; i < table->count; i++) {
            DWORD begin = table->scopes[i].begin, end = table->scopes[i].end, jump = table->scopes[i].jump;
            if (pc < begin || pc >= end) {
                continue;
            }
            /* 行き先を含む範囲と、行き先の __except の範囲より外は、抜けないので呼ばない。 */
            if ((record->flags & EXCEPTION_TARGET_UNWIND) && ((target >= begin && target < end) || (jump && target == jump))) {
                break;
            }
            if (!jump) {
                dispatcher->scope = i + 1;
                ((void (*)(int, void *))(base + table->scopes[i].handler))(1, frame);
            }
        }
    }
    return CONTINUE_SEARCH;
}
