/*
 * SSE・SSE2 の縦断シナリオ: 起動したスレッドと作ったスレッドの MXCSR、CPUID の機能のビット (FXSR・SSE・
 * SSE2・CLFSH と CLFLUSH の行の大きさ)、単精度・倍精度の演算と変換と比較の結果、隠した例外の MXCSR の
 * フラグ、隠さない例外 (#XM) の例外の記録と CONTEXT (EIP、拡張の部分の MXCSR と XMM)、ハンドラが
 * CONTEXT の MXCSR と XMM を書き換えて続けたときの状態、整列していない 16 バイトの読み書きと MXCSR の
 * 予約のビットへの書き込み (#GP)、FXSAVE が 512 バイトのどこまでを書くかを書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。CPU で変わるもの
 * (RCPSS・RSQRTSS の近似、MXCSR_MASK の DAZ、CPUID の他のビット) は書かない。
 */
#include "sehseen.h"

int _fltused = 0;

typedef struct {
    DWORD words[4];
} __attribute__((aligned(16))) Xmm;

/* 16 バイトに揃えた置き場 (整列していない番地は +4 で作る)。 */
static unsigned char area[64] __attribute__((aligned(16)));
static unsigned char image[512] __attribute__((aligned(16)));
static DWORD thread_mxcsr;

static DWORD get_mxcsr(void) {
    DWORD value;
    __asm__ volatile("stmxcsr %0" : "=m"(value));
    return value;
}

static void set_mxcsr(DWORD value) {
    __asm__ volatile("ldmxcsr %0" : : "m"(value));
}

static void xmm(const char *name, const Xmm *value) {
    put(name);
    put("=");
    for (int i = 3; i >= 0; i--) {
        put_hex(value->words[i]);
        if (i != 0) {
            put(":");
        }
    }
    put("\r\n");
}

static DWORD WINAPI worker(LPVOID parameter) {
    (void)parameter;
    thread_mxcsr = get_mxcsr();
    return 0;
}

/* CPUID の番号 1 の EBX と EDX。 */
static void features(void) {
    DWORD eax = 1, ebx, ecx, edx;
    __asm__ volatile("cpuid" : "+a"(eax), "=b"(ebx), "=c"(ecx), "=d"(edx));
    line("cpuid.fxsr", (edx >> 24) & 1u);
    line("cpuid.sse", (edx >> 25) & 1u);
    line("cpuid.sse2", (edx >> 26) & 1u);
    line("cpuid.clfsh", (edx >> 19) & 1u);
    line("cpuid.clflush_line", (ebx >> 8) & 0xFFu);
}

