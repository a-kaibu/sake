/* 一時: 平面と直線の交点が隣の語を読むかと、四元数の行列の積の形を測る。 */
#include "out.h"
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);
typedef DWORD(WINAPI *CALL4)(DWORD, DWORD, DWORD, DWORD);
static DWORD plane[8] __attribute__((aligned(16))) = {0x3F800000, 0x40000000, 0x40400000, 0x3F000000};
static DWORD from[12] __attribute__((aligned(16)));
static DWORD to[12] __attribute__((aligned(16)));
static DWORD answer[20] __attribute__((aligned(16)));
static DWORD status(void) {
    DWORD m = 0;
    __asm__ volatile("stmxcsr %0" : "=m"(m));
    return m & 0x3Fu;
}
static void clear(void) {
    DWORD m = 0x1F80;
    __asm__ volatile("ldmxcsr %0" : : "m"(m));
    __asm__ volatile("fnclex");
}
static DWORD bank[8][4] __attribute__((aligned(16)));
static void fill(void) {
    __asm__ volatile("movaps (%0), %%xmm0\n movaps 16(%0), %%xmm1\n movaps 32(%0), %%xmm2\n movaps 48(%0), %%xmm3\n movaps 64(%0), %%xmm4\n movaps 80(%0), %%xmm5\n movaps 96(%0), %%xmm6\n movaps 112(%0), %%xmm7" : : "r"(bank));
}
static void words(const DWORD *w, DWORD n) { DWORD i; for (i = 0; i < n; i++) { put(" "); put_hex(w[i]); } }
void entry(void) {
    static const DWORD odd[] = {1, 0x7F800001, 0x7FC00000, 0x7F800000, 0xFF800000, 0x7F7FFFFF, 0x3F800001, 0x3F8FFFFF};
    static const DWORD rest[] = {0, 0x3F800000, 0x7F800000, 0xFF800000, 0x7F7FFFFF};
    HANDLE module = LoadLibraryA("d3dx9_35.dll");
    CALL4 cross = (CALL4)GetProcAddress(module, "D3DXPlaneIntersectLine");
    DWORD i, k, a;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (a = 0; a < sizeof rest / sizeof rest[0]; a++) {
        for (k = 0; k < 32; k++) {
            for (i = 0; i < sizeof odd / sizeof odd[0]; i++) {
                DWORD s, n;
                from[0] = 0x3F800000; from[1] = 0x40000000; from[2] = 0x3F800000;
                to[0] = 0xBF800000; to[1] = 0xC0000000; to[2] = 0x3F800000;
                for (n = 0; n < 32; n++) { bank[n / 4][n % 4] = rest[a]; }
                bank[k / 4][k % 4] = odd[i];
                clear();
                fill();
                cross((DWORD)answer, (DWORD)plane, (DWORD)from, (DWORD)to);
                s = status();
                put("line "); put_hex(rest[a]); put(" "); put_hex(k); put(" "); put_hex(odd[i]); put(" :"); put_hex(s); put("\r\n");
            }
        }
    }
    ExitProcess(42);
}
