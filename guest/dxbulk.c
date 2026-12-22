/* 一時: 配列の変換が、要素の数と番地と幅のどれで足す順を変えるかを測る。 */
#include "out.h"
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);
typedef DWORD(WINAPI *CALL6)(DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);
#define MOST 70
static DWORD source[MOST * 16 + 8] __attribute__((aligned(16)));
static DWORD answer[MOST * 16 + 8] __attribute__((aligned(16)));
static DWORD place[24] __attribute__((aligned(16)));
void entry(void) {
    static const struct { const char *name; DWORD in, out; } rows[] = {
        {"D3DXPlaneTransformArray", 4, 4}, {"D3DXVec2TransformArray", 2, 4}, {"D3DXVec2TransformCoordArray", 2, 2}, {"D3DXVec3TransformArray", 3, 4},
        {"D3DXVec3TransformCoordArray", 3, 3}, {"D3DXVec4TransformArray", 4, 4}};
    /* 入力の番地のずれ、答えの番地のずれ、行列の番地のずれ、入力の幅の余り、答えの幅の余り、同じ場所か (語)。 */
    static const DWORD ways[][6] = {{0, 0, 0, 0, 0, 0}, {1, 0, 0, 0, 0, 0}, {0, 1, 0, 0, 0, 0}, {0, 0, 1, 0, 0, 0}, {0, 0, 0, 1, 0, 0}, {0, 0, 0, 0, 1, 0},
                                    {0, 0, 0, 4, 4, 0}, {0, 0, 0, 12, 12, 0}, {0, 0, 0, 0, 0, 1}, {1, 1, 1, 0, 0, 0}, {1, 2, 3, 1, 1, 0}, {0, 0, 0, 4, 0, 0}};
    HANDLE module = LoadLibraryA("d3dx9_35.dll");
    DWORD i, w, n, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < sizeof rows / sizeof rows[0]; i++) {
        CALL6 f = (CALL6)GetProcAddress(module, rows[i].name);
        for (w = 0; w < sizeof ways / sizeof ways[0]; w++) {
            const DWORD *way = ways[w];
            DWORD before[4] = {1, 1, 1, 1};
            for (n = 0; n <= MOST; n++) {
                DWORD wide = rows[i].in + way[3], tall = rows[i].out + way[4], *from = source + way[0], *to = answer + way[1], *matrix = place + way[2];
                DWORD mask[4] = {0, 0, 0, 0}, alone;
                if (way[5]) { wide = tall = 4; to = from; }
                for (k = 0; k < 16; k++) { matrix[k] = 0; }
                matrix[0] = matrix[15] = 0x3F800000;
                matrix[4] = 0x33800000;
                if (rows[i].in == 2) { matrix[12] = 0xBF800000; } else { matrix[8] = 0x33800000; matrix[12] = 0x33800000; }
                for (k = 0; k < MOST * wide; k++) { from[k] = 0x3F800000; }
                f((DWORD)to, tall * 4, (DWORD)from, wide * 4, (DWORD)matrix, 1);
                alone = to[0];
                for (k = 0; k < MOST * tall; k++) { to[k] = 0x12345678; }
                for (k = 0; k < MOST * wide; k++) { from[k] = 0x3F800000; }
                f((DWORD)to, tall * 4, (DWORD)from, wide * 4, (DWORD)matrix, n);
                for (k = 0; k < n; k++) { if (to[k * tall] != alone) { mask[k >> 5] |= 1u << (k & 31); } }
                if (mask[0] != before[0] || mask[1] != before[1] || mask[2] != before[2]) {
                    put(rows[i].name); put(" way "); put_hex(w); put(" n "); put_hex(n); put(" : ");
                    put_hex(mask[2]); put(" "); put_hex(mask[1]); put(" "); put_hex(mask[0]); put("\r\n");
                    for (k = 0; k < 3; k++) { before[k] = mask[k]; }
                }
            }
        }
    }
    ExitProcess(42);
}
