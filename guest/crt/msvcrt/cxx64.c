/* ---- x64 の C++ の例外 (_CxxThrowException・__CxxFrameHandler) --------------------------------- */

/* VC の x64 の C++ の例外の形。関数の表 (FunctionInfo) は巻き戻しの情報から指され、表の中の番地はイメージの先頭からの差。
 * 状態 (後始末の表の番号、-1 は後始末の要る物が無い所) は命令の番地から引く。後始末と catch の本体は funclet で、RDX に
 * 関数の枠を受ける。catch の本体は、投げた物の残るスタックの上で呼ぶ: RtlUnwindEx に STATUS_UNWIND_CONSOLIDATE の記録を
 * 渡し、記録の関数が本体を呼んで続ける所を返す。 */

#define STATUS_UNWIND_CONSOLIDATE 0x80000029u
/* 本体を呼ぶ記録の引数の並び (0 番は呼ぶ関数)。 */
enum { CONSOLIDATE_CALL, CONSOLIDATE_BODY, CONSOLIDATE_PARENT, CONSOLIDATE_THROWN, CONSOLIDATE_FRAME, CONSOLIDATE_RAISED, CONSOLIDATE_LOW, CONSOLIDATE_COUNT };

typedef struct {
    DWORD properties;
    DWORD type;
    Place place;
    int size;
    DWORD copy;
} CatchableType;

typedef struct {
    int count;
    DWORD types[1];
} CatchableTypes;

typedef struct {
    DWORD attributes;
    DWORD destroy;
    DWORD forward;
    DWORD types;
} ThrowInfo;

typedef struct {
    DWORD adjectives;
    DWORD type;
    int object;
    DWORD body;
    /* 本体の funclet の枠の中の、関数の枠を保った位置。 */
    int parent;
} Catch;

typedef struct {
    int low;
    int high;
    int catch_high;
    int count;
    DWORD catches;
} Try;

typedef struct {
    DWORD ip;
    int state;
} Address;

typedef struct {
    DWORD magic;
    int states;
    DWORD unwinds;
    DWORD try_count;
    DWORD tries;
    DWORD address_count;
    DWORD addresses;
    int help;
    /* 印が 0x19930521 からある。 */
    DWORD specification;
    /* 印が 0x19930522 からある。 */
    DWORD flags;
} FunctionInfo;

typedef struct {
    DWORD begin;
    DWORD end;
    DWORD unwind;
} RuntimeFunction;

/* DISPATCHER_CONTEXT。 */
typedef struct {
    u64 control;
    u64 base;
    const RuntimeFunction *function;
    u64 frame;
    u64 target;
    void *context;
    void *handler;
    const DWORD *data;
    void *history;
    DWORD scope;
    DWORD fill;
} Dispatcher;

/* 本体が動いている catch。 */
struct Catching {
    struct Catching *outer;
    ExceptionRecord *record;
};

/* catch の本体を例外が抜けた枠は、命令の番地の状態 (try の中) まで後始末を済ませていないので、状態を覚える。 */
struct Resumed {
    struct Resumed *next;
    u64 frame;
    int state;
};

/* 見ている枠の関数。 */
typedef struct {
    const FunctionInfo *info;
    u64 base;
    u64 frame;
    /* 後始末と本体が使う、関数の枠 (funclet の枠では、本体を含む関数の枠)。 */
    u64 parent;
    /* catch の本体の funclet の枠なら、その try。 */
    const Try *within;
} Scope;

IMPORT void *WINAPI RtlPcToFileHeader(const void *pc, void **base);
IMPORT __attribute__((noreturn)) void WINAPI RtlUnwindEx(void *frame, void *target, ExceptionRecord *record, void *value, void *context, void *history);

#define AT(base, rva) ((void *)((base) + (rva)))

void _CxxThrowException(void *object, const ThrowInfo *info) {
    __UINTPTR_TYPE__ arguments[4] = {CXX_MAGIC, (__UINTPTR_TYPE__)object, (__UINTPTR_TYPE__)info, 0};
    if (info != NULL) {
        void *base = NULL;
        RtlPcToFileHeader(info, &base);
        arguments[3] = (__UINTPTR_TYPE__)base;
        if ((info->attributes & THROWN_PURE) != 0) {
            arguments[0] = CXX_PURE_MAGIC;
        }
    }
    RaiseException(CXX_EXCEPTION, EXCEPTION_NONCONTINUABLE, 4, arguments);
}

