// `_Unwind_*` の振る舞い: 例外を投げて後始末と捕捉の着地へ移る、捕まえ手の無い投げ、枠をたどる、例外を消す。
typedef unsigned long word;

typedef struct Exception {
    word class_;
    void (*cleanup)(int, struct Exception *);
    word private_1;
    word private_2;
} Exception;

extern int printf(const char *, ...);
extern int _Unwind_RaiseException(Exception *);
extern void _Unwind_Resume(Exception *);
extern void _Unwind_DeleteException(Exception *);
extern int _Unwind_Backtrace(int (*)(void *, void *), void *);
extern word _Unwind_GetIP(void *);
extern word _Unwind_GetIPInfo(void *, int *);
extern word _Unwind_GetCFA(void *);
extern word _Unwind_GetRegionStart(void *);
extern const int *_Unwind_GetLanguageSpecificData(void *);
extern word _Unwind_GetGR(void *, int);
extern void _Unwind_SetGR(void *, int, word);
extern void _Unwind_SetIP(void *, word);

static Exception thrown;

// LSDA は { 呼び出しの戻り先, 着地, 種類 (1 は捕捉、0 は後始末) } で、番地は関数の始まりからの距離
int personality(int version, int actions, word class_, Exception *exception, void *context) {
    const int *data = _Unwind_GetLanguageSpecificData(context);
    word start = _Unwind_GetRegionStart(context);
    int before = 7;
    word ip = _Unwind_GetIPInfo(context, &before);
    printf("personality %d %d %lx %d %lx %d %d\n", version, actions, class_, ip == _Unwind_GetIP(context), ip - start, data[2], before);
    if (ip - start != (word)data[0]) return 8;
    if (actions & 1) return data[2] ? 6 : 8;
    if (data[2] && !(actions & 4)) return 8;
    _Unwind_SetGR(context, 0, (word)exception);
    _Unwind_SetGR(context, 1, 42);
    printf("set %d %lu\n", _Unwind_GetGR(context, 0) == (word)exception, _Unwind_GetGR(context, 1));
    _Unwind_SetIP(context, start + data[1]);
    return 7;
}

void landed(Exception *exception, word selector, word kept) {
    printf("landed %d %lu %lx\n", exception == &thrown, selector, kept);
}

void cleaned(Exception *exception, word selector, word kept) {
    printf("cleaned %d %lu %lx\n", exception == &thrown, selector, kept);
}

void after(word kept, int reason) {
    printf("returned %d %lx\n", reason, kept);
}

int thrower(void) {
    thrown.class_ = 0x53414b4554455354;
    thrown.cleanup = 0;
    int reason = _Unwind_RaiseException(&thrown);
    return reason;
}

// `guarded` は捕捉し、`cleaning` は後始末をして巻き戻しを続ける。どちらも RBX に自分の値を置く
extern void guarded(void);
extern void cleaning(void);
__asm__(
    ".text\n"
    ".globl _guarded\n"
    ".p2align 4\n"
    "_guarded:\n"
    ".cfi_startproc\n"
    ".cfi_personality 155, _personality\n"
    ".cfi_lsda 16, catch_table\n"
    "pushq %rbp\n"
    ".cfi_def_cfa_offset 16\n"
    ".cfi_offset %rbp, -16\n"
    "movq %rsp, %rbp\n"
    ".cfi_def_cfa_register %rbp\n"
    "pushq %rbx\n"
    "subq $8, %rsp\n"
    ".cfi_offset %rbx, -24\n"
    "movq $0x1111, %rbx\n"
    "callq _cleaning\n"
    "Lguarded_call:\n"
    "jmp Lguarded_end\n"
    "Lguarded_pad:\n"
    "movq %rax, %rdi\n"
    "movq %rdx, %rsi\n"
    "movq %rbx, %rdx\n"
    "callq _landed\n"
    "Lguarded_end:\n"
    "addq $8, %rsp\n"
    "popq %rbx\n"
    "popq %rbp\n"
    "retq\n"
    ".cfi_endproc\n"
    ".globl _cleaning\n"
    ".p2align 4\n"
    "_cleaning:\n"
    ".cfi_startproc\n"
    ".cfi_personality 155, _personality\n"
    ".cfi_lsda 16, clean_table\n"
    "pushq %rbp\n"
    ".cfi_def_cfa_offset 16\n"
    ".cfi_offset %rbp, -16\n"
    "movq %rsp, %rbp\n"
    ".cfi_def_cfa_register %rbp\n"
    "pushq %rbx\n"
    "pushq %r12\n"
    ".cfi_offset %rbx, -24\n"
    ".cfi_offset %r12, -32\n"
    "movq $0x2222, %rbx\n"
    "callq _thrower\n"
    "Lclean_call:\n"
    "movq %rbx, %rdi\n"
    "movl %eax, %esi\n"
    "callq _after\n"
    "jmp Lclean_end\n"
    "Lclean_pad:\n"
    "movq %rax, %r12\n"
    "movq %rax, %rdi\n"
    "movq %rdx, %rsi\n"
    "movq %rbx, %rdx\n"
    "callq _cleaned\n"
    "movq %r12, %rdi\n"
    "callq __Unwind_Resume\n"
    "Lclean_end:\n"
    "popq %r12\n"
    "popq %rbx\n"
    "popq %rbp\n"
    "retq\n"
    ".cfi_endproc\n"
    ".section __TEXT,__gcc_except_tab\n"
    ".p2align 2\n"
    "catch_table:\n"
    ".long Lguarded_call - _guarded, Lguarded_pad - _guarded, 1\n"
    "clean_table:\n"
    ".long Lclean_call - _cleaning, Lclean_pad - _cleaning, 0\n"
    ".text\n");

static int frames;

static int count(void *context, void *argument) {
    word start = _Unwind_GetRegionStart(context);
    frames += 1;
    printf("frame %d %d %d\n", frames, start == (word)argument, _Unwind_GetCFA(context) != 0);
    return start == (word)argument ? 4 : 0;
}

static int walk_all(void *context, void *argument) {
    (void)context;
    (void)argument;
    return 0;
}

__attribute__((noinline)) static void traced(word until) {
    int reason = _Unwind_Backtrace(count, (void *)until);
    printf("backtrace %d %d\n", reason, frames);
}

static void discarded(int reason, Exception *exception) {
    printf("discarded %d %d\n", reason, exception == &thrown);
}

int main(void) {
    guarded();
    printf("raised %d\n", thrower());
    cleaning();
    traced((word)main);
    printf("walked %d\n", _Unwind_Backtrace(walk_all, 0));
    thrown.cleanup = discarded;
    _Unwind_DeleteException(&thrown);
    thrown.cleanup = 0;
    _Unwind_DeleteException(&thrown);
    printf("done\n");
    return 0;
}
