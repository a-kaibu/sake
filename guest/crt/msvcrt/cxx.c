#include "internal.h"

/* ---- C++ の例外 (_CxxThrowException・__CxxFrameHandler) ---------------------------------------- */

/* VC の x86 の C++ の例外の形。関数は FS:[0] に登録 (前の登録、ハンドラ、今の状態) を積み、すぐ上に保った EBP、すぐ下に
 * 本体の ESP を持つ。登録のハンドラは関数ごとの短いコードで、EAX に関数の表 (FunctionInfo) を入れて __CxxFrameHandler へ
 * 飛ぶ。状態は後始末の表の番号で、-1 は後始末の要る物が無い所。catch の本体は関数の枠 (EBP) のまま呼ばれ、続ける所を返す。 */

#define CXX_EXCEPTION 0xE06D7363u
#define CXX_MAGIC 0x19930520u
#define CXX_MAGIC_LAST 0x19930522u
#define CXX_PURE_MAGIC 0x01994000u
#define LONGJUMP_EXCEPTION 0x80000026u
#define BREAKPOINT_EXCEPTION 0x80000003u
#define EXCEPTION_NONCONTINUABLE 1u
#define NO_STATE (-1)

/* 型の名札 (type_info)。名前は 0 で終わる飾りつきの名前。 */
typedef struct {
    const void *vftable;
    void *plain_name;
    char name[1];
} TypeInfo;

/* 投げた物の中の、捕まえる型の部分の位置 (物からの差、仮想基底の表の位置、表の中の位置)。 */
typedef struct {
    int offset;
    int table;
    int entry;
} Place;

#define TYPE_SIMPLE 1u
#define TYPE_BY_REFERENCE_ONLY 2u
#define TYPE_HAS_VIRTUAL_BASE 4u
typedef struct {
    DWORD properties;
    const TypeInfo *type;
    Place place;
    int size;
    void *copy;
} CatchableType;

typedef struct {
    int count;
    const CatchableType *types[1];
} CatchableTypes;

/* 投げた物の修飾 (const・volatile・__unaligned) と catch の修飾は同じ番号。 */
#define QUALIFIERS 7u
#define THROWN_PURE 8u
typedef struct {
    DWORD attributes;
    void *destroy;
    void *forward;
    const CatchableTypes *types;
} ThrowInfo;

typedef struct {
    int outer;
    void *action;
} Unwind;

#define CATCH_REFERENCE 8u
#define CATCH_ONLY_CXX 0x40u
typedef struct {
    DWORD adjectives;
    const TypeInfo *type;
    int object;
    void *body;
} Catch;

typedef struct {
    int low;
    int high;
    int catch_high;
    int count;
    const Catch *catches;
} Try;

#define FUNCTION_ONLY_CXX 1u
typedef struct {
    /* 下の 29 ビットが印、上の 3 ビットは他の用途。 */
    DWORD magic;
    int states;
    const Unwind *unwinds;
    DWORD try_count;
    const Try *tries;
    DWORD address_count;
    void *addresses;
    /* 印が 0x19930521 からある。 */
    const void *specification;
    /* 印が 0x19930522 からある。 */
    DWORD flags;
} FunctionInfo;

typedef struct {
    Registration link;
    int state;
    DWORD ebp;
} CxxFrame;

/* catch の本体が動いている間の登録。本体の中で起きた例外を、関数の登録より先に受ける。 */
struct Catching {
    Registration link;
    CxxFrame *frame;
    const FunctionInfo *info;
    const Try *within;
    /* 本体の中の try が書き換える、関数の本体の ESP。 */
    void *esp;
    ExceptionRecord *record;
    struct Catching *outer;
    ExceptionRecord *before;
    /* 本体を呼んだときの ESP (call_body)。 */
    void *called;
};

IMPORT void WINAPI RaiseException(DWORD code, DWORD flags, DWORD count, const DWORD *arguments);

__attribute__((noreturn)) void __cdecl terminate(void) __asm__("?terminate@@YAXXZ");
void __cdecl terminate(void) {
    abort();
}

void __stdcall throw_exception(void *object, const ThrowInfo *info) __asm__("__CxxThrowException@8");
void __stdcall throw_exception(void *object, const ThrowInfo *info) {
    DWORD arguments[3];
    arguments[0] = info != NULL && (info->attributes & THROWN_PURE) != 0 ? CXX_PURE_MAGIC : CXX_MAGIC;
    arguments[1] = (DWORD)object;
    arguments[2] = (DWORD)info;
    RaiseException(CXX_EXCEPTION, EXCEPTION_NONCONTINUABLE, 3, arguments);
}