static int is_cxx(const ExceptionRecord *record) {
    return record->code == CXX_EXCEPTION && record->params == 4 &&
           ((record->info[0] >= CXX_MAGIC && record->info[0] <= CXX_MAGIC_LAST) || record->info[0] == CXX_PURE_MAGIC);
}

static const ThrowInfo *thrown_info(const ExceptionRecord *record) {
    return (const ThrowInfo *)record->info[2];
}

static void destroy_thrown(const ExceptionRecord *record) {
    const ThrowInfo *info = thrown_info(record);
    if (info == NULL || info->destroy == 0) {
        return;
    }
    __try {
        ((void (*)(void *))AT(record->info[3], info->destroy))((void *)record->info[1]);
    } __except (escaped(_exception_code())) {
    }
}

/* catch の本体を抜けた。投げた物は、行き先の catch (`kept`) と外側の catch の物でなければ片付ける。 */
static void leave_catch(struct Catching *catching, const ExceptionRecord *kept) {
    ThreadData *data = thread_data();
    const struct Catching *outer;
    const ExceptionRecord *record = catching->record;
    data->catching = catching->outer;
    data->exception = catching->outer != NULL ? catching->outer->record : NULL;
    if (!is_cxx(record) || (kept != NULL && is_cxx(kept) && kept->info[1] == record->info[1])) {
        return;
    }
    for (outer = catching->outer; outer != NULL; outer = outer->outer) {
        if (is_cxx(outer->record) && outer->record->info[1] == record->info[1]) {
            return;
        }
    }
    destroy_thrown(record);
}

static void *catch_callback(ExceptionRecord *consolidate);

static int is_catch_entry(const ExceptionRecord *record) {
    return record->code == STATUS_UNWIND_CONSOLIDATE && record->params == CONSOLIDATE_COUNT &&
           record->info[CONSOLIDATE_CALL] == (__UINTPTR_TYPE__)catch_callback;
}

/* catch の本体を呼ぶ枠。本体を例外が抜けるとき、catch_escaped が後を片付ける。 */
void *call_body(void *body, u64 parent, struct Catching *catching);
__asm__(".text\n"
        ".def call_body; .scl 2; .type 32; .endef\n"
        ".seh_proc call_body\n"
        "call_body:\n"
        "subq $0x28, %rsp\n.seh_stackalloc 0x28\n"
        ".seh_endprologue\n"
        "movq %r8, 0x20(%rsp)\n"
        "movq %rcx, %rax\n"
        "callq *%rax\n"
        "nop\n"
        "addq $0x28, %rsp\n"
        "retq\n"
        ".seh_handler catch_escaped, @unwind\n"
        ".seh_endproc\n");

__attribute__((used)) static int catch_escaped(ExceptionRecord *record, void *frame, void *context, void *dispatcher) __asm__("catch_escaped");
static int catch_escaped(ExceptionRecord *record, void *frame, void *context, void *dispatcher) {
    (void)context;
    (void)dispatcher;
    if ((record->flags & EXCEPTION_UNWIND) != 0) {
        leave_catch(*(struct Catching **)((char *)frame + 0x20),
                    is_catch_entry(record) ? (const ExceptionRecord *)record->info[CONSOLIDATE_THROWN] : NULL);
    }
    return CONTINUE_SEARCH;
}

static struct Resumed **resumed_at(u64 frame) {
    struct Resumed **at = &thread_data()->resumed;
    while (*at != NULL && (*at)->frame != frame) {
        at = &(*at)->next;
    }
    return at;
}

static void remember(u64 frame, int state) {
    struct Resumed *entry = *resumed_at(frame);
    if (entry == NULL) {
        ThreadData *data = thread_data();
        entry = malloc(sizeof *entry);
        if (entry == NULL) {
            terminate();
        }
        entry->next = data->resumed;
        entry->frame = frame;
        data->resumed = entry;
    }
    entry->state = state;
}

static void forget(u64 frame) {
    struct Resumed **at = resumed_at(frame);
    struct Resumed *entry = *at;
    if (entry != NULL) {
        *at = entry->next;
        free(entry);
    }
}

/* catch の本体を呼び、続ける所を返す (RtlRestoreContext が、行き先の枠の上で呼ぶ)。 */
static void *catch_callback(ExceptionRecord *consolidate) {
    ThreadData *data = thread_data();
    struct Catching catching = {data->catching, (ExceptionRecord *)consolidate->info[CONSOLIDATE_THROWN]};
    void *next;
    data->catching = &catching;
    data->exception = catching.record;
    next = call_body((void *)consolidate->info[CONSOLIDATE_BODY], consolidate->info[CONSOLIDATE_PARENT], &catching);
    leave_catch(&catching, NULL);
    forget(consolidate->info[CONSOLIDATE_FRAME]);
    return next;
}

