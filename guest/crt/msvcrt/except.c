#include "internal.h"

/* ---- 構造化例外 (_except_handler3・_XcptFilter) ----------------------------------------------- */

/* VC の __try のある関数は、FS:[0] に登録を積む: 前の登録、_except_handler3、段の表、今の段。すぐ上に保った EBP が
 * あり、すぐ下に EXCEPTION_POINTERS の番地 (_exception_info が読む)、その下に関数の本体の ESP がある。段の表の一つは、
 * 外側の段 (-1 は無い)、__except の式 (NULL なら __finally)、__except か __finally の本体。式と本体は EBP を関数の枠に
 * して呼ぶ。 */

/* この DLL の読み込みの設定 (IMAGE_LOAD_CONFIG_DIRECTORY32 の SEHandlerCount まで)。lld-link が .safeseh の印から
 * ハンドラの表を作る。設定が無いと、lld-link は像にハンドラが無い印 (NO_SEH) を付け、この DLL の中の登録は全て拒まれる。 */
typedef struct {
    DWORD size, time_date_stamp;
    unsigned short major, minor;
    DWORD global_flags_clear, global_flags_set, critical_section_timeout, decommit_free_block, decommit_total_free;
    DWORD lock_prefix_table, maximum_allocation, virtual_memory_threshold, process_heap_flags, process_affinity_mask;
    unsigned short csd_version, dependent_load_flags;
    DWORD edit_list, security_cookie, handler_table, handler_count;
} LoadConfig;

extern void *__safe_se_handler_table[];
extern char __safe_se_handler_count;

const LoadConfig _load_config_used = {
    .size = sizeof(LoadConfig),
    .handler_table = (DWORD)__safe_se_handler_table,
    .handler_count = (DWORD)&__safe_se_handler_count,
};

typedef struct {
    int outer;
    int(__cdecl *filter)(void);
    void *body;
} Scope;

typedef struct Registration {
    struct Registration *next;
    void *handler;
} Registration;

typedef struct {
    Registration link;
    const Scope *scopes;
    int level;
    DWORD ebp;
} TryFrame;

#define NO_LEVEL (-1)

/* body を EBP = ebp で呼び、EAX を返す。 */
int __cdecl call_in_frame(void *body, void *ebp);
__asm__(".text\n"
        ".globl _call_in_frame\n"
        "_call_in_frame:\n\t"
        "pushl %ebp\n\t"
        "pushl %ebx\n\t"
        "pushl %esi\n\t"
        "pushl %edi\n\t"
        "movl 20(%esp), %eax\n\t"
        "movl 24(%esp), %ebp\n\t"
        "call *%eax\n\t"
        "popl %edi\n\t"
        "popl %esi\n\t"
        "popl %ebx\n\t"
        "popl %ebp\n\t"
        "ret\n");

/* 登録 target まで巻き戻して戻る。RtlUnwind は EBX・ESI・EDI を保たない (guest/sehseen.h の unwind_to と同じ)。 */
void __cdecl unwind_frames(void *target, ExceptionRecord *record);
__asm__(".text\n"
        ".globl _unwind_frames\n"
        "_unwind_frames:\n\t"
        "pushl %ebp\n\t"
        "movl %esp, %ebp\n\t"
        "pushl %ebx\n\t"
        "pushl %esi\n\t"
        "pushl %edi\n\t"
        "pushl $0\n\t"
        "pushl 12(%ebp)\n\t"
        "pushl $1f\n\t"
        "pushl 8(%ebp)\n\t"
        "calll *__imp__RtlUnwind@16\n"
        "1:\n\t"
        "leal -12(%ebp), %esp\n\t"
        "popl %edi\n\t"
        "popl %esi\n\t"
        "popl %ebx\n\t"
        "popl %ebp\n\t"
        "ret\n");

/* __except の本体へ飛ぶ。本体は EBP から関数の ESP を戻すので、ここでは EBP だけを置く。 */
__attribute__((noreturn)) void __cdecl enter_body(void *body, void *ebp);
__asm__(".text\n"
        ".globl _enter_body\n"
        "_enter_body:\n\t"
        "movl 4(%esp), %eax\n\t"
        "movl 8(%esp), %ebp\n\t"
        "jmpl *%eax\n");

/* 段を抜ける間の登録。__finally の本体の例外を外で受けるときの巻き戻しは、残りの段もここで抜ける。 */
typedef struct {
    Registration link;
    TryFrame *frame;
    int stop;
} Leaving;

static void set_registrations(void *head) {
    __asm__ volatile("movl %0, %%fs:0" : : "r"(head));
}

static void *registrations(void) {
    void *head;
    __asm__ volatile("movl %%fs:0, %0" : "=r"(head));
    return head;
}

static void leave_levels(TryFrame *frame, int stop);

