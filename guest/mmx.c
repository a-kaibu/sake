/*
 * MMX の縦断シナリオ: CPUID の MMX のビット、整数の欄ごとの演算・比較・論理・シフト・詰め込み・並べ替え
 * (MMX と SSE の拡張)、汎用レジスタ・メモリ・XMM との移動と変換、MASKMOVQ の書き込み、MMX と x87 の
 * レジスタの重なり (MMX の命令の後の TOP・タグ語と、FSAVE の像の符号と指数、x87 で積んだ値の仮数を MM で
 * 読む)、EMMS の後のタグ語、待つ x87 の例外を MMX の命令が受ける例外 (#MF) と LOCK の付いた MMX の命令
 * (#UD) の例外の番号を書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。CPU で変わるもの
 * (CPUID の他のビット、メモリへの書き込みが失敗したときの途中の状態) は書かない。
 */
#include "sehseen.h"

int _fltused = 0;

typedef unsigned long long Q;

typedef struct {
    DWORD words[4];
} __attribute__((aligned(16))) Xmm;

static void quad(const char *name, Q value) {
    put(name);
    put("=");
    put_hex((DWORD)(value >> 32));
    put(":");
    put_hex((DWORD)value);
    put("\r\n");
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

/* FNSTENV の像 (28 バイト) の制御語・状態語・タグ語。 */
typedef struct {
    DWORD control;
    DWORD status;
    DWORD tags;
    DWORD rest[4];
} Env;

static void env_line(const char *name, const Env *env) {
    put(name);
    put(".status=");
    put_hex(env->status & 0xFFFFu);
    put(" tags=");
    put_hex(env->tags & 0xFFFFu);
    put("\r\n");
}

static void features(void) {
    DWORD eax = 1, ebx, ecx, edx;
    __asm__ volatile("cpuid" : "+a"(eax), "=b"(ebx), "=c"(ecx), "=d"(edx));
    line("cpuid.mmx", (edx >> 23) & 1u);
}

static const Q a = 0x80FF7F0140017FFFull;
static const Q b = 0x7F01FF80C0FF8001ull;
static const Q c = 0x0003001000200040ull;

/* 二つのオペランドの命令: MM0 = a、命令の相手はメモリの b と MM1 = b の両方で確かめる。 */
#define PAIR(text)                                                                                                 \
    do {                                                                                                           \
        Q from_memory, from_register;                                                                              \
        __asm__ volatile("movq %2, %%mm0\n\t" text " %3, %%mm0\n\tmovq %%mm0, %0\n\t"                              \
                         "movq %2, %%mm0\n\tmovq %3, %%mm1\n\t" text " %%mm1, %%mm0\n\tmovq %%mm0, %1\n\temms"     \
                         : "=m"(from_memory), "=m"(from_register)                                                  \
                         : "m"(a), "m"(b)                                                                          \
                         : "mm0", "mm1");                                                                          \
        quad(text, from_memory);                                                                                   \
        if (from_register != from_memory) {                                                                        \
            quad(text ".register", from_register);                                                                 \
        }                                                                                                          \
    } while (0)

/* 即値の数だけずらす命令と、MM の数だけずらす命令 (数は c の下の 64 ビット全て)。 */
#define SHIFT(text, count)                                                                                         \
    do {                                                                                                           \
        Q by_immediate, by_register;                                                                               \
        __asm__ volatile("movq %2, %%mm0\n\t" text " $" #count ", %%mm0\n\tmovq %%mm0, %0\n\t"                     \
                         "movq %2, %%mm0\n\tmovq %3, %%mm1\n\t" text " %%mm1, %%mm0\n\tmovq %%mm0, %1\n\temms"     \
                         : "=m"(by_immediate), "=m"(by_register)                                                   \
                         : "m"(a), "m"(c)                                                                          \
                         : "mm0", "mm1");                                                                          \
        quad(text "." #count, by_immediate);                                                                       \
        quad(text ".by_register", by_register);                                                                    \
    } while (0)

static void lanes(void) {
    PAIR("paddb");
    PAIR("paddw");
    PAIR("paddd");
    PAIR("paddq");
    PAIR("paddsb");
    PAIR("paddsw");
    PAIR("paddusb");
    PAIR("paddusw");
    PAIR("psubb");
    PAIR("psubw");
    PAIR("psubd");
    PAIR("psubq");
    PAIR("psubsb");
    PAIR("psubsw");
    PAIR("psubusb");
    PAIR("psubusw");
    PAIR("pmullw");
    PAIR("pmulhw");
    PAIR("pmulhuw");
    PAIR("pmuludq");
    PAIR("pmaddwd");
    PAIR("pcmpeqb");
    PAIR("pcmpeqw");
    PAIR("pcmpeqd");
    PAIR("pcmpgtb");
    PAIR("pcmpgtw");
    PAIR("pcmpgtd");
    PAIR("pand");
    PAIR("pandn");
    PAIR("por");
    PAIR("pxor");
    PAIR("punpcklbw");
    PAIR("punpcklwd");
    PAIR("punpckldq");
    PAIR("punpckhbw");
    PAIR("punpckhwd");
    PAIR("punpckhdq");
    PAIR("packsswb");
    PAIR("packssdw");
    PAIR("packuswb");
    PAIR("pavgb");
    PAIR("pavgw");
    PAIR("pminub");
    PAIR("pmaxub");
    PAIR("pminsw");
    PAIR("pmaxsw");
    PAIR("psadbw");
    SHIFT("psllw", 3);
    SHIFT("pslld", 17);
    SHIFT("psllq", 40);
    SHIFT("psrlw", 15);
    SHIFT("psrld", 1);
    SHIFT("psrlq", 63);
    SHIFT("psraw", 4);
    SHIFT("psrad", 31);
    SHIFT("psraw", 99);
}

static void moves(void) {
    Q shuffled, inserted, from_int, kept_low, stored_quad;
    DWORD extracted, mask, to_int, stored = 0;
    DWORD source = 0x89ABCDEFu;
    unsigned short word = 0x5A5Au;
    __asm__ volatile("movq %1, %%mm0\n\tpshufw $0x1B, %%mm0, %%mm1\n\tmovq %%mm1, %0\n\temms"
                     : "=m"(shuffled)
                     : "m"(a)
                     : "mm0", "mm1");
    quad("pshufw.1b", shuffled);
    __asm__ volatile("movq %1, %%mm2\n\tpextrw $2, %%mm2, %0\n\temms" : "=r"(extracted) : "m"(a) : "mm2");
    line("pextrw.2", extracted);
    __asm__ volatile("movq %1, %%mm3\n\tpinsrw $3, %2, %%mm3\n\tmovq %%mm3, %0\n\temms"
                     : "=m"(inserted)
                     : "m"(a), "m"(word)
                     : "mm3");
    quad("pinsrw.3", inserted);
    __asm__ volatile("movq %1, %%mm4\n\tpmovmskb %%mm4, %0\n\temms" : "=r"(mask) : "m"(a) : "mm4");
    line("pmovmskb", mask);
    __asm__ volatile("movq %2, %%mm5\n\tmovd %3, %%mm5\n\tmovq %%mm5, %0\n\tmovd %%mm5, %1\n\temms"
                     : "=m"(from_int), "=r"(to_int)
                     : "m"(a), "r"(source)
                     : "mm5");
    quad("movd.from_register", from_int);
    line("movd.to_register", to_int);
    __asm__ volatile("movq %2, %%mm6\n\tmovd %%mm6, %0\n\tmovq %%mm6, %1\n\temms"
                     : "=m"(stored), "=m"(stored_quad)
                     : "m"(b)
                     : "mm6");
    line("movd.to_memory", stored);
    quad("movq.to_memory", stored_quad);
    __asm__ volatile("movq %1, %%mm7\n\tmovd %2, %%mm7\n\tmovq %%mm7, %0\n\temms"
                     : "=m"(kept_low)
                     : "m"(a), "m"(source)
                     : "mm7");
    quad("movd.from_memory", kept_low);
}

/* MASKMOVQ: 選ぶ MM の各バイトの上のビットが立つバイトだけを EDI の所へ書く。 */
static void masked(void) {
    unsigned char area[8] = {0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88};
    Q area_value = 0;
    __asm__ volatile("movq %1, %%mm0\n\tmovq %2, %%mm1\n\tmaskmovq %%mm1, %%mm0\n\temms"
                     :
                     : "D"(area), "m"(b), "m"(a)
                     : "mm0", "mm1", "memory");
    for (int i = 7; i >= 0; i--) {
        area_value = area_value << 8 | area[i];
    }
    quad("maskmovq", area_value);
}

/* XMM との移動と、整数と浮動小数点数の変換。 */
static void conversions(void) {
    static const Xmm floats = {{0x3FC00000u, 0xC0200000u, 0x4F000000u, 0x3F800000u}};
    static const Xmm doubles = {{0x00000000u, 0xC0040000u, 0x00000000u, 0x41E00000u}};
    static const Xmm filled = {{0xAAAAAAAAu, 0xBBBBBBBBu, 0xCCCCCCCCu, 0xDDDDDDDDu}};
    static const Q ints = 0xFFFFFFFD00000007ull;
    Xmm to_singles, to_doubles, to_xmm;
    Q rounded, truncated, from_doubles, truncated_doubles, from_xmm;
    DWORD mxcsr;
    DWORD clean = 0x1F80u;
    __asm__ volatile("ldmxcsr %1\n\tmovaps %2, %%xmm0\n\tmovq %3, %%mm0\n\tcvtpi2ps %%mm0, %%xmm0\n\tmovaps %%xmm0, %0\n\temms"
                     : "=m"(to_singles)
                     : "m"(clean), "m"(filled), "m"(ints)
                     : "xmm0", "mm0");
    xmm("cvtpi2ps", &to_singles);
    __asm__ volatile("movaps %1, %%xmm1\n\tcvtpi2pd %2, %%xmm1\n\tmovaps %%xmm1, %0" : "=m"(to_doubles) : "m"(filled), "m"(ints) : "xmm1");
    xmm("cvtpi2pd", &to_doubles);
    __asm__ volatile("ldmxcsr %3\n\tcvtps2pi %4, %%mm1\n\tmovq %%mm1, %0\n\tcvttps2pi %4, %%mm2\n\tmovq %%mm2, %1\n\tstmxcsr %2\n\temms"
                     : "=m"(rounded), "=m"(truncated), "=m"(mxcsr)
                     : "m"(clean), "m"(floats)
                     : "mm1", "mm2");
    quad("cvtps2pi", rounded);
    quad("cvttps2pi", truncated);
    line("cvtps2pi.mxcsr", mxcsr);
    __asm__ volatile("ldmxcsr %3\n\tcvtpd2pi %4, %%mm3\n\tmovq %%mm3, %0\n\tcvttpd2pi %4, %%mm4\n\tmovq %%mm4, %1\n\tstmxcsr %2\n\temms"
                     : "=m"(from_doubles), "=m"(truncated_doubles), "=m"(mxcsr)
                     : "m"(clean), "m"(doubles)
                     : "mm3", "mm4");
    quad("cvtpd2pi", from_doubles);
    quad("cvttpd2pi", truncated_doubles);
    line("cvtpd2pi.mxcsr", mxcsr);
    __asm__ volatile("movaps %2, %%xmm2\n\tmovq %3, %%mm5\n\tmovq2dq %%mm5, %%xmm2\n\tmovaps %%xmm2, %0\n\t"
                     "movaps %2, %%xmm3\n\tmovdq2q %%xmm3, %%mm6\n\tmovq %%mm6, %1\n\temms"
                     : "=m"(to_xmm), "=m"(from_xmm)
                     : "m"(filled), "m"(a)
                     : "xmm2", "xmm3", "mm5", "mm6");
    xmm("movq2dq", &to_xmm);
    quad("movdq2q", from_xmm);
    __asm__ volatile("ldmxcsr %0" : : "m"(clean));
}

/* FSAVE の像の 8 つのレジスタの一つ (10 バイト: 仮数 8 バイト、符号と指数 2 バイト)。 */
static void saved_register(const char *name, const unsigned char *image, int at) {
    const unsigned char *r = image + 28 + 10 * at;
    Q significand = 0;
    for (int i = 7; i >= 0; i--) {
        significand = significand << 8 | r[i];
    }
    put(name);
    put(".exponent=");
    put_hex((DWORD)r[8] | (DWORD)r[9] << 8);
    put("\r\n");
    quad(name, significand);
}

/* MMX と x87 のレジスタの重なり。 */
static void overlap(void) {
    Env before, after_mmx, after_emms, after_push, after_read;
    unsigned char image[108];
    unsigned char extended[10];
    Q one_significand, pi_significand;
    __asm__ volatile("fninit\n\tfnstenv %0" : "=m"(before));
    env_line("init", &before);
    /* 二つの値を積んでから MMX の命令: TOP は 0、タグは全て有効に戻る。 */
    __asm__ volatile("fld1\n\tfldpi\n\tmovq %1, %%mm3\n\tfnstenv %0" : "=m"(after_mmx) : "m"(a) : "mm3", "st", "st(1)");
    env_line("after_mmx", &after_mmx);
    /* FSAVE は像を書いてから x87 を初期化する。MM3 は物理レジスタ R3。 */
    __asm__ volatile("fnsave %0" : "=m"(image));
    saved_register("fsave.r3", image, 3);
    saved_register("fsave.r0", image, 0);
    /* MMX の命令の後、ST(0) (= R0) を x87 として読む。 */
    __asm__ volatile("movq %1, %%mm0\n\tfstpt %0\n\temms" : "=m"(extended) : "m"(b) : "mm0");
    {
        Q significand = 0;
        for (int i = 7; i >= 0; i--) {
            significand = significand << 8 | extended[i];
        }
        line("fstp_mm0.exponent", (DWORD)extended[8] | (DWORD)extended[9] << 8);
        quad("fstp_mm0", significand);
    }
    __asm__ volatile("movq %1, %%mm1\n\temms\n\tfnstenv %0" : "=m"(after_emms) : "m"(a) : "mm1");
    env_line("after_emms", &after_emms);
    /* x87 で積んだ値の仮数を MM で読む (FLD1 は R7、FLDPI は R6 に積む)。 */
    __asm__ volatile("fninit\n\tfld1\n\tfldpi\n\tfnstenv %0" : "=m"(after_push) : : "st", "st(1)");
    env_line("after_push", &after_push);
    __asm__ volatile("movq %%mm7, %0\n\tmovq %%mm6, %1\n\tfnstenv %2\n\temms"
                     : "=m"(one_significand), "=m"(pi_significand), "=m"(after_read)
                     :
                     : "mm6", "mm7");
    quad("mm7_after_fld1", one_significand);
    quad("mm6_after_fldpi", pi_significand);
    env_line("after_read", &after_read);
    __asm__ volatile("fninit");
}

/* 待つ x87 の例外を MMX の命令が受ける (#MF)。ハンドラは記録を残して抜け出す。 */
extern char mf_at[], ud_at[];

static int __cdecl on_escape(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)dispatcher;
    keep(record, frame, ctx, 0);
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static const unsigned short unmask_zero = 0x037Bu;
static const double divisor = 0.0;

static __attribute__((noinline)) void pending_mmx(void) {
    __asm__ volatile("fninit\n\tfldcw %0\n\tfld1\n\tfdivl %1\n\t"
                     "_mf_at:\n\t"
                     "paddb %%mm1, %%mm0\n\t"
                     :
                     : "m"(unmask_zero), "m"(divisor)
                     : "mm0", "st", "memory");
}

static __attribute__((noinline)) void locked_mmx(void) {
    __asm__ volatile("_ud_at:\n\t"
                     ".byte 0xF0, 0x0F, 0xFC, 0xC1\n\t" ::
                         : "mm0", "memory");
}

static void faults(void) {
    Registration frame;
    calls = 0;
    put("mf:\r\n");
    line("  escaped", attempt(&frame, on_escape, pending_mmx));
    __asm__ volatile("fninit");
    line("  code", seen.code);
    line("  address_at_instruction", seen.address == (void *)mf_at ? 1u : 0u);
    line("  eip_at_instruction", context.eip == (DWORD)mf_at ? 1u : 0u);
    calls = 0;
    put("ud:\r\n");
    line("  escaped", attempt(&frame, on_escape, locked_mmx));
    __asm__ volatile("emms\n\tfninit");
    line("  code", seen.code);
    line("  address_at_instruction", seen.address == (void *)ud_at ? 1u : 0u);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mmx: start\r\n");
    features();
    lanes();
    moves();
    masked();
    conversions();
    overlap();
    faults();
    put("mmx: done\r\n");
    ExitProcess(42);
}