static int state_at(const Scope *scope, u64 control) {
    const Address *addresses = AT(scope->base, scope->info->addresses);
    DWORD pc = (DWORD)(control - scope->base);
    int state = NO_STATE;
    DWORD i;
    for (i = 0; i < scope->info->address_count && addresses[i].ip <= pc; i++) {
        state = addresses[i].state;
    }
    return state;
}

/* 状態 state から target まで、後始末を呼びながら外へ抜ける。 */
static void unwind_states(const Scope *scope, int state, int target) {
    const Unwind *unwinds = AT(scope->base, scope->info->unwinds);
    while (state != NO_STATE && state != target) {
        const Unwind *unwind;
        if (state < 0 || state >= scope->info->states) {
            terminate();
        }
        unwind = &unwinds[state];
        state = unwind->outer;
        if (unwind->action != 0) {
            __try {
                ((void (*)(void *, u64))AT(scope->base, unwind->action))(NULL, scope->parent);
            } __except (escaped(_exception_code())) {
            }
        }
    }
}

/* 枠の関数が catch の本体の funclet なら、その try と関数の枠を入れる。 */
static void find_funclet(Scope *scope, DWORD begin) {
    const Try *tries = AT(scope->base, scope->info->tries);
    DWORD i;
    int j;
    for (i = 0; i < scope->info->try_count; i++) {
        const Catch *handlers = AT(scope->base, tries[i].catches);
        for (j = 0; j < tries[i].count; j++) {
            if (handlers[j].body == begin) {
                scope->within = &tries[i];
                scope->parent = *(const u64 *)(scope->frame + handlers[j].parent);
                return;
            }
        }
    }
}

/* catch の変数を作る。写す関数が例外を投げれば terminate。 */
static void build_variable(const ExceptionRecord *record, const Scope *scope, const Catch *handler, const CatchableType *type) {
    void *object = (void *)record->info[1];
    void *variable;
    void *copy = type->copy != 0 ? AT(record->info[3], type->copy) : NULL;
    if (handler->type == 0 || handler->object == 0) {
        return;
    }
    variable = AT(scope->parent, handler->object);
    __try {
        if ((handler->adjectives & CATCH_REFERENCE) != 0) {
            *(void **)variable = place_in(object, &type->place);
        } else if ((type->properties & TYPE_SIMPLE) != 0) {
            memcpy(variable, object, (size_t)type->size);
            if (type->size == sizeof(void *) && *(void **)variable != NULL) {
                *(void **)variable = place_in(*(void **)variable, &type->place);
            }
        } else if (copy == NULL) {
            memcpy(variable, place_in(object, &type->place), (size_t)type->size);
        } else if ((type->properties & TYPE_HAS_VIRTUAL_BASE) != 0) {
            /* 仮想基底も作る印の 1 を、写す元の後に渡す。 */
            ((void (*)(void *, void *, int))copy)(variable, place_in(object, &type->place), 1);
        } else {
            ((void (*)(void *, void *))copy)(variable, place_in(object, &type->place));
        }
    } __except (1) {
        terminate();
    }
}

/* 見つけた catch へ入る: この枠まで巻き戻し、記録の関数 catch_callback が本体を呼ぶ。 */
static __attribute__((noreturn)) void enter_catch(ExceptionRecord *raised, ExceptionRecord *thrown, const Scope *scope,
                                                  const Dispatcher *dispatcher, const Try *block, const Catch *handler) {
    ExceptionRecord consolidate;
    memset(&consolidate, 0, sizeof consolidate);
    consolidate.code = STATUS_UNWIND_CONSOLIDATE;
    consolidate.flags = EXCEPTION_NONCONTINUABLE;
    consolidate.params = CONSOLIDATE_COUNT;
    consolidate.info[CONSOLIDATE_CALL] = (__UINTPTR_TYPE__)catch_callback;
    consolidate.info[CONSOLIDATE_BODY] = scope->base + handler->body;
    consolidate.info[CONSOLIDATE_PARENT] = scope->parent;
    consolidate.info[CONSOLIDATE_THROWN] = (__UINTPTR_TYPE__)thrown;
    consolidate.info[CONSOLIDATE_FRAME] = scope->frame;
    consolidate.info[CONSOLIDATE_RAISED] = (__UINTPTR_TYPE__)raised;
    consolidate.info[CONSOLIDATE_LOW] = (__UINTPTR_TYPE__)block->low;
    RtlUnwindEx((void *)scope->frame, (void *)dispatcher->control, &consolidate, NULL, dispatcher->context, dispatcher->history);
}