static int is_cxx(const ExceptionRecord *record) {
    return record->code == CXX_EXCEPTION && record->params == 3 &&
           ((record->info[0] >= CXX_MAGIC && record->info[0] <= CXX_MAGIC_LAST) || record->info[0] == CXX_PURE_MAGIC);
}

static const ThrowInfo *thrown_info(const ExceptionRecord *record) {
    return (const ThrowInfo *)record->info[2];
}

/* `throw;` の記録 (投げた物を持たない)。 */
static int is_rethrow(const ExceptionRecord *record) {
    return is_cxx(record) && thrown_info(record) == NULL;
}

/* thiscall の関数を呼ぶ (C には thiscall の引数の並びが無いので、ECX と積む引数を決めて呼ぶ)。 */
static void call_method(void *method, void *self) {
    ((void(__thiscall *)(void *))method)(self);
}

/* C++ の例外が後始末から漏れたら terminate。他の例外は外へ探し続ける。 */
static int escaped(DWORD code) {
    if (code == CXX_EXCEPTION) {
        terminate();
    }
    return 0;
}

static void destroy_thrown(const ExceptionRecord *record) {
    const ThrowInfo *info;
    if (!is_cxx(record)) {
        return;
    }
    info = thrown_info(record);
    if (info == NULL || info->destroy == NULL) {
        return;
    }
    __try {
        call_method(info->destroy, (void *)record->info[1]);
    } __except (escaped(_exception_code())) {
    }
}

static void *place_in(void *object, const Place *place) {
    char *at = (char *)object + place->offset;
    if (place->table >= 0) {
        const char *table = *(const char *const *)((char *)object + place->table);
        at += place->table + *(const int *)(table + place->entry);
    }
    return at;
}

/* catch (...) か。 */
static int catches_all(const Catch *handler) {
    return handler->type == NULL || handler->type->name[0] == 0;
}

static int same_type(const TypeInfo *a, const TypeInfo *b) {
    const char *p = a->name;
    const char *q = b->name;
    if (a == b) {
        return 1;
    }
    while (*p != 0 && *p == *q) {
        p++;
        q++;
    }
    return *p == *q;
}

static int catches_type(const Catch *handler, const CatchableType *type, const ThrowInfo *info) {
    if (catches_all(handler)) {
        return 1;
    }
    if (!same_type(handler->type, type->type)) {
        return 0;
    }
    if ((type->properties & TYPE_BY_REFERENCE_ONLY) != 0 && (handler->adjectives & CATCH_REFERENCE) == 0) {
        return 0;
    }
    return (info->attributes & QUALIFIERS & ~handler->adjectives) == 0;
}

/* catch の変数を作る。写す関数が例外を投げれば terminate。 */
static void build_variable(const ExceptionRecord *record, CxxFrame *frame, const Catch *handler, const CatchableType *type) {
    void *object = (void *)record->info[1];
    void *variable;
    if (catches_all(handler) || handler->object == 0) {
        return;
    }
    variable = (char *)&frame->ebp + handler->object;
    __try {
        if ((handler->adjectives & CATCH_REFERENCE) != 0) {
            *(void **)variable = place_in(object, &type->place);
        } else if ((type->properties & TYPE_SIMPLE) != 0) {
            memcpy(variable, object, (size_t)type->size);
            if (type->size == sizeof(void *) && *(void **)variable != NULL) {
                *(void **)variable = place_in(*(void **)variable, &type->place);
            }
        } else if (type->copy == NULL) {
            memcpy(variable, place_in(object, &type->place), (size_t)type->size);
        } else if ((type->properties & TYPE_HAS_VIRTUAL_BASE) != 0) {
            /* 仮想基底も作る印の 1 を、写す元の後に渡す。 */
            ((void(__thiscall *)(void *, void *, int))type->copy)(variable, place_in(object, &type->place), 1);
        } else {
            ((void(__thiscall *)(void *, void *))type->copy)(variable, place_in(object, &type->place));
        }
    } __except (1) {
        terminate();
    }
}

/* 状態 target まで、後始末を呼びながら外へ抜ける。状態は呼ぶ前に外へ移す。 */
static void unwind_states(CxxFrame *frame, const FunctionInfo *info, int target) {
    while (frame->state != NO_STATE && frame->state != target) {
        const Unwind *unwind;
        if (frame->state < 0 || frame->state >= info->states) {
            terminate();
        }
        unwind = &info->unwinds[frame->state];
        frame->state = unwind->outer;
        if (unwind->action != NULL) {
            __try {
                call_in_frame(unwind->action, &frame->ebp);
            } __except (escaped(_exception_code())) {
            }
        }
    }
}

static void **body_esp(CxxFrame *frame) {
    return (void **)frame - 1;
}