/* 単精度・倍精度の演算の結果 (どれも IEEE 754 で決まる値)。 */
static void arithmetic(void) {
    static const Xmm a = {{0x3F800000u, 0x40490FDBu, 0xC0000000u, 0x7F7FFFFFu}};
    static const Xmm b = {{0x40400000u, 0x3F000000u, 0x00000000u, 0x7F7FFFFFu}};
    static const Xmm da = {{0x00000000u, 0x3FF00000u, 0x54442D18u, 0x400921FBu}};
    static const Xmm db = {{0x00000000u, 0x40080000u, 0x00000000u, 0xC0000000u}};
    Xmm r;
    DWORD flags;
    int converted;

    set_mxcsr(0x1F80);
    __asm__ volatile("movaps %1, %%xmm0\n\tdivps %2, %%xmm0\n\tmovaps %%xmm0, %0" : "=m"(r) : "m"(a), "m"(b) : "xmm0");
    xmm("divps", &r);
    line("divps.mxcsr", get_mxcsr());

    set_mxcsr(0x1F80);
    __asm__ volatile("movaps %1, %%xmm0\n\taddps %2, %%xmm0\n\tmovaps %%xmm0, %0" : "=m"(r) : "m"(a), "m"(b) : "xmm0");
    xmm("addps", &r);
    line("addps.mxcsr", get_mxcsr());

    set_mxcsr(0x1F80);
    __asm__ volatile("movapd %1, %%xmm0\n\tdivpd %2, %%xmm0\n\tmovapd %%xmm0, %0" : "=m"(r) : "m"(da), "m"(db) : "xmm0");
    xmm("divpd", &r);
    line("divpd.mxcsr", get_mxcsr());

    set_mxcsr(0x1F80);
    __asm__ volatile("sqrtpd %1, %%xmm0\n\tmovapd %%xmm0, %0" : "=m"(r) : "m"(db) : "xmm0");
    xmm("sqrtpd", &r);
    line("sqrtpd.mxcsr", get_mxcsr());

    set_mxcsr(0x1F80);
    __asm__ volatile("movaps %1, %%xmm0\n\tminps %2, %%xmm0\n\tmovaps %%xmm0, %0" : "=m"(r) : "m"(a), "m"(b) : "xmm0");
    xmm("minps", &r);

    /* 丸めを切り替えた変換 (-2.5 と 2.5)。 */
    static const DWORD halves[2] = {0xC0200000u, 0x40200000u};
    static const char *const names[4] = {"cvtss2si.nearest", "cvtss2si.down", "cvtss2si.up", "cvtss2si.zero"};
    for (DWORD mode = 0; mode < 4; mode++) {
        set_mxcsr(0x1F80 | mode << 13);
        for (int i = 0; i < 2; i++) {
            __asm__ volatile("cvtss2si %1, %0" : "=r"(converted) : "m"(halves[i]));
            line(names[mode], (DWORD)converted);
        }
    }
    set_mxcsr(0x1F80);
    __asm__ volatile("cvttss2si %1, %0" : "=r"(converted) : "m"(a.words[3]));
    line("cvttss2si.overflow", (DWORD)converted);
    line("cvttss2si.overflow.mxcsr", get_mxcsr());

    /* 順序の無い比較 (NaN) の EFLAGS と、COMISS・UCOMISS の例外。 */
    static const DWORD nan = 0x7FC00000u, one = 0x3F800000u;
    set_mxcsr(0x1F80);
    __asm__ volatile("movss %1, %%xmm0\n\tucomiss %2, %%xmm0\n\tpushfl\n\tpopl %0" : "=r"(flags) : "m"(nan), "m"(one) : "xmm0", "cc");
    line("ucomiss.nan.flags", flags & 0x8D5u);
    line("ucomiss.nan.mxcsr", get_mxcsr());
    set_mxcsr(0x1F80);
    __asm__ volatile("movss %1, %%xmm0\n\tcomiss %2, %%xmm0\n\tpushfl\n\tpopl %0" : "=r"(flags) : "m"(nan), "m"(one) : "xmm0", "cc");
    line("comiss.nan.flags", flags & 0x8D5u);
    line("comiss.nan.mxcsr", get_mxcsr());

    /* FTZ・DAZ。 */
    static const DWORD tiny = 0x00800000u, half = 0x3F000000u, denormal = 0x00000001u;
    DWORD single;
    set_mxcsr(0x1F80 | 0x8000);
    __asm__ volatile("movss %1, %%xmm0\n\tmulss %2, %%xmm0\n\tmovss %%xmm0, %0" : "=m"(single) : "m"(tiny), "m"(half) : "xmm0");
    line("ftz.mulss", single);
    line("ftz.mulss.mxcsr", get_mxcsr());
    set_mxcsr(0x1F80);
    __asm__ volatile("movss %1, %%xmm0\n\tmulss %2, %%xmm0\n\tmovss %%xmm0, %0" : "=m"(single) : "m"(tiny), "m"(half) : "xmm0");
    line("mulss.denormal", single);
    line("mulss.denormal.mxcsr", get_mxcsr());
    set_mxcsr(0x1F80);
    __asm__ volatile("movss %1, %%xmm0\n\taddss %2, %%xmm0\n\tmovss %%xmm0, %0" : "=m"(single) : "m"(one), "m"(denormal) : "xmm0");
    line("addss.denormal.mxcsr", get_mxcsr());
    set_mxcsr(0x1F80);
}