/* 状態 state を囲む try か。within が NULL でなければ、その catch の本体の中の try だけを見る。 */
static int covers(const Try *block, int state, const Try *within) {
    if (within != NULL && (block->low <= within->high || block->high > within->catch_high)) {
        return 0;
    }
    return block->low <= state && state <= block->high;
}

/* 例外を受ける catch を内側から探し、あれば入る (戻らない)。 */
static void search(ExceptionRecord *raised, const Scope *scope, const Dispatcher *dispatcher, int state) {
    const Try *tries = AT(scope->base, scope->info->tries);
    ExceptionRecord *record = raised;
    DWORD i;
    int cxx;
    if (is_cxx(record) && thrown_info(record) == NULL) {
        /* `throw;`: 受けている例外を投げ直す。 */
        record = thread_data()->exception;
        if (record == NULL) {
            return;
        }
    }
    cxx = is_cxx(record);
    if (!cxx && record->code == BREAKPOINT_EXCEPTION) {
        return;
    }
    for (i = 0; i < scope->info->try_count; i++) {
        const Try *block = &tries[i];
        const Catch *handlers = AT(scope->base, block->catches);
        int j;
        if (!covers(block, state, scope->within)) {
            continue;
        }
        for (j = 0; j < block->count; j++) {
            const Catch *handler = &handlers[j];
            const TypeInfo *wanted = handler->type != 0 ? AT(scope->base, handler->type) : NULL;
            if (cxx) {
                const ThrowInfo *thrown = thrown_info(record);
                const CatchableTypes *types = AT(record->info[3], thrown->types);
                int k;
                for (k = 0; k < types->count; k++) {
                    const CatchableType *type = AT(record->info[3], types->types[k]);
                    const TypeInfo *given = AT(record->info[3], type->type);
                    if (catches(wanted, handler->adjectives, given, type->properties, thrown->attributes)) {
                        build_variable(record, scope, handler, type);
                        enter_catch(raised, record, scope, dispatcher, block, handler);
                    }
                }
            } else if (catches_all(wanted) && (handler->adjectives & CATCH_ONLY_CXX) == 0) {
                enter_catch(raised, record, scope, dispatcher, block, handler);
            }
        }
    }
}

int __CxxFrameHandler(ExceptionRecord *record, u64 frame, void *context, const Dispatcher *dispatcher) {
    Scope scope = {AT(dispatcher->base, *dispatcher->data), dispatcher->base, frame, frame, NULL};
    DWORD magic = scope.info->magic & 0x1FFFFFFFu;
    DWORD code = record->code;
    const struct Resumed *resumed;
    int state;
    (void)context;
    if (magic < CXX_MAGIC || magic > CXX_MAGIC_LAST) {
        terminate();
    }
    if (is_catch_entry(record)) {
        /* 自分の catch への巻き戻しは、受けた例外の番号で扱う。 */
        code = ((const ExceptionRecord *)record->info[CONSOLIDATE_RAISED])->code;
    }
    if (magic >= CXX_MAGIC_LAST && (scope.info->flags & FUNCTION_ONLY_CXX) != 0 && code != CXX_EXCEPTION &&
        code != LONGJUMP_EXCEPTION) {
        return CONTINUE_SEARCH;
    }
    find_funclet(&scope, dispatcher->function->begin);
    resumed = *resumed_at(frame);
    state = resumed != NULL ? resumed->state : state_at(&scope, dispatcher->control);
    if ((record->flags & EXCEPTION_UNWIND) != 0) {
        if ((record->flags & EXCEPTION_TARGET_UNWIND) != 0 && is_catch_entry(record)) {
            const Unwind *unwinds = AT(scope.base, scope.info->unwinds);
            int low = (int)record->info[CONSOLIDATE_LOW];
            unwind_states(&scope, state, low);
            remember(frame, unwinds[low].outer);
        } else {
            forget(frame);
            unwind_states(&scope, state, scope.within != NULL ? scope.within->high + 1 : NO_STATE);
        }
        return CONTINUE_SEARCH;
    }
    if (magic > CXX_MAGIC && scope.info->specification != 0) {
        CrtUnsupported("__CxxFrameHandler", "例外の指定 (throw(型)) を持つ関数");
    }
    search(record, &scope, dispatcher, state);
    return CONTINUE_SEARCH;
}