int __cdecl leaving_handler(ExceptionRecord *record, Leaving *leaving, void *context, void *dispatcher) {
    (void)context;
    (void)dispatcher;
    if ((record->flags & EXCEPTION_UNWIND) != 0) {
        leave_levels(leaving->frame, leaving->stop);
    }
    return CONTINUE_SEARCH;
}
__asm__(".safeseh _leaving_handler\n");

/* 段 stop (含まない) まで外へ、__finally の本体を呼びながら抜ける。本体の中の例外が同じ段へ戻らないように、段は呼ぶ前に
 * 外へ移す。 */
static void leave_levels(TryFrame *frame, int stop) {
    Leaving leaving;
    leaving.link.next = (Registration *)registrations();
    leaving.link.handler = (void *)leaving_handler;
    leaving.frame = frame;
    leaving.stop = stop;
    set_registrations(&leaving.link);
    while (frame->level != NO_LEVEL && frame->level != stop) {
        const Scope *scope = &frame->scopes[frame->level];
        frame->level = scope->outer;
        if (scope->filter == NULL) {
            call_in_frame(scope->body, &frame->ebp);
        }
    }
    set_registrations(leaving.link.next);
}

/* C++ の例外の記録が持つ、投げた物を片付ける (cxx.c)。 */
static void destroy_thrown(const ExceptionRecord *record);

int __cdecl _except_handler3(ExceptionRecord *record, TryFrame *frame, void *context, void *dispatcher) {
    ExceptionPointers pointers;
    int level;
    (void)dispatcher;
    if ((record->flags & EXCEPTION_UNWIND) != 0) {
        leave_levels(frame, NO_LEVEL);
        return CONTINUE_SEARCH;
    }
    pointers.record = record;
    pointers.context = context;
    ((ExceptionPointers **)frame)[-1] = &pointers;
    for (level = frame->level; level != NO_LEVEL; level = frame->scopes[level].outer) {
        const Scope *scope = &frame->scopes[level];
        int answer;
        if (scope->filter == NULL) {
            continue;
        }
        answer = call_in_frame((void *)scope->filter, &frame->ebp);
        if (answer < 0) {
            return CONTINUE_EXECUTION;
        }
        if (answer > 0) {
            /* 投げた物は __except が片付け、外側の関数は例外の記録の無い巻き戻しで抜ける。 */
            destroy_thrown(record);
            unwind_frames(frame, NULL);
            leave_levels(frame, level);
            frame->level = scope->outer;
            enter_body(scope->body, &frame->ebp);
        }
    }
    return CONTINUE_SEARCH;
}
__asm__(".safeseh __except_handler3\n");

/* 起動の部品の __except の式: SEH の例外を signal の合図にする。置いた関数が無ければ 0 で、例外は外へ探し続ける。 */

/* 例外の番号と、それを受ける合図の関数を置く所 (ThreadData の actions の番号) と、SIGFPE の二つ目の引数 (float.h の _FPE_*)。 */
static const struct {
    DWORD code;
    int action;
    int detail;
} signalled[] = {
    {0xC0000005u, ACTION_SEGV, 0},      {0xC000001Du, ACTION_ILL, 0},       {0xC0000096u, ACTION_PRIVILEGED, 0},
    {0xC000008Du, ACTION_FPE, 0x82},    {0xC000008Eu, ACTION_FPE, 0x83},    {0xC000008Fu, ACTION_FPE, 0x86},
    {0xC0000090u, ACTION_FPE, 0x81},    {0xC0000091u, ACTION_FPE, 0x84},    {0xC0000092u, ACTION_FPE, 0x8A},
    {0xC0000093u, ACTION_FPE, 0x85},
};

int _XcptFilter(DWORD code, ExceptionPointers *pointers) {
    ThreadData *data = thread_data();
    size_t i;
    for (i = 0; i < sizeof signalled / sizeof signalled[0]; i++) {
        Handler *slot = &data->actions[signalled[i].action];
        Handler action = *slot;
        void *before;
        if (signalled[i].code != code) {
            continue;
        }
        if (action == SIG_DFL) {
            return CONTINUE_SEARCH_FILTER;
        }
        if (action == SIG_IGN) {
            return CONTINUE_EXECUTION_FILTER;
        }
        before = data->pointers;
        data->pointers = pointers;
        *slot = SIG_DFL;
        if (signalled[i].action == ACTION_FPE) {
            ((void(__cdecl *)(int, int))(void *)action)(SIGFPE, signalled[i].detail);
        } else {
            action(signalled[i].action == ACTION_SEGV ? SIGSEGV : SIGILL);
        }
        data->pointers = before;
        return CONTINUE_EXECUTION_FILTER;
    }
    return CONTINUE_SEARCH_FILTER;
}
