/*
 * 例外のハンドラが呼ばれたときのレジスタとスタック (guest/seh.h)。体験版 9ecfad46086a の Borland C++ のランタイムの
 * ハンドラは枠を作らず、EBP が指す呼び出し元 (ntdll の ExecuteHandler) の枠から引数を読む。
 *
 * 例外の配送と巻き戻しで、EBP と ESP の差、EBP の上の語が四つの引数とハンドラか、EBP の下の語が入れ子の登録か、
 * EBX・ESI・EDI・EAX・ECX・EDX・方向のフラグを書く。アドレスは他の値との差か等しいかで書く。
 */
#include "sehseen.h"

/* ハンドラが見た EDI、ESI、EBP、ESP (戻り先を指す)、EBX、EDX、ECX、EAX の順 (pushal)、EFLAGS。 */
static DWORD regs[9];
static DWORD above[8];
static DWORD below[3];
static DWORD given[5];
static DWORD first;

/* 見たレジスタを regs へ写してから inspect へ移る。 */
int __cdecl bare(ExceptionRecord *record, Registration *frame, Context *context, void *dispatcher);
__asm__(".text\n"
        ".globl _bare\n"
        "_bare:\n\t"
        "pushal\n\t"
        "pushfl\n\t"
        "popl %eax\n\t"
        "cld\n\t"
        "movl %eax, _bare_flags\n\t"
        "movl %esp, %esi\n\t"
        "movl $_bare_regs, %edi\n\t"
        "movl $8, %ecx\n\t"
        "rep movsl\n\t"
        "popal\n\t"
        "jmp _inspect\n"
        ".data\n"
        ".globl _bare_regs\n"
        "_bare_regs: .fill 8, 4, 0\n"
        ".globl _bare_flags\n"
        "_bare_flags: .long 0\n"
        ".text\n");
extern DWORD bare_regs[8];
extern DWORD bare_flags;

static void show(const char *what, Registration *frame) {
    DWORD i;
    DWORD esp = regs[3];
    put(what);
    put(":\r\n");
    line("  ebp-esp", regs[2] - esp);
    for (i = 1; i < 5; i++) {
        line("  arg", above[i + 1] == given[i]);
    }
    line("  handler", above[6] == (DWORD)bare);
    line("  return", above[1] == given[0]);
    line("  nested.handler-frame", below[2] == (DWORD)frame);
    line("  nested.next", below[0] == (DWORD)frame);
    line("  nested.head", (DWORD)head() == regs[2] - 12);
    line("  saved.inside", above[0] > regs[2] && above[0] < given[3]);
    line("  ebx", regs[4]);
    line("  esi", regs[1]);
    line("  edi", regs[0]);
    line("  eax", regs[7]);
    line("  ecx.handler", regs[6] == (DWORD)bare);
    line("  edx.nested", regs[5] == below[1]);
    line("  direction", regs[8] & 0x400);
}

int __cdecl inspect(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    DWORD i;
    DWORD *ebp;
    for (i = 0; i < 8; i++) {
        regs[i] = bare_regs[i];
    }
    regs[8] = bare_flags;
    /* pushal の前の ESP は、戻り先を指す。 */
    ebp = (DWORD *)regs[2];
    for (i = 0; i < 8; i++) {
        above[i] = ebp[i];
    }
    for (i = 0; i < 3; i++) {
        below[i] = ebp[(int)i - 3];
    }
    for (i = 0; i < 5; i++) {
        given[i] = ((DWORD *)regs[3])[i];
    }
    line("flags", record->flags);
    show((record->flags & 6) != 0 ? "unwind" : "dispatch", frame);
    if ((record->flags & 6) != 0) {
        return CONTINUE_SEARCH;
    }
    first++;
    (void)ctx;
    (void)dispatcher;
    return CONTINUE_SEARCH;
}

static int __cdecl outer(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)ctx;
    (void)dispatcher;
    if ((record->flags & 6) != 0) {
        return CONTINUE_SEARCH;
    }
    line("unwound", unwind_to(frame, record, 7));
    resume_at(frame);
}

static __attribute__((noinline)) void do_read(void) {
    DWORD value;
    __asm__ volatile("std\n\tmovl 0x10, %0\n\tcld" : "=r"(value) : : "memory");
    line("after.read", value);
}

static __attribute__((noinline)) void do_raise(void) {
    RaiseException(0xe0000001u, 0, 0, NULL);
    line("after.raise", 0);
}

static void (*inner)(void);

static __attribute__((noinline)) void nested(void) {
    Registration frame;
    line("inner", attempt(&frame, bare, inner));
}

void entry(void) {
    Registration frame;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sehframe: start\r\n");
    inner = do_read;
    line("read", attempt(&frame, outer, nested));
    inner = do_raise;
    line("raise", attempt(&frame, outer, nested));
    line("calls", first);
    put("sehframe: exit\r\n");
    ExitProcess(42);
}
