/*
 * StackWalk64 の続け方と終わり方。自分で作ったフレームの鎖 (x86 は EBP、x64 は戻り番地だけの葉) を辿る。
 */
#include "out.h"

typedef unsigned long long U64;

IMPORT BOOL WINAPI SymInitialize(HANDLE process, LPCSTR path, BOOL invade);
IMPORT BOOL WINAPI StackWalk64(DWORD machine, HANDLE process, HANDLE thread, void *frame, void *context, void *read, void *table, void *base, void *translate);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT HANDLE WINAPI GetCurrentThread(void);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD error);
#ifdef _WIN64
IMPORT void WINAPI RtlCaptureContext(void *context);
#endif

#ifdef _WIN64
#define MACHINE 0x8664
#define PC 0xF8
#define SP 0x98
#define FP 0xA0
#else
#define MACHINE 0x14C
#define PC 0xB8
#define SP 0xC4
#define FP 0xB4
#endif

#ifdef EX
IMPORT BOOL WINAPI StackWalkEx(DWORD machine, HANDLE process, HANDLE thread, void *frame, void *context, void *read, void *table, void *base, void *translate, DWORD flags);
/* STACKFRAME_EX の大きさ欄と、インラインの枠の欄。 */
#define FRAME_SIZE 264
#define INLINE_CONTEXT 268
static DWORD frame_size = 272, inline_context, walk_flags;
IMPORT DWORD WINAPI GetCurrentThreadId(void);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
#endif

static __declspec(align(16)) unsigned char context[1232];
static __declspec(align(16)) unsigned char frame[512];
static __declspec(align(16)) SIZE_T chain[64];
/* 0 でなければ ContextRecord を渡さない。 */
static int bare;

/* 鎖の戻り先にする、スタックを使わない関数 (x64 の関数の表に載らない葉)。 */
static __declspec(noinline) void spot(void) {
    __asm__ volatile("nop; nop; nop; nop; nop; nop; nop; nop; nop; nop; nop; nop; nop; nop; nop; nop");
}

