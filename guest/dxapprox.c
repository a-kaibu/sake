/* 一時: CI の CPU の名前と、RSQRTSS・RCPSS の答えの表。 */
#include "out.h"
static char text[16];
static void words(const DWORD *w, DWORD n) { DWORD x; WriteFile(out, w, n * 4, &x, NULL); }
static DWORD table[8192];
static DWORD rsq(DWORD v) { DWORD r; __asm__ volatile("movss %1, %%xmm0\n rsqrtss %%xmm0, %%xmm0\n movss %%xmm0, %0" : "=m"(r) : "m"(v)); return r; }
static DWORD rcp(DWORD v) { DWORD r; __asm__ volatile("movss %1, %%xmm0\n rcpss %%xmm0, %%xmm0\n movss %%xmm0, %0" : "=m"(r) : "m"(v)); return r; }
__declspec(noreturn) void entry(void) {
    DWORD leaf, i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    (void)text;
    for (leaf = 0x80000002u; leaf <= 0x80000004u; leaf++) {
        DWORD r[4];
        __asm__ volatile("cpuid" : "=a"(r[0]), "=b"(r[1]), "=c"(r[2]), "=d"(r[3]) : "a"(leaf), "c"(0));
        words(r, 4);
    }
    for (k = 0; k < 6; k++) {
        DWORD low = k & 1u ? 1023u : 0u;
        for (i = 0; i < 8192; i++) {
            DWORD v = (k < 2 ? 0x3F800000u : k < 4 ? 0x40000000u : 0x3F800000u) | i << 10 | low;
            table[i] = k < 4 ? rsq(v) : rcp(v);
        }
        words(table, 8192);
    }
    ExitProcess(0);
}