/* 整数の SSE2 の命令。 */
static void integers(void) {
    static const Xmm a = {{0x7FFF8000u, 0x00FF0102u, 0x80000000u, 0xFFFFFFFFu}};
    static const Xmm b = {{0x00017FFFu, 0x01FFFF7Fu, 0x80000000u, 0x00000001u}};
    Xmm r;
    DWORD mask;
    __asm__ volatile("movdqa %1, %%xmm0\n\tpaddsw %2, %%xmm0\n\tmovdqa %%xmm0, %0" : "=m"(r) : "m"(a), "m"(b) : "xmm0");
    xmm("paddsw", &r);
    __asm__ volatile("movdqa %1, %%xmm0\n\tpackuswb %2, %%xmm0\n\tmovdqa %%xmm0, %0" : "=m"(r) : "m"(a), "m"(b) : "xmm0");
    xmm("packuswb", &r);
    __asm__ volatile("movdqa %1, %%xmm0\n\tpmaddwd %2, %%xmm0\n\tmovdqa %%xmm0, %0" : "=m"(r) : "m"(a), "m"(b) : "xmm0");
    xmm("pmaddwd", &r);
    __asm__ volatile("movdqa %1, %%xmm0\n\tpsadbw %2, %%xmm0\n\tmovdqa %%xmm0, %0" : "=m"(r) : "m"(a), "m"(b) : "xmm0");
    xmm("psadbw", &r);
    __asm__ volatile("movdqa %1, %%xmm0\n\tpshufd $0x1B, %%xmm0, %%xmm1\n\tmovdqa %%xmm1, %0" : "=m"(r) : "m"(a) : "xmm0", "xmm1");
    xmm("pshufd", &r);
    __asm__ volatile("movdqa %1, %%xmm0\n\tpsraw $3, %%xmm0\n\tmovdqa %%xmm0, %0" : "=m"(r) : "m"(a) : "xmm0");
    xmm("psraw", &r);
    __asm__ volatile("movdqa %1, %%xmm0\n\tpmovmskb %%xmm0, %0" : "=r"(mask) : "m"(a) : "xmm0");
    line("pmovmskb", mask);
}

/* 隠さない例外 (#XM)。ハンドラは見た記録と CONTEXT を残し、CONTEXT の MXCSR を書き換えて先へ進める。 */
extern char xm_at[], xm_end[];
static DWORD xm_eip;
static DWORD xm_mxcsr;
static Xmm xm_seen;
static DWORD resume_mxcsr;

static ExceptionRecord second;
static DWORD seconds;
static DWORD second_eip;
static DWORD second_mxcsr;
static DWORD second_esp_kept;

static int __cdecl on_simd(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)dispatcher;
    if (calls != 0) {
        /* 続けた CONTEXT を Windows が受け付けず、二つ目の例外が来た: 記録を残して抜け出す。 */
        seconds++;
        line("  second.call", seconds);
        if (seconds > 3) {
            ExitProcess(0x5E000000u | seconds);
        }
        second = *record;
        second_eip = ctx->eip;
        second_mxcsr = *(DWORD *)(ctx->extended + 24);
        second_esp_kept = ctx->esp == context.esp ? 1u : 0u;
        unwind_to(frame, record, 0);
        resume_at(frame);
    }
    xm_eip = ctx->eip == (DWORD)xm_at ? 1u : 0u;
    xm_mxcsr = *(DWORD *)(ctx->extended + 24);
    for (int i = 0; i < 4; i++) {
        xm_seen.words[i] = *(DWORD *)(ctx->extended + 160 + 4 * i);
    }
    *(DWORD *)(ctx->extended + 24) = resume_mxcsr;
    /* XMM1 を書き換えて続ける (CONTEXT の XMM が戻るか)。 */
    *(DWORD *)(ctx->extended + 160 + 16) = 0x12345678u;
    return keep(record, frame, ctx, (DWORD)xm_end);
}

static DWORD xm_control;
static Xmm xm_a, xm_b, xm_after, xm_other;

static __attribute__((noinline)) void do_simd(void) {
    __asm__ volatile(
        "ldmxcsr %4\n\t"
        "movaps %2, %%xmm0\n\t"
        "xorps %%xmm1, %%xmm1\n\t"
        "_xm_at:\n\t"
        "divps %3, %%xmm0\n\t"
        "_xm_end:\n\t"
        "movaps %%xmm0, %0\n\t"
        "movaps %%xmm1, %1\n\t"
        : "=m"(xm_after), "=m"(xm_other)
        : "m"(xm_a), "m"(xm_b), "m"(xm_control)
        : "xmm0", "xmm1", "memory");
}

