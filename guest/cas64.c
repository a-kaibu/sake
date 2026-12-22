/*
 * CMPXCHG8B (0F C7 /1) の縦断シナリオ。Unity 5.6 (体験版 35b2) のアトミックな数え (`lock cmpxchg8b [edi]`) が使う命令を
 * 実行できるメモリへ置き、決めたレジスタで一つ実行して、例外 (番号・読み書きの別・置き場の先頭からの番地)、EDX:EAX、
 * EFLAGS の状態のビット、比べた 64 ビットの場所の値を書く:
 *
 * - EDX:EAX が場所の値と等しい・下位だけ違う・上位だけ違う。LOCK の有無、効かない接頭辞 0x66。
 * - 変わるフラグは ZF だけ (前の状態のビットが全て立つ・全て下りる)。
 * - 8 の倍数でない番地と、二つのページをまたぐ番地。
 * - 読み出しだけのページと確保していないページ: 値が違って書き換えないときも書き込みの失敗。
 * - レジスタの形は定義されていない命令。
 */
#include "seh.h"

IMPORT LPVOID WINAPI VirtualAlloc(LPVOID address, SIZE_T size, DWORD type, DWORD protect);
IMPORT BOOL WINAPI VirtualProtect(LPVOID address, SIZE_T size, DWORD protect, DWORD *old);

#define PAGE_READONLY 0x02u
#define PAGE_READWRITE 0x04u
#define PAGE_EXECUTE_READWRITE 0x40u
#define PAGE 0x1000u
/* 置き場は読み書きの 2 ページ、読み出しだけの 1 ページ、確保していない 1 ページの順。 */
#define READ_ONLY (2 * PAGE)
#define ABSENT (3 * PAGE)

#define LOW 0x55667788u
#define HIGH 0x11223344u
/* CF・PF・AF・ZF・SF・OF と、見せるときに足す DF。 */
#define STATUS 0x8D5u
#define SHOWN (STATUS | 0x400u)

/* 命令の前後のレジスタ (PUSHAD の順、ESP の欄は使わない) と EFLAGS。 */
typedef struct {
    DWORD eax, ecx, edx, ebx, esp, ebp, esi, edi, eflags;
} Regs;

typedef struct {
    const char *name;
    DWORD at;
    DWORD low, high;
    DWORD flags;
    DWORD len;
    unsigned char code[4];
} Case;

static const Case cases[] = {
    {"equal", 0x10, LOW, HIGH, 0, 3, {0x0F, 0xC7, 0x0F}},
    {"equal.lock", 0x10, LOW, HIGH, 0, 4, {0xF0, 0x0F, 0xC7, 0x0F}},
    {"equal.flags", 0x10, LOW, HIGH, STATUS, 4, {0xF0, 0x0F, 0xC7, 0x0F}},
    {"equal.o16", 0x10, LOW, HIGH, 0, 4, {0x66, 0x0F, 0xC7, 0x0F}},
    {"low", 0x10, LOW + 1, HIGH, 0, 4, {0xF0, 0x0F, 0xC7, 0x0F}},
    {"low.flags", 0x10, LOW + 1, HIGH, STATUS, 4, {0xF0, 0x0F, 0xC7, 0x0F}},
    {"high", 0x10, LOW, HIGH + 1, 0, 3, {0x0F, 0xC7, 0x0F}},
    {"high.o16", 0x10, LOW, HIGH ^ 0x80000000u, STATUS, 4, {0x66, 0x0F, 0xC7, 0x0F}},
    {"odd.equal", 0x23, LOW, HIGH, 0, 3, {0x0F, 0xC7, 0x0F}},
    {"odd.low", 0x23, 0, HIGH, 0, 3, {0x0F, 0xC7, 0x0F}},
    {"across.equal", PAGE - 3, LOW, HIGH, 0, 3, {0x0F, 0xC7, 0x0F}},
    {"across.low", PAGE - 3, 0, HIGH, 0, 3, {0x0F, 0xC7, 0x0F}},
    {"readonly.equal", READ_ONLY + 0x10, LOW, HIGH, STATUS, 3, {0x0F, 0xC7, 0x0F}},
    {"readonly.low", READ_ONLY + 0x10, 0, HIGH, 0, 4, {0xF0, 0x0F, 0xC7, 0x0F}},
    {"into.readonly", READ_ONLY - 4, 0, HIGH, 0, 3, {0x0F, 0xC7, 0x0F}},
    {"absent", ABSENT + 0x10, LOW, HIGH, 0, 3, {0x0F, 0xC7, 0x0F}},
    {"absent.lock", ABSENT + 0x10, 0, 0, STATUS, 4, {0xF0, 0x0F, 0xC7, 0x0F}},
    {"register", 0x10, LOW, HIGH, 0, 3, {0x0F, 0xC7, 0xC9}},
    {"register.lock", 0x10, LOW, HIGH, 0, 4, {0xF0, 0x0F, 0xC7, 0xC9}},
};

/* run_code が呼ぶ命令の場所。 */
LPVOID code_at;

