/*
 * dbghelp の StackWalk64。entry → outer → middle → inner の呼び出しを inner から辿る。
 * 番地はツールチェーンで変わるので、関数の名前と、各関数の覚えたフレームとの一致で書く。
 */
#include "out.h"

typedef unsigned long long U64;

IMPORT BOOL WINAPI SymInitialize(HANDLE process, LPCSTR path, BOOL invade);
IMPORT U64 WINAPI SymGetModuleBase64(HANDLE process, U64 address);
IMPORT void *WINAPI SymFunctionTableAccess64(HANDLE process, U64 address);
IMPORT BOOL WINAPI StackWalk64(DWORD machine, HANDLE process, HANDLE thread, void *frame, void *context, void *read, void *table, void *base, void *translate);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT HANDLE WINAPI GetCurrentThread(void);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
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

/* STACKFRAME64 の欄の位置。 */
#define ADDR_PC 0
#define ADDR_RETURN 16
#define ADDR_FRAME 32
#define ADDR_STACK 48
#define TABLE_ENTRY 80
#define PARAMS 88
#define FAR_FLAG 120
#define VIRTUAL_FLAG 124

void entry(void);
static __declspec(noinline) void outer(void);
static __declspec(noinline) void middle(int first, int second);
static __declspec(noinline) void inner(void);

static void walk(const char *label, void *read, void *table, void *base);

static SIZE_T frames[4];
static __declspec(align(16)) unsigned char context[1232];
static __declspec(align(16)) unsigned char frame[512];
static DWORD reads, tables, bases;
static SIZE_T top;