static void simd_case(const char *name, DWORD control, Xmm a, Xmm b, DWORD resume) {
    Registration frame;
    xm_control = control;
    xm_a = a;
    xm_b = b;
    resume_mxcsr = resume;
    calls = 0;
    seconds = 0;
    seen.code = 0;
    put(name);
    put(":\r\n");
    line("  escaped", attempt(&frame, on_simd, do_simd));
    line("  calls", calls);
    if (seconds != 0) {
        line("  second.code", second.code);
        line("  second.flags", second.flags);
        line("  second.params", second.params);
        for (DWORD i = 0; i < second.params && i < 15; i++) {
            line("  second.info", second.info[i]);
        }
        line("  second.address_at_instruction", second.address == (void *)xm_at ? 1u : 0u);
        line("  second.address_at_resume", second.address == (void *)xm_end ? 1u : 0u);
        line("  second.address_null", second.address == NULL ? 1u : 0u);
        line("  second.eip_at_instruction", second_eip == (DWORD)xm_at ? 1u : 0u);
        line("  second.eip_at_resume", second_eip == (DWORD)xm_end ? 1u : 0u);
        line("  second.esp_kept", second_esp_kept);
        line("  second.context.mxcsr", second_mxcsr);
    }
    if (calls != 0) {
        line("  code", seen.code);
        line("  flags", seen.flags);
        line("  params", seen.params);
        for (DWORD i = 0; i < seen.params && i < 15; i++) {
            line("  info", seen.info[i]);
        }
        line("  address_at_instruction", seen.address == (void *)xm_at ? 1u : 0u);
        line("  eip_at_instruction", xm_eip);
        line("  context.mxcsr", xm_mxcsr);
        xmm("  context.xmm0", &xm_seen);
    }
    xmm("  after.xmm0", &xm_after);
    xmm("  after.xmm1", &xm_other);
    line("  after.mxcsr", get_mxcsr());
    set_mxcsr(0x1F80);
}

static void unmasked(void) {
    const Xmm ones = {{0x3F800000u, 0x3F800000u, 0x3F800000u, 0x3F800000u}};
    const Xmm zeros = {{0, 0, 0, 0}};
    const Xmm threes = {{0x40400000u, 0x40400000u, 0x40400000u, 0x40400000u}};
    const Xmm huge = {{0x7F000000u, 0x7F000000u, 0x7F000000u, 0x7F000000u}};
    const Xmm tiny = {{0x00800000u, 0x00800000u, 0x00800000u, 0x00800000u}};
    const Xmm denormal = {{0x00000001u, 0x3F800000u, 0x3F800000u, 0x3F800000u}};
    const Xmm mixed = {{0x3F800000u, 0x00000000u, 0x7F000000u, 0x3F800000u}};
    const Xmm divisors = {{0x40400000u, 0x00000000u, 0x00800000u, 0x3F800000u}};
    const Xmm snan = {{0x7F800001u, 0x3F800000u, 0x3F800000u, 0x3F800000u}};
    simd_case("xm.zero_divide", 0x1F80 & ~0x0200u, ones, zeros, 0x1F80);
    simd_case("xm.invalid", 0x1F80 & ~0x0080u, zeros, zeros, 0x1F80);
    simd_case("xm.invalid_snan", 0x1F80 & ~0x0080u, snan, ones, 0x1F80);
    simd_case("xm.denormal", 0x1F80 & ~0x0100u, denormal, ones, 0x1F80);
    simd_case("xm.overflow", 0x1F80 & ~0x0400u, huge, tiny, 0x1F80);
    simd_case("xm.underflow", 0x1F80 & ~0x0800u, tiny, threes, 0x1F80);
    simd_case("xm.precision", 0x1F80 & ~0x1000u, ones, threes, 0x1F80);
    simd_case("xm.all", 0x0000, mixed, divisors, 0x1F80);
    simd_case("xm.post_only", 0x1F80 & ~0x1C00u, mixed, divisors, 0x1F80);
    simd_case("xm.masked", 0x1F80, mixed, divisors, 0x1F80);
    /* ハンドラが CONTEXT の MXCSR に予約のビットと例外のフラグを書いて続ける。 */
    simd_case("xm.resume_reserved", 0x1F80 & ~0x0200u, ones, zeros, 0xFFFF1F81u);
    simd_case("xm.resume_unmasked", 0x1F80 & ~0x0200u, ones, zeros, 0x1D80u | 0x0004u);
}

