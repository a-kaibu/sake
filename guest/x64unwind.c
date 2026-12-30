/*
 * x64 のスタックの巻き戻しの縦断シナリオ (RtlCaptureContext・RtlRestoreContext・RtlLookupFunctionEntry・
 * RtlVirtualUnwind・RtlPcToFileHeader)。
 *
 * - 取った CONTEXT へ二度戻る。
 * - 保存するレジスタと XMM6 を退避して書き換える関数を二段呼び、いちばん内側から入口の関数まで巻き戻して、各段の
 *   関数・枠・言語のハンドラ・戻った保存レジスタを書く。
 * - 表に載らない葉の関数と、イメージの外の番地を引く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned long long QWORD;

typedef struct {
    DWORD start;
    DWORD end;
    DWORD unwind;
} FUNCTION;

IMPORT void *WINAPI GetModuleHandleA(const char *name);
IMPORT void WINAPI RtlCaptureContext(unsigned char *context);
IMPORT void WINAPI RtlRestoreContext(unsigned char *context, void *record);
IMPORT FUNCTION *WINAPI RtlLookupFunctionEntry(QWORD pc, QWORD *base, void *history);
IMPORT QWORD WINAPI RtlVirtualUnwind(DWORD type, QWORD base, QWORD pc, FUNCTION *function, unsigned char *context, void **data, QWORD *frame, void *pointers);
IMPORT void *WINAPI RtlPcToFileHeader(void *pc, void **base);

/* CONTEXT の欄の位置。 */
#define CONTEXT_BYTES 0x4D0
#define FLAGS 0x30
#define MXCSR 0x34
#define SEG_CS 0x38
#define RBX 0x90
#define RSP 0x98
#define RBP 0xA0
#define RSI 0xA8
#define RIP 0xF8
#define XMM6 0x200

/* rbx・rsi・XMM6 を自分の値にしてから `framed` を呼ぶ関数と、その中で違う値にしてから `inner` を呼ぶ関数。 */
void outer(void (*inner)(void));
void framed(void (*inner)(void));
void leaf(void);
__asm__(".text\n"
        ".def framed; .scl 2; .type 32; .endef\n"
        ".seh_proc framed\n"
        "framed:\n"
        "pushq %rbp\n.seh_pushreg %rbp\n"
        "pushq %rbx\n.seh_pushreg %rbx\n"
        "pushq %rsi\n.seh_pushreg %rsi\n"
        "subq $0x40, %rsp\n.seh_stackalloc 0x40\n"
        "movaps %xmm6, 0x20(%rsp)\n.seh_savexmm %xmm6, 0x20\n"
        ".seh_endprologue\n"
        "movq $0x2222, %rbx\n"
        "movq $0x3333, %rsi\n"
        "xorps %xmm6, %xmm6\n"
        "callq *%rcx\n"
        "nop\n"
        "movaps 0x20(%rsp), %xmm6\n"
        "addq $0x40, %rsp\n"
        "popq %rsi\n"
        "popq %rbx\n"
        "popq %rbp\n"
        "retq\n"
        ".seh_handler handled, @except, @unwind\n"
        ".seh_handlerdata\n"
        ".long 0x1234\n"
        ".text\n"
        ".seh_endproc\n"
        ".def outer; .scl 2; .type 32; .endef\n"
        ".seh_proc outer\n"
        "outer:\n"
        "pushq %rbx\n.seh_pushreg %rbx\n"
        "pushq %rsi\n.seh_pushreg %rsi\n"
        "subq $0x48, %rsp\n.seh_stackalloc 0x48\n"
        "movaps %xmm6, 0x30(%rsp)\n.seh_savexmm %xmm6, 0x30\n"
        ".seh_endprologue\n"
        "movq $0x1111, %rbx\n"
        "movq $0x4444, %rsi\n"
        "movl $0x5555, %eax\n"
        "movq %rax, %xmm6\n"
        "callq framed\n"
        "nop\n"
        "movaps 0x30(%rsp), %xmm6\n"
        "addq $0x48, %rsp\n"
        "popq %rsi\n"
        "popq %rbx\n"
        "retq\n"
        ".seh_endproc\n"
        "leaf:\n"
        "retq\n");

/* `framed` の言語のハンドラ。例外は起きないので呼ばれない。 */
int handled(void) {
    return 1;
}

static __declspec(align(16)) unsigned char context[CONTEXT_BYTES];
static QWORD image;

static QWORD field(DWORD at) {
    return *(const QWORD *)(context + at);
}

static void value(const char *name, QWORD number) {
    put(name);
    put("=");
    put_hex((DWORD)(number >> 32));
    put(":");
    put_hex((DWORD)number);
    put("\r\n");
}

/* 保存レジスタを、入口の関数の中の値によらない所だけ書く。 */
static void registers(void) {
    value("  rbx", field(RBX));
    value("  rsi", field(RSI));
    value("  xmm6", field(XMM6));
}

void entry(void);

static __attribute__((noinline)) void walk(void) {
    QWORD top;
    int depth;
    RtlCaptureContext(context);
    line("captured.flags", *(const DWORD *)(context + FLAGS));
    line("captured.mxcsr", *(const DWORD *)(context + MXCSR));
    line("captured.cs", *(const unsigned short *)(context + SEG_CS));
    /* walk の配置はコンパイラで変わる。取った RIP と最初の関数の開始位置は、
     * ともに表の値と独立な walk の番地からの差で比べる。 */
    value("captured.rip", field(RIP) - (QWORD)walk);
    top = field(RSP);
    for (depth = 0; depth < 8; depth++) {
        QWORD base = 0, frame = 0, pc = field(RIP);
        void *data = NULL;
        FUNCTION *function = RtlLookupFunctionEntry(pc, &base, NULL);
        QWORD routine;
        if (!function) {
            line("missing", depth);
            break;
        }
        value("function", depth == 0 ? image + function->start - (QWORD)walk : function->start);
        value("  base", base - image);
        routine = RtlVirtualUnwind((DWORD)depth % 3 + 1, base, pc, function, context, &data, &frame, NULL);
        value("  frame", frame - top);
        value("  handler", routine ? routine - image : 0);
        value("  data", data ? *(const DWORD *)data : 0);
        value("  rsp", field(RSP) - top);
        if (depth > 0) {
            registers();
        }
        if (base + function->start == (QWORD)entry) {
            break;
        }
        value("  return", field(RIP) - image);
    }
}

void entry(void) {
    static volatile int rounds;
    QWORD base = 1;
    void *header = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    image = (QWORD)GetModuleHandleA(NULL);

    RtlCaptureContext(context);
    rounds++;
    line("round", rounds);
    if (rounds < 3) {
        RtlRestoreContext(context, NULL);
    }

    outer(walk);

    value("leaf.function", (QWORD)RtlLookupFunctionEntry((QWORD)leaf, &base, NULL));
    value("leaf.base", base - image);
    base = 1;
    value("outside.function", (QWORD)RtlLookupFunctionEntry(0x10, &base, NULL));
    value("outside.base", base);
    value("header.result", (QWORD)RtlPcToFileHeader((void *)entry, &header) - image);
    value("header.base", (QWORD)header - image);
    ExitProcess(42);
}