static void number(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static U64 field(unsigned at) {
    return *(U64 *)(frame + at);
}

/* 番地を含む関数の名前。 */
static const char *named(U64 address) {
    static const struct { void *start; const char *name; } all[] = {
        {(void *)inner, "inner"}, {(void *)middle, "middle"}, {(void *)outer, "outer"}, {(void *)entry, "entry"}, {(void *)walk, "walk"}};
    SIZE_T exe = (SIZE_T)GetModuleHandleA(0);
    const char *found = "other";
    SIZE_T best = 0;
    unsigned i;
    if (address == 0) return "zero";
    if (address < exe || address >= exe + 0x100000) return "outside";
    for (i = 0; i < 5; i++) {
        SIZE_T start = (SIZE_T)all[i].start;
        if (start <= address && start > best && address - start < 0x800) {
            best = start;
            found = all[i].name;
        }
    }
    return found;
}

/* 番地が実行ファイルの中か。 */
static int ours(U64 address) {
    SIZE_T exe = (SIZE_T)GetModuleHandleA(0);
    return address >= exe && address < exe + 0x100000;
}

/* 捕らえた所から自分で辿った番地 (k 番目のフレーム)。 */
static U64 ips[10], sps[10], fps[10];

#ifdef _WIN64
IMPORT void *WINAPI RtlLookupFunctionEntry(U64 pc, U64 *base, void *history);
IMPORT void *WINAPI RtlVirtualUnwind(DWORD type, U64 base, U64 pc, void *function, void *context, void **data, U64 *establisher, void *pointers);

static __declspec(align(16)) unsigned char scratch[1232];

static void chain(void) {
    unsigned k, i;
    for (i = 0; i < sizeof scratch; i++) scratch[i] = context[i];
    for (k = 0; k < 10; k++) {
        U64 base = 0, establisher = 0;
        void *data = 0, *function;
        ips[k] = *(U64 *)(scratch + PC);
        sps[k] = *(U64 *)(scratch + SP);
        fps[k] = *(U64 *)(scratch + FP);
        if (k > 0 && !ours(ips[k])) break;
        function = ips[k] ? RtlLookupFunctionEntry(ips[k], &base, 0) : 0;
        if (function) RtlVirtualUnwind(0, base, ips[k], function, scratch, &data, &establisher, 0);
        else if (ips[k]) {
            *(U64 *)(scratch + PC) = *(U64 *)(SIZE_T)sps[k];
            *(U64 *)(scratch + SP) = sps[k] + 8;
        }
    }
}
#else
static void chain(void) {
    unsigned k;
    ips[0] = *(DWORD *)(context + PC);
    sps[0] = *(DWORD *)(context + SP);
    fps[0] = *(DWORD *)(context + FP);
    for (k = 1; k < 10; k++) {
        DWORD at = (DWORD)fps[k - 1];
        if (!ours(ips[k - 1])) at = 0;
        ips[k] = at ? ((DWORD *)(SIZE_T)at)[1] : 0;
        fps[k] = at ? ((DWORD *)(SIZE_T)at)[0] : 0;
        sps[k] = at + 8;
    }
}
#endif

/* 値が自分の辿ったどの番地か。 */
static void which(const char *name, U64 value) {
    static const char *kinds[] = {"ip", "sp", "fp"};
    const U64 *all[] = {ips, sps, fps};
    unsigned k, j;
    put(" ");
    put(name);
    put("=");
    if (value == 0) {
        put("zero");
        return;
    }
    for (j = 0; j < 3; j++)
        for (k = 0; k < 10; k++)
            if (value == all[j][k]) {
                char digit[2] = {(char)('0' + k), 0};
                put(kinds[j]);
                put(digit);
                return;
            }
    put("other");
}

/* Params が番地 at からの 4 語と同じか。 */
static void params(const char *name, U64 at) {
    unsigned i, same = 1;
    if (at < sps[0] || at > sps[0] + 0x4000) same = 0;
    for (i = 0; same && i < 4; i++)
        if (field(PARAMS + 8 * i) != ((SIZE_T *)(SIZE_T)at)[i]) same = 0;
    number(name, same);
}

static const char *framed(U64 value) {
    static const char *names[] = {"inner", "middle", "outer", "entry"};
    unsigned i;
    if (value == 0) return "zero";
    for (i = 0; i < 4; i++)
        if (value == frames[i]) return names[i];
    return "other";
}

/* 番地 at からの size バイトが、今より上のスタックか実行ファイルの像の中か。 */
static int readable(SIZE_T at, SIZE_T size) {
    char here;
    SIZE_T exe = (SIZE_T)GetModuleHandleA(0);
    /* PE ヘッダーの SizeOfImage。 */
    SIZE_T image = *(const DWORD *)(exe + *(const DWORD *)(exe + 0x3C) + 0x50);
    if (at >= (SIZE_T)&here && at < top && size <= top - at) return 1;
    return at >= exe && at < exe + image && size <= exe + image - at;
}

static BOOL WINAPI reading(HANDLE process, U64 address, void *buffer, DWORD size, DWORD *read) {
    DWORD i;
    (void)process;
    /* 辿りは entry のフレームの上 (スタックの端の先) なども読む。読めない所は読めないと答える。 */
    if (!readable((SIZE_T)address, size)) return FALSE;
    for (i = 0; i < size; i++) ((char *)buffer)[i] = ((const char *)(SIZE_T)address)[i];
    reads++;
    if (read) *read = size;
    return TRUE;
}

static void *WINAPI tabling(HANDLE process, U64 address) {
    tables++;
    return SymFunctionTableAccess64(process, address);
}

static U64 WINAPI basing(HANDLE process, U64 address) {
    bases++;
    return SymGetModuleBase64(process, address);
}

static __declspec(noinline) void walk(const char *label, void *read, void *table, void *base) {
    HANDLE process = GetCurrentProcess();
    SIZE_T captured_sp, captured_fp;
    unsigned i, step;
    for (i = 0; i < sizeof frame; i++) frame[i] = 0;
#ifdef _WIN64
    RtlCaptureContext(context);
#else
    /* x86 の RtlCaptureContext と同じく、この関数を呼んだ関数を呼んだ所を捕らえる。 */
    {
        const DWORD *own = __builtin_frame_address(0);
        const DWORD *caller = (const DWORD *)(SIZE_T)own[0];
        *(DWORD *)(context + FP) = caller[0];
        *(DWORD *)(context + PC) = caller[1];
        *(DWORD *)(context + SP) = (DWORD)(SIZE_T)caller + 8;
    }
#endif
    captured_sp = *(SIZE_T *)(context + SP);
    captured_fp = *(SIZE_T *)(context + FP);
    *(U64 *)(frame + ADDR_PC) = *(SIZE_T *)(context + PC);
    *(DWORD *)(frame + ADDR_PC + 12) = 3;
    *(U64 *)(frame + ADDR_FRAME) = captured_fp;
    *(DWORD *)(frame + ADDR_FRAME + 12) = 3;
    *(U64 *)(frame + ADDR_STACK) = captured_sp;
    *(DWORD *)(frame + ADDR_STACK + 12) = 3;
    chain();
    put(label);
    put("\r\n");
    reads = tables = bases = 0;
    for (step = 0; step < 8; step++) {
        BOOL r;
        SetLastError(0xdeadbeef);
        r = StackWalk64(MACHINE, process, GetCurrentThread(), frame, context, read, table, base, 0);
        number("step", step);
        number("answer", (DWORD)r);
        number("error", GetLastError());
        if (!r) {
            put("\r\n");
            break;
        }
        put(" pc=");
        put(named(field(ADDR_PC)));
        put(" return=");
        put(named(field(ADDR_RETURN)));
        which("ip", field(ADDR_PC));
        which("ret", field(ADDR_RETURN));
        /* entry より上の枠は Windows の起動の作り方で決まるので、書かない。 */
        if (named(field(ADDR_PC))[0] != 'e') which("frame", field(ADDR_FRAME));
        which("stack", field(ADDR_STACK));
        put(" own=");
        put(framed(field(ADDR_FRAME)));
        /* entry のフレームの上はスタックの端かもしれないので、引数は読まない。 */
        if (named(field(ADDR_PC))[0] != 'e') params("params_frame", field(ADDR_FRAME) + 2 * sizeof(void *));
        number("home", field(ADDR_FRAME) + 2 * sizeof(void *) == sps[step + 1]);
        which("cip", *(SIZE_T *)(context + PC));
        which("csp", *(SIZE_T *)(context + SP));
        if (named(field(ADDR_PC))[0] != 'e') which("cfp", *(SIZE_T *)(context + FP));
        number("entry", *(SIZE_T *)(frame + TABLE_ENTRY) != 0);
        number("far", *(DWORD *)(frame + FAR_FLAG));
        number("virtual", *(DWORD *)(frame + VIRTUAL_FLAG));
        number("mode", *(DWORD *)(frame + ADDR_PC + 12));
        number("return_mode", *(DWORD *)(frame + ADDR_RETURN + 12));
        number("context_pc_is_frame_pc", *(SIZE_T *)(context + PC) == field(ADDR_PC));
        put("\r\n");
        /* entry より上は Windows の起動のフレームで、互換層と違う。 */
        if (named(field(ADDR_PC))[0] == 'e') break;
    }
    put(label);
    number("read", reads != 0);
    number("table", tables != 0);
    number("base", bases != 0);
    put("\r\n");
}

static __declspec(noinline) void inner(void) {
    frames[0] = (SIZE_T)__builtin_frame_address(0);
    walk("dbghelp", 0, (void *)SymFunctionTableAccess64, (void *)SymGetModuleBase64);
    walk("own", (void *)reading, (void *)tabling, (void *)basing);
    walk("none", 0, 0, 0);
}

static __declspec(noinline) void middle(int first, int second) {
    frames[1] = (SIZE_T)__builtin_frame_address(0);
    inner();
    put_hex((DWORD)(first + second));
    put("\r\n");
}

static __declspec(noinline) void outer(void) {
    frames[2] = (SIZE_T)__builtin_frame_address(0);
    middle(0x11, 0x22);
    put("outer\r\n");
}

void entry(void) {
    out = GetStdHandle((DWORD)-11);
    frames[3] = (SIZE_T)__builtin_frame_address(0);
    /* TEB の StackBase。 */
#ifdef _WIN64
    __asm__ volatile("movq %%gs:8, %0" : "=r"(top));
#else
    __asm__ volatile("movl %%fs:4, %0" : "=r"(top));
#endif
    SymInitialize(GetCurrentProcess(), 0, TRUE);
    outer();
    put("stackwalk: end\r\n");
    ExitProcess(42);
}