/* #GP: 整列していない MOVAPS と、MXCSR の予約のビット。 */
extern char gp_at[], gp_end[], reserved_at[], reserved_end[];
static DWORD gp_eip;

static int __cdecl on_gp(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)dispatcher;
    gp_eip = ctx->eip;
    return keep(record, frame, ctx, gp_eip == (DWORD)gp_at ? (DWORD)gp_end : (DWORD)reserved_end);
}

static __attribute__((noinline)) void do_misaligned(void) {
    __asm__ volatile("_gp_at:\n\tmovaps %0, %%xmm0\n\t_gp_end:\n\t" : : "m"(area[4]) : "xmm0", "memory");
}

static __attribute__((noinline)) void do_reserved(void) {
    static const DWORD bad = 0x00011F80u;
    __asm__ volatile("_reserved_at:\n\tldmxcsr %0\n\t_reserved_end:\n\t" : : "m"(bad) : "memory");
}

static void protection(void) {
    Registration frame;
    calls = 0;
    attempt(&frame, on_gp, do_misaligned);
    line("misaligned.calls", calls);
    show_record("misaligned", 0);
    line("  eip_at_instruction", gp_eip == (DWORD)gp_at ? 1u : 0u);
    line("  address_at_instruction", seen.address == (void *)gp_at ? 1u : 0u);
    calls = 0;
    attempt(&frame, on_gp, do_reserved);
    line("reserved.calls", calls);
    show_record("reserved", 0);
    line("  eip_at_instruction", gp_eip == (DWORD)reserved_at ? 1u : 0u);
    line("  address_at_instruction", seen.address == (void *)reserved_at ? 1u : 0u);
    line("reserved.mxcsr_after", get_mxcsr());
}

/* FXSAVE が書くバイト (0xAA で埋めてから保存し、変わらなかった範囲を数える)。 */
static void fxsave(void) {
    DWORD untouched_low = 0, untouched_high = 0, untouched_avail = 0;
    static const Xmm pattern = {{0x11111111u, 0x22222222u, 0x33333333u, 0x44444444u}};
    for (int i = 0; i < 512; i++) {
        image[i] = 0xAA;
    }
    set_mxcsr(0x1F80);
    __asm__ volatile("movaps %1, %%xmm7\n\tfxsave %0" : "=m"(image) : "m"(pattern) : "xmm7", "memory");
    for (int i = 288; i < 416; i++) {
        untouched_low += image[i] == 0xAA ? 1u : 0u;
    }
    for (int i = 416; i < 464; i++) {
        untouched_high += image[i] == 0xAA ? 1u : 0u;
    }
    for (int i = 464; i < 512; i++) {
        untouched_avail += image[i] == 0xAA ? 1u : 0u;
    }
    line("fxsave.mxcsr", *(DWORD *)(image + 24));
    line("fxsave.xmm7.low", *(DWORD *)(image + 160 + 7 * 16));
    line("fxsave.untouched_288_416", untouched_low);
    line("fxsave.untouched_416_464", untouched_high);
    line("fxsave.untouched_464_512", untouched_avail);
}

void entry(void) {
    HANDLE thread;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sse: start\r\n");
    line("initial.mxcsr", get_mxcsr());
    features();
    arithmetic();
    integers();
    unmasked();
    protection();
    fxsave();
    set_mxcsr(0x1F80 | 0x6000 | 0x8040);
    thread = CreateThread(NULL, 0, worker, NULL, 0, NULL);
    WaitForSingleObject(thread, 0xFFFFFFFFu);
    line("thread.mxcsr", thread_mxcsr);
    line("final.mxcsr", get_mxcsr());
    ExitProcess(42);
}
