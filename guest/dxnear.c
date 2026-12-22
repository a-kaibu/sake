/* 一時: 平面と直線の交点が隣の語を読むかと、四元数の行列の積の形を測る。 */
#include "out.h"
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);
typedef DWORD(WINAPI *CALL2)(DWORD, DWORD);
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
/* xmm の全ての欄を値で埋める (呼ぶ前の登録に残った値の影響を見る)。 */
static void fill(DWORD v) {
    static DWORD w[4] __attribute__((aligned(16)));
    w[0] = w[1] = w[2] = w[3] = v;
    __asm__ volatile("movups %0, %%xmm0\n movaps %%xmm0, %%xmm1\n movaps %%xmm0, %%xmm2\n movaps %%xmm0, %%xmm3\n movaps %%xmm0, %%xmm4\n movaps %%xmm0, %%xmm5\n movaps %%xmm0, %%xmm6\n movaps %%xmm0, %%xmm7" : : "m"(w));
}
static void words(const DWORD *w, DWORD n) { DWORD i; for (i = 0; i < n; i++) { put(" "); put_hex(w[i]); } }
void entry(void) {
    static const DWORD odd[] = {0, 1, 0x7F800001, 0x7FC00000, 0x7F800000, 0x7F7FFFFF, 0x3F800001};
    static const DWORD quaternions[][4] = {
        {0x3E4CCCCD, 0x7F7FFFFF, 0, 0}, {0x7F7FFFFF, 0x3E4CCCCD, 0, 0}, {0x3E4CCCCD, 0, 0x7F7FFFFF, 0}, {0x7F7FFFFF, 0, 0x3E4CCCCD, 0},
        {0, 0x3E4CCCCD, 0x7F7FFFFF, 0}, {0, 0x7F7FFFFF, 0x3E4CCCCD, 0}, {0x3E4CCCCD, 0, 0, 0x7F7FFFFF}, {0x7F7FFFFF, 0, 0, 0x3E4CCCCD},
        {0, 0x3E4CCCCD, 0, 0x7F7FFFFF}, {0, 0x7F7FFFFF, 0, 0x3E4CCCCD}, {0, 0, 0x3E4CCCCD, 0x7F7FFFFF}, {0, 0, 0x7F7FFFFF, 0x3E4CCCCD}};
    HANDLE module = LoadLibraryA("d3dx9_35.dll");
    CALL4 cross = (CALL4)GetProcAddress(module, "D3DXPlaneIntersectLine");
    CALL2 turn = (CALL2)GetProcAddress(module, "D3DXMatrixRotationQuaternion");
    DWORD i, k, a;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (a = 0; a < 4; a++) {
        for (k = 0; k < 4; k++) {
            for (i = 0; i < sizeof odd / sizeof odd[0]; i++) {
                DWORD *f = from + a, *t = to + a, s;
                f[0] = 0x3F800000; f[1] = 0x40000000; f[2] = 0x3F800000; f[3] = 0;
                t[0] = 0xBF800000; t[1] = 0xC0000000; t[2] = 0x3F800000; t[3] = 0;
                if (k == 0) { f[3] = odd[i]; }
                if (k == 1) { t[3] = odd[i]; }
                answer[3] = 0x5555;
                fill(k == 2 ? odd[i] : 0);
                clear();
                plane[4] = k == 3 ? odd[i] : 0;
                cross((DWORD)answer, (DWORD)plane, (DWORD)f, (DWORD)t);
                s = status();
                put("line "); put_hex(a); put(" "); put_hex(k); put(" "); put_hex(odd[i]); put(" :"); put_hex(s); words(answer, 4); put("\r\n");
            }
        }
    }
    for (i = 0; i < sizeof quaternions / sizeof quaternions[0]; i++) {
        turn((DWORD)answer, (DWORD)quaternions[i]);
        put("quaternion "); put_hex(i); put(" :"); words(answer, 11); put("\r\n");
    }
    ExitProcess(42);
}
