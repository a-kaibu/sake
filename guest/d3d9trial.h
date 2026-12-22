/* 体験版 e155 (NeXAS) の順で Direct3D 9 の画面を描くゲストの共通部: ウィンドウの装置、FVF 0x1C4 の矩形、面の要約。 */
#ifndef SAKE_GUEST_D3D9TRIAL_H
#define SAKE_GUEST_D3D9TRIAL_H

#include "d3d9target.h"

#define TRIAL_FVF 0x1C4u

typedef struct {
    float x, y, z, rhw;
    DWORD color, specular;
    float u, v;
} VERTEX;

/* 描く先 `surface` を同じ形の SYSTEMMEM の面 `into` へ写し、`mask` のビットの FNV-1a と、間を空けた 8 画素を書く。 */
static inline void digest_in(void *surface, void *into, DWORD cx, DWORD cy, DWORD mask) {
    DWORD locked[2] = {0, 0};
    DWORD some[8];
    DWORD hash = 0x811C9DC5u;
    DWORD x, y;
    DWORD hr = SLOT(CALL2, dev, DEVICE9_GET_RENDER_TARGET_DATA)(dev, (DWORD)surface, (DWORD)into);
    if (hr != 0 || SLOT(CALL3, into, SURFACE9_LOCK_RECT)(into, (DWORD)locked, 0, 0x10) != 0) {
        line("  unread", hr);
        return;
    }
    for (y = 0; y < cy; y++) {
        for (x = 0; x < cx; x++) {
            hash = (hash ^ (word_at((const BYTE *)locked[1], locked[0], x, y) & mask)) * 0x01000193u;
        }
    }
    for (x = 0; x < 8; x++) {
        some[x] = word_at((const BYTE *)locked[1], locked[0], (40 + 97 * x) % cx, (30 + 73 * x) % cy) & mask;
    }
    SLOT(CALL0, into, SURFACE9_UNLOCK_RECT)(into);
    d3d_words("  digest", hash, some, 8);
}

/* 800x600 の X8R8G8B8 の面の要約。 */
static inline void digest_of(void *surface, DWORD cx, DWORD cy) {
    digest_in(surface, memory, cx, cy, 0xFFFFFFu);
}

/* 体験版と同じ矩形: 位置は画素の角から 0.5 引き、テクスチャの座標は等倍。 */
static inline DWORD quad(DWORD x, DWORD y, DWORD cx, DWORD cy, DWORD size, DWORD color, DWORD specular) {
    VERTEX list[4];
    DWORD i;
    for (i = 0; i < 4; i++) {
        DWORD right = i & 1u, low = i >> 1;
        list[i].x = (float)(x + right * cx) - 0.5f;
        list[i].y = (float)(y + low * cy) - 0.5f;
        list[i].z = 0;
        list[i].rhw = 1;
        list[i].color = color;
        list[i].specular = specular;
        list[i].u = (float)(right * cx) / (float)size;
        list[i].v = (float)(low * cy) / (float)size;
    }
    return SLOT(CALL4, dev, DEVICE9_DRAW_PRIMITIVE_UP)(dev, 5, 2, (DWORD)list, sizeof(VERTEX));
}

static inline void open_trial(void) {
    HINSTANCE instance = GetModuleHandleA(NULL);
    WNDCLASSA wc = { 0, DefWindowProcA, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeD3d9trial" };
    DWORD words[14];
    wc.instance = instance;
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeD3d9trial", "d3d9", 0x80000000u, 0, 0, 800, 600, NULL, NULL, instance, NULL);
    d3d = Direct3DCreate9(32);
    d3d_fill(words, 14, 0);
    words[2] = D3DFMT_X8R8G8B8;
    words[6] = 1;
    words[8] = 1;
    words[11] = 1;
    words[13] = 0x80000000u;
    d3d_words("device", SLOT(CALL6, d3d, D3D9_CREATE_DEVICE)(d3d, 0, 1, (DWORD)window, 0x24, (DWORD)words, (DWORD)&dev), words, 7);
    if (dev == NULL) {
        ExitProcess(1);
    }
    SLOT(CALL6, dev, DEVICE9_CREATE_OFFSCREEN_PLAIN_SURFACE)(dev, 800, 600, D3DFMT_X8R8G8B8, SYSTEMMEM, (DWORD)&memory, 0);
}

/* 1024x1024 の乱数の絵 `made` の一番大きい段を埋める。 */
static inline void paint_noise(void *made) {
    DWORD pitch, x, y;
    BYTE *bits = lock_level(made, 0, &pitch);
    for (y = 0; y < 1024; y++) {
        for (x = 0; x < 1024; x++) {
            *(DWORD *)(bits + y * pitch + 4 * x) = noise(x, y);
        }
    }
    unlock_level(made);
}

#endif