/* catch の本体の間の印を外す。 */
static void close_catch(struct Catching *catching) {
    ThreadData *data = thread_data();
    *body_esp(catching->frame) = catching->esp;
    data->catching = catching->outer;
    data->exception = catching->before;
}

/* 投げ直しでなく catch の本体を抜けた (続ける所へか、他の例外で)。投げた物は、外側の catch の物でなければ片付ける。 */
static void leave_catch(struct Catching *catching) {
    const struct Catching *outer;
    close_catch(catching);
    if (!is_cxx(catching->record)) {
        return;
    }
    for (outer = catching->outer; outer != NULL; outer = outer->outer) {
        if (is_cxx(outer->record) && outer->record->info[1] == catching->record->info[1]) {
            return;
        }
    }
    destroy_thrown(catching->record);
}

/* catch の本体 body を EBP = ebp で呼び、続ける所を返す。呼ぶ前の ESP を called に置く。abandon_body は、その ESP から、
 * 本体を終えずに NULL を返させる。 */
void *__cdecl call_body(void *body, void *ebp, void **called);
__attribute__((noreturn)) void __cdecl abandon_body(void *called);
__asm__(".text\n"
        ".globl _call_body\n"
        "_call_body:\n\t"
        "pushl %ebp\n\t"
        "pushl %ebx\n\t"
        "pushl %esi\n\t"
        "pushl %edi\n\t"
        "movl 20(%esp), %eax\n\t"
        "movl 24(%esp), %ebp\n\t"
        "movl 28(%esp), %ecx\n\t"
        "movl %esp, (%ecx)\n\t"
        "call *%eax\n"
        "1:\n\t"
        "popl %edi\n\t"
        "popl %esi\n\t"
        "popl %ebx\n\t"
        "popl %ebp\n\t"
        "ret\n"
        ".globl _abandon_body\n"
        "_abandon_body:\n\t"
        "movl 4(%esp), %esp\n\t"
        "xorl %eax, %eax\n\t"
        "jmp 1b\n");

static int handle_exception(ExceptionRecord *record, CxxFrame *frame, const FunctionInfo *info, const Try *within,
                            Registration *mark);

/* catch の本体の間の登録のハンドラ。本体の中で受けなかった投げ直しは、本体の後始末を済ませて本体を終わらせ、受けている
 * 例外を外へ探し続けさせる (enter_catch が戻る)。 */
int __cdecl catching_handler(ExceptionRecord *record, struct Catching *catching, void *context, void *dispatcher) {
    (void)context;
    (void)dispatcher;
    if ((record->flags & EXCEPTION_UNWIND) != 0) {
        leave_catch(catching);
        return CONTINUE_SEARCH;
    }
    handle_exception(record, catching->frame, catching->info, catching->within, &catching->link);
    if (is_rethrow(record)) {
        unwind_frames(&catching->link, record);
        unwind_states(catching->frame, catching->info, catching->within->high + 1);
        abandon_body(catching->called);
    }
    return CONTINUE_SEARCH;
}
__asm__(".safeseh _catching_handler\n");

/* 続ける所へ、関数の本体の ESP と EBP で飛ぶ。 */
__attribute__((noreturn)) void __cdecl continue_at(void *address, void *esp, void *ebp);
__asm__(".text\n"
        ".globl _continue_at\n"
        "_continue_at:\n\t"
        "movl 4(%esp), %eax\n\t"
        "movl 12(%esp), %ebp\n\t"
        "movl 8(%esp), %esp\n\t"
        "jmpl *%eax\n");

/* 見つけた catch へ入る。mark は巻き戻す行き先の登録 (関数の登録か、外側の catch の本体の間の登録)。本体が投げ直したときだけ
 * 戻り、例外は外へ探し続ける。 */
static void enter_catch(ExceptionRecord *record, CxxFrame *frame, const FunctionInfo *info, const Try *block,
                        const Catch *handler, const CatchableType *type, ExceptionRecord *raised, Registration *mark) {
    struct Catching catching;
    ThreadData *data;
    void *next;
    if (type != NULL) {
        build_variable(record, frame, handler, type);
    }
    unwind_frames(mark, raised);
    raised->flags &= ~EXCEPTION_UNWINDING;
    unwind_states(frame, info, block->low);
    frame->state = block->high + 1;

    data = thread_data();
    catching.link.next = (Registration *)registrations();
    catching.link.handler = (void *)catching_handler;
    catching.frame = frame;
    catching.info = info;
    catching.within = block;
    catching.esp = *body_esp(frame);
    catching.record = record;
    catching.outer = data->catching;
    catching.before = data->exception;
    data->catching = &catching;
    data->exception = record;
    set_registrations(&catching.link);
    next = call_body(handler->body, &frame->ebp, &catching.called);
    set_registrations(catching.link.next);
    if (next == NULL) {
        close_catch(&catching);
        return;
    }
    leave_catch(&catching);
    continue_at(next, *body_esp(frame), &frame->ebp);
}