/*
 * Regs のレジスタを入れて code_at を呼び、戻った (または例外のハンドラが続きを最後の RET にした) ときの
 * レジスタと EFLAGS を Regs へ戻す。EBX・ESI・EDI・EBP は保つ。
 */
void __cdecl run_code(Regs *regs);
__asm__(".text\n"
        ".globl _run_code\n"
        "_run_code:\n\t"
        "pushal\n\t"
        "movl 36(%esp), %eax\n\t"
        "pushl %eax\n\t"
        "pushl 32(%eax)\n\t"
        "popfl\n\t"
        "movl 4(%eax), %ecx\n\t"
        "movl 8(%eax), %edx\n\t"
        "movl 12(%eax), %ebx\n\t"
        "movl 20(%eax), %ebp\n\t"
        "movl 24(%eax), %esi\n\t"
        "movl 28(%eax), %edi\n\t"
        "movl 0(%eax), %eax\n\t"
        "call *_code_at\n\t"
        "pushfl\n\t"
        "cld\n\t"
        "xchgl %eax, 4(%esp)\n\t"
        "movl %ecx, 4(%eax)\n\t"
        "movl %edx, 8(%eax)\n\t"
        "movl %ebx, 12(%eax)\n\t"
        "movl %ebp, 20(%eax)\n\t"
        "movl %esi, 24(%eax)\n\t"
        "movl %edi, 28(%eax)\n\t"
        "popl 32(%eax)\n\t"
        "popl 0(%eax)\n\t"
        "popal\n\t"
        "ret\n");

/* 例外が起きたか、その番号と引数 (読み書きの別、番地)、続ける番地 (命令の後の RET)。 */
static DWORD faulted, fault_code, fault_kind, fault_addr, resume;

static int __cdecl on_fault(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)frame;
    (void)dispatcher;
    faulted = 1;
    fault_code = record->code;
    fault_kind = record->params > 0 ? record->info[0] : 0;
    fault_addr = record->params > 1 ? record->info[1] : 0;
    ctx->eip = resume;
    return CONTINUE_EXECUTION;
}

static void put_cell(volatile unsigned char *cell) {
    static const unsigned char pattern[8] = {0x88, 0x77, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11};
    DWORD i;
    for (i = 0; i < 8; i++) {
        cell[i] = pattern[i];
    }
}

static DWORD word(const volatile unsigned char *at) {
    return (DWORD)at[0] | (DWORD)at[1] << 8 | (DWORD)at[2] << 16 | (DWORD)at[3] << 24;
}

static void show(const Case *c, const Regs *regs, const unsigned char *room) {
    put(c->name);
    put(" fault=");
    put_hex(faulted ? fault_code : 0);
    if (fault_code == 0xC0000005u) {
        put(" kind=");
        put_hex(fault_kind);
        put(" at=");
        put_hex(fault_addr - (DWORD)room);
    }
    put(" edx=");
    put_hex(regs->edx);
    put(" eax=");
    put_hex(regs->eax);
    put(" flags=");
    put_hex(regs->eflags & SHOWN);
    if (c->at < ABSENT) {
        put(" high=");
        put_hex(word(room + c->at + 4));
        put(" low=");
        put_hex(word(room + c->at));
    }
    put("\r\n");
}

void entry(void) {
    Registration frame;
    unsigned char *code, *room;
    DWORD at, old;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("cas64: start\r\n");
    code = (unsigned char *)VirtualAlloc(NULL, PAGE, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE);
    room = (unsigned char *)VirtualAlloc(NULL, ABSENT + PAGE, MEM_RESERVE, PAGE_READWRITE);
    VirtualAlloc(room, ABSENT, MEM_COMMIT, PAGE_READWRITE);
    code_at = code;
    frame.next = head();
    frame.handler = (void *)on_fault;
    set_head(&frame);
    for (at = 0; at < sizeof cases / sizeof cases[0]; at++) {
        const Case *c = &cases[at];
        Regs regs = {0, 0, 0, 0, 0, 0, 0, 0, 0x202u};
        DWORD i;
        for (i = 0; i < c->len; i++) {
            code[i] = c->code[i];
        }
        code[c->len] = 0xC3;
        resume = (DWORD)code + c->len;
        faulted = 0;
        fault_code = 0;
        fault_kind = 0;
        fault_addr = 0;
        if (c->at < ABSENT) {
            VirtualProtect(room + READ_ONLY, PAGE, PAGE_READWRITE, &old);
            put_cell(room + c->at);
            VirtualProtect(room + READ_ONLY, PAGE, PAGE_READONLY, &old);
        }
        regs.eax = c->low;
        regs.edx = c->high;
        regs.ebx = 0xBBBBBBBBu;
        regs.ecx = 0xCCCCCCCCu;
        regs.edi = (DWORD)(room + c->at);
        regs.eflags |= c->flags;
        run_code(&regs);
        show(c, &regs, room);
    }
    set_head(frame.next);
    put("cas64: exit\r\n");
    ExitProcess(42);
}
