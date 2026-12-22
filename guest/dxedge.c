/* 一時: 正規化が 0 を返す長さの境目を二分法で探す。 */
#include "out.h"
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);
typedef DWORD(WINAPI *CALL2)(DWORD, DWORD);
typedef DWORD(WINAPI *CALL3)(DWORD, DWORD, DWORD);
typedef DWORD(WINAPI *CALL4)(DWORD, DWORD, DWORD, DWORD);
static DWORD in[4] __attribute__((aligned(16)));
static DWORD zero[4] __attribute__((aligned(16)));
static DWORD up[4] __attribute__((aligned(16))) = {0, 0x3F800000, 0, 0};
static DWORD answer[16] __attribute__((aligned(16)));
static void *f;
static int kind;
static int nonzero(DWORD x, DWORD y) {
    in[0] = kind == 4 ? 0 : x;
    in[1] = 0;
    in[2] = kind == 4 ? x : 0;
    in[kind == 5 ? 1 : (kind == 4 ? 0 : 1)] = y;
    if (kind == 0) { ((CALL2)f)((DWORD)answer, (DWORD)in); return (answer[0] << 1) != 0; }
    if (kind == 1) { ((CALL3)f)((DWORD)answer, (DWORD)in, 0x3F800000); return (answer[1] << 1) != 0 || (answer[6] << 1) != 0 || (answer[2] << 1) != 0; }
    if (kind == 2) { ((CALL3)f)((DWORD)answer, (DWORD)in, 0x3F800000); return (answer[0] << 1) != 0; }
    if (kind == 4) { ((CALL4)f)((DWORD)answer, (DWORD)zero, (DWORD)in, (DWORD)up); return (answer[10] << 1) != 0; }
    /* x 軸: 上の向きの長さを変える (z は (0, 0, 1))。 */
    { static DWORD at[4] __attribute__((aligned(16))) = {0, 0, 0x3F800000, 0}; static DWORD v[4] __attribute__((aligned(16)));
      v[0] = y; v[1] = x; v[2] = 0; ((CALL4)f)((DWORD)answer, (DWORD)zero, (DWORD)at, (DWORD)v); return (answer[0] << 1) != 0; }
}
void entry(void) {
    static const struct { const char *name; int kind; } rows[] = {
        {"D3DXVec2Normalize", 0}, {"D3DXVec3Normalize", 0}, {"D3DXPlaneNormalize", 0}, {"D3DXVec4Normalize", 0}, {"D3DXMatrixRotationAxis", 1},
        {"D3DXQuaternionRotationAxis", 2}, {"D3DXMatrixLookAtLH", 4}, {"D3DXMatrixLookAtLH", 5}, {"D3DXMatrixLookAtRH", 4}};
    HANDLE module = LoadLibraryA("d3dx9_35.dll");
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < sizeof rows / sizeof rows[0]; i++) {
        DWORD low = 0x00000001, high = 0x3F800000, a, b;
        f = GetProcAddress(module, rows[i].name);
        kind = rows[i].kind;
        put(rows[i].name);
        while (high - low > 1) { DWORD m = low + (high - low) / 2; if (nonzero(m, 0)) high = m; else low = m; }
        put(" x zero "); put_hex(low);
        a = 0x00000001; b = low;
        while (b - a > 1) { DWORD m = a + (b - a) / 2; if (nonzero(low, m)) b = m; else a = m; }
        put(" y zero "); put_hex(a); put("\r\n");
    }
    ExitProcess(42);
}
