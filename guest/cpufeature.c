/*
 * 処理器の機能の問い合わせの縦断シナリオ (kernel32 の IsProcessorFeaturePresent)。MSVC の C のランタイム
 * (2012 以降の __isa_available_init・_set_fpsr) と多くの体験版の起動が最初に呼ぶ。
 *
 * 答えは CPU で変わるので、CPU の機能に結びつく番号は値そのものでなく「同じ処理器の CPUID (と FXSAVE の
 * MXCSR_MASK) から決めた値と一致するか」を書く。CPU に依らない番号 (OS が決める番号と、x86 に無い ARM などの
 * 番号) は値そのものを書く。CPUID から決める規則:
 * - 2 CX8 (番号 1 の EDX 8)・3 MMX (EDX 23)・6 SSE (EDX 25)・8 TSC (EDX 4)・10 SSE2 (EDX 26)
 * - 7 3DNow! (番号 0x80000001 の EDX 31。拡張の最大の番号が足りなければ 0)・32 RDTSCP (同じ EDX 27)
 * - 13 SSE3 (番号 1 の ECX 0)・14 CMPXCHG16B (ECX 13)・36 SSSE3 (ECX 9)・37 SSE4.1 (ECX 19)・38 SSE4.2 (ECX 20)・
 *   28 RDRAND (ECX 30)・17 XSAVE (ECX 26 と OSXSAVE の ECX 27)・39 AVX (OSXSAVE と ECX 28 と XCR0 の 6 のビット)
 * - 40 AVX2 (番号 7 の EBX 5 と AVX)・41 AVX512F (EBX 16 と OSXSAVE と XCR0 の 0xE6)・42 ERMS (EBX 9)・
 *   33 RDPID (番号 7 の ECX 22)・22 RDWRFSGSBASE (番号 7 の EBX 0)・60 BMI2 (番号 7 の EBX 8)・61 MOVDIR64B (番号 7 の ECX 28、CI の実行機で 0 と 1 に分かれた)。番号 7 は最大の番号が
 *   7 以上のときだけ読む
 * 21 (VIRT_FIRMWARE_ENABLED) は実行機で 0 と 1 に分かれ (CI の実行機の機種で違い、808 は 0)、CPUID の VMX のビットとも
 * 揃わなかった (OS とファームウェアの設定で決まる) ので、値を書かない。
 * 11 (DAZ) は CPU が DAZ を持っても (FXSAVE の MXCSR_MASK のビット 6) 実機は 0 を返したので、値そのものを書く。
 * 32 ビットのプロセスでは 15 (64 ビットの CMPXCHG128) は 0 とみなす。
 */
#include "out.h"

IMPORT BOOL WINAPI IsProcessorFeaturePresent(DWORD feature);

#define MARK 1234u

static DWORD bit(DWORD value, int at) {
    return (value >> at) & 1u;
}

static void cpuid(DWORD leaf, DWORD regs[4]) {
    DWORD a = leaf, b, c = 0, d;
    __asm__ volatile("cpuid" : "+a"(a), "=b"(b), "+c"(c), "=d"(d));
    regs[0] = a;
    regs[1] = b;
    regs[2] = c;
    regs[3] = d;
}

/* CPUID から決めた答え (番号が CPU に結びつかなければ 2)。 */
static DWORD derived[64];

static void derive(void) {
    DWORD zero[4], one[4], seven[4] = {0, 0, 0, 0}, ext0[4], ext1[4] = {0, 0, 0, 0};
    DWORD xcr0 = 0, osxsave, avx;
    int i;
    for (i = 0; i < 64; i++) {
        derived[i] = 2;
    }
    cpuid(0, zero);
    cpuid(1, one);
    if (zero[0] >= 7) {
        cpuid(7, seven);
    }
    cpuid(0x80000000u, ext0);
    if (ext0[0] >= 0x80000001u && ext0[0] < 0x90000000u) {
        cpuid(0x80000001u, ext1);
    }
    osxsave = bit(one[2], 27);
    if (osxsave) {
        DWORD high;
        __asm__ volatile("xgetbv" : "=a"(xcr0), "=d"(high) : "c"(0));
    }
    avx = osxsave && bit(one[2], 28) && (xcr0 & 6u) == 6u;
    derived[2] = bit(one[3], 8);
    derived[3] = bit(one[3], 23);
    derived[6] = bit(one[3], 25);
    derived[7] = bit(ext1[3], 31);
    derived[8] = bit(one[3], 4);
    derived[10] = bit(one[3], 26);
    derived[13] = bit(one[2], 0);
    derived[14] = bit(one[2], 13);
    derived[15] = 0;
    derived[17] = bit(one[2], 26) && osxsave;
    derived[22] = bit(seven[1], 0);
    derived[28] = bit(one[2], 30);
    derived[32] = bit(ext1[3], 27);
    derived[33] = bit(seven[2], 22);
    derived[36] = bit(one[2], 9);
    derived[37] = bit(one[2], 19);
    derived[38] = bit(one[2], 20);
    derived[39] = avx;
    derived[40] = avx && bit(seven[1], 5);
    derived[41] = osxsave && bit(seven[1], 16) && (xcr0 & 0xE6u) == 0xE6u;
    derived[42] = bit(seven[1], 9);
    derived[60] = bit(seven[1], 8);
    derived[61] = bit(seven[2], 28);
}

static void query(const char *name, DWORD feature) {
    DWORD got, error;
    SetLastError(MARK);
    got = (DWORD)IsProcessorFeaturePresent(feature);
    error = GetLastError();
    put(name);
    put_hex(feature);
    if (feature == 21) {
        put(" machine_dependent");
    } else if (feature < 64 && derived[feature] != 2) {
        put(got == derived[feature] ? " matches_cpuid" : " differs_from_cpuid");
    } else {
        put("=");
        put_hex(got);
    }
    if (error != MARK) {
        put(" error=");
        put_hex(error);
    }
    put("\r\n");
}

void entry(void) {
    DWORD feature;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("cpufeature: start\r\n");
    derive();
    for (feature = 0; feature < 80; feature++) {
        query("pf.", feature);
    }
    query("pf.", 0x100u);
    query("pf.", 0x7FFFFFFFu);
    query("pf.", 0xFFFFFFFFu);
    put("cpufeature: end\r\n");
    ExitProcess(42);
}