static void number(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

/* 鎖の中の番地は語の番号で、コードの番地は code で書く。 */
static void word(const char *name, U64 value) {
    put(" ");
    put(name);
    put("=");
    if (value >= (SIZE_T)chain && value < (SIZE_T)chain + sizeof chain) {
        put("chain+");
        put_hex((DWORD)(value - (SIZE_T)chain));
    } else if (value >= (SIZE_T)spot && value < (SIZE_T)spot + 0x10) {
        put("code+");
        put_hex((DWORD)(value - (SIZE_T)spot));
    } else {
        put_hex((DWORD)value);
    }
}

#ifdef EX
/* インラインの枠の値の上半分が何から来るかを、初めの値と比べて書く。 */
static void signature(DWORD value) {
    static DWORD first;
    if (!first) first = value;
    number("sig.same", value == first);
    number("sig.thread", value == (GetCurrentThreadId() & 0xFFFF));
    number("sig.process", value == (GetCurrentProcessId() & 0xFFFF));
    number("sig.nonzero", value != 0);
}
#endif

static void walked(const char *label, U64 pc, U64 fp, U64 sp) {
    unsigned i, step;
    for (i = 0; i < sizeof frame; i++) frame[i] = 0;
#ifdef _WIN64
    /* 巻き戻しは全てのレジスタを読む。x86 は下の三つだけ。 */
    RtlCaptureContext(context);
#endif
    *(SIZE_T *)(context + PC) = (SIZE_T)pc;
    *(SIZE_T *)(context + SP) = (SIZE_T)sp;
    *(SIZE_T *)(context + FP) = (SIZE_T)fp;
    *(U64 *)(frame + 0) = pc;
    *(DWORD *)(frame + 12) = 3;
    *(U64 *)(frame + 32) = fp;
    *(DWORD *)(frame + 44) = 3;
    *(U64 *)(frame + 48) = sp;
    *(DWORD *)(frame + 60) = 3;
    put(label);
    put("\r\n");
#ifdef EX
    *(DWORD *)(frame + FRAME_SIZE) = frame_size;
    *(DWORD *)(frame + INLINE_CONTEXT) = inline_context;
#endif
    for (step = 0; step < 6; step++) {
        BOOL r;
        SetLastError(0xdeadbeef);
#ifdef EX
        r = StackWalkEx(MACHINE, GetCurrentProcess(), GetCurrentThread(), frame, bare ? 0 : context, 0, 0, 0, 0, walk_flags);
#else
        r = StackWalk64(MACHINE, GetCurrentProcess(), GetCurrentThread(), frame, bare ? 0 : context, 0, 0, 0, 0);
#endif
        number("answer", (DWORD)r);
#ifdef EX
        /* 成功した呼び出しに残る値は、シンボルを引いた内部の処理の名残。 */
        if (!r) number("error", GetLastError());
#else
        number("error", GetLastError());
#endif
        word("pc", *(U64 *)(frame + 0));
        word("return", *(U64 *)(frame + 16));
        word("frame", *(U64 *)(frame + 32));
        word("stack", *(U64 *)(frame + 48));
        word("p0", *(U64 *)(frame + 88));
        word("p3", *(U64 *)(frame + 112));
        number("virtual", *(DWORD *)(frame + 124));
#ifdef EX
        number("size", *(DWORD *)(frame + FRAME_SIZE));
        number("inline", *(DWORD *)(frame + INLINE_CONTEXT) & 0xFFFF);
        signature(*(DWORD *)(frame + INLINE_CONTEXT) >> 16);
#endif
        word("cpc", *(SIZE_T *)(context + PC));
        word("csp", *(SIZE_T *)(context + SP));
        word("cfp", *(SIZE_T *)(context + FP));
        put("\r\n");
        if (!r) break;
    }
}

/* chain[at] に「次のフレーム、戻り番地」を置く。残りは番号。 */
static void link(unsigned at, SIZE_T next, SIZE_T back) {
    chain[at] = next;
    chain[at + 1] = back;
}

static void reset(void) {
    unsigned i;
    for (i = 0; i < 64; i++) chain[i] = 0x1000 + i;
}

#define SLOT(at) ((SIZE_T)&chain[at])
#define CODE(at) ((SIZE_T)spot + (at))

void entry(void) {
    out = GetStdHandle((DWORD)-11);

    reset();
    link(16, SLOT(24), CODE(1));
    link(24, SLOT(32), CODE(2));
    link(32, 0, 0);
    walked("ordinary", CODE(3), SLOT(16), SLOT(8));
    walked("leaf", CODE(3), SLOT(16), SLOT(16));

    reset();
    link(16, 0, CODE(1));
    walked("nextzero", CODE(3), SLOT(16), SLOT(8));

    reset();
    link(16, SLOT(24), 0);
    link(24, SLOT(32), CODE(2));
    link(32, 0, 0);
    walked("returnzero", CODE(3), SLOT(16), SLOT(8));

    reset();
    link(24, SLOT(16), CODE(1));
    link(16, 0, CODE(2));
    walked("lower", CODE(3), SLOT(24), SLOT(8));

    reset();
    link(16, SLOT(24) + 1, CODE(1));
    link(24, 0, 0);
    walked("misaligned", CODE(3), SLOT(16), SLOT(8));

    reset();
    link(16, 0x10, CODE(1));
    walked("unreadable", CODE(3), SLOT(16), SLOT(8));

    reset();
#ifdef _WIN64
    walked("noframe", CODE(3), 0, SLOT(8));
    walked("nopc", 0, SLOT(16), SLOT(8));
    chain[8] = 0;
    walked("zero", 0x10, 0, SLOT(8));
    chain[8] = 0x20;
    chain[9] = 0;
    walked("two", 0x10, 0, SLOT(8));
    walked("nostack", 0x10, 0, 0x10);
    SymInitialize(GetCurrentProcess(), 0, TRUE);
    walked("loaded.two", 0x10, 0, SLOT(8));
#else
    bare = 1;
    link(16, SLOT(24), CODE(1));
    link(24, 0, 0);
    walked("nocontext", CODE(3), SLOT(16), SLOT(8));
    bare = 0;
    SymInitialize(GetCurrentProcess(), 0, TRUE);
    walked("loaded", CODE(3), SLOT(16), SLOT(8));
#endif
#ifdef EX
    /* インラインの枠の値と大きさ欄の違いを見る。 */
    reset();
    link(16, SLOT(24), CODE(1));
    link(24, 0, 0);
    walk_flags = 0;
    inline_context = 0xFFFFFFFF;
    walked("ignored", CODE(3), SLOT(16), SLOT(8));
    inline_context = 1;
    walked("inline.one", CODE(3), SLOT(16), SLOT(8));
    inline_context = 0;
    frame_size = 0;
    walked("size.zero", CODE(3), SLOT(16), SLOT(8));
    frame_size = 264;
    walked("size.short", CODE(3), SLOT(16), SLOT(8));
    frame_size = 300;
    walked("size.long", CODE(3), SLOT(16), SLOT(8));
    frame_size = 272;
    inline_context = 0x100;
    walked("inline.stack", CODE(3), SLOT(16), SLOT(8));
    inline_context = 0x200;
    walked("inline.inline", CODE(3), SLOT(16), SLOT(8));
    inline_context = 0x10000;
    walked("inline.signed", CODE(3), SLOT(16), SLOT(8));
    inline_context = 0;
    walk_flags = 1;
    walked("flags.one", CODE(3), SLOT(16), SLOT(8));
#endif
    put("stackframe: end\r\n");
    ExitProcess(42);
}