/* 状態 state を囲む try か。within が NULL でなければ、その catch の本体の中の try だけを見る。 */
static int covers(const Try *block, int state, const Try *within) {
    if (within != NULL && (block->low <= within->high || block->high > within->catch_high)) {
        return 0;
    }
    return block->low <= state && state <= block->high;
}

/* 例外を受ける catch を内側から探し、あれば入る。どれも受けないか、受けた catch が投げ直せば戻る。 */
static int handle_exception(ExceptionRecord *record, CxxFrame *frame, const FunctionInfo *info, const Try *within,
                            Registration *mark) {
    ExceptionRecord *raised = record;
    DWORD i;
    int cxx;
    if (is_rethrow(record)) {
        ThreadData *data = thread_data();
        if (data->exception == NULL) {
            return CONTINUE_SEARCH;
        }
        record = data->exception;
    }
    cxx = is_cxx(record);
    if (!cxx && record->code == BREAKPOINT_EXCEPTION) {
        return CONTINUE_SEARCH;
    }
    for (i = 0; i < info->try_count; i++) {
        const Try *block = &info->tries[i];
        int j;
        if (!covers(block, frame->state, within)) {
            continue;
        }
        for (j = 0; j < block->count; j++) {
            const Catch *handler = &block->catches[j];
            if (cxx) {
                const ThrowInfo *thrown = thrown_info(record);
                int k;
                for (k = 0; k < thrown->types->count; k++) {
                    if (catches_type(handler, thrown->types->types[k], thrown)) {
                        enter_catch(record, frame, info, block, handler, thrown->types->types[k], raised, mark);
                    }
                }
            } else if (catches_all(handler) && (handler->adjectives & CATCH_ONLY_CXX) == 0) {
                enter_catch(record, frame, info, block, handler, NULL, raised, mark);
            }
        }
    }
    return CONTINUE_SEARCH;
}

int __cdecl cxx_frame_handler(const FunctionInfo *info, ExceptionRecord *record, CxxFrame *frame) {
    DWORD magic = info->magic & 0x1FFFFFFFu;
    if (magic < CXX_MAGIC || magic > CXX_MAGIC_LAST) {
        terminate();
    }
    if (magic >= CXX_MAGIC_LAST && (info->flags & FUNCTION_ONLY_CXX) != 0 && record->code != CXX_EXCEPTION &&
        record->code != LONGJUMP_EXCEPTION) {
        return CONTINUE_SEARCH;
    }
    if ((record->flags & EXCEPTION_UNWIND) != 0) {
        unwind_states(frame, info, NO_STATE);
        return CONTINUE_SEARCH;
    }
    if (magic > CXX_MAGIC && info->specification != NULL) {
        CrtUnsupported("__CxxFrameHandler", "例外の指定 (throw(型)) を持つ関数");
    }
    return handle_exception(record, frame, info, NULL, &frame->link);
}

/* 登録のハンドラは EAX の関数の表と、cdecl の四つの引数 (記録、登録、CONTEXT、配送の文脈) で飛んでくる。 */
__asm__(".text\n"
        ".globl ___CxxFrameHandler\n"
        "___CxxFrameHandler:\n\t"
        "cld\n\t"
        "pushl 8(%esp)\n\t"
        "pushl 8(%esp)\n\t"
        "pushl %eax\n\t"
        "call _cxx_frame_handler\n\t"
        "addl $12, %esp\n\t"
        "ret\n"
        ".safeseh ___CxxFrameHandler\n");

/* ---- 型の名札と、純粋仮想関数 ------------------------------------------------------------------ */

/* type_info の仮想関数の表 (片付けて、印があれば解放する関数)。 */
static void *__thiscall type_info_delete(TypeInfo *self, unsigned int flags);
static const void *const type_info_table[1] = {(const void *)type_info_delete};

/* type_info::name が作った名前 (無ければ NULL) を解放する。 */
void __thiscall type_info_destroy(TypeInfo *self) __asm__("??1type_info@@UAE@XZ");
void __thiscall type_info_destroy(TypeInfo *self) {
    self->vftable = type_info_table;
    free(self->plain_name);
}

static void *__thiscall type_info_delete(TypeInfo *self, unsigned int flags) {
    type_info_destroy(self);
    if ((flags & 1u) != 0) {
        free(self);
    }
    return self;
}

#define PURE_CALL_EXCEPTION 0xC0000002u

int _purecall(void) {
    RaiseException(PURE_CALL_EXCEPTION, EXCEPTION_NONCONTINUABLE, 0, NULL);
    return 0;
}
