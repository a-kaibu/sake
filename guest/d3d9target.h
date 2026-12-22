/* Direct3D 9 の描画を測るゲストの共通部: 窓の装置を作り、描く先を SYSTEMMEM の面に写して読む。 */
#ifndef SAKE_GUEST_D3D9TARGET_H
#define SAKE_GUEST_D3D9TARGET_H

#include "out.h"
#include "gdi.h"
#include "paint.h"
#include "d3d9.h"

/* clang が浮動小数点を使う翻訳単位に付ける印。 */
int _fltused = 0;

IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);

#define DEFAULT 0u
#define MANAGED 1u
#define SYSTEMMEM 2u

/* D3DFVF_XYZRHW | D3DFVF_DIFFUSE | D3DFVF_TEX1 の頂点 (28 バイト)。 */
typedef struct {
    float x, y, z, rhw;
    DWORD color;
    float u, v;
} CORNER;
#define CORNER_FVF 0x144u

static void *d3d;
static void *dev;
static HWND window;
static void *target;
static void *memory;

static inline DWORD count_of(void *object) {
    SLOT(CALL0, object, D3D9_ADD_REF)(object);
    return SLOT(CALL0, object, D3D9_RELEASE)(object);
}

/* 体験版 47d8 と同じ引数の装置: 裏の面は窓の大きさ、COPY、MULTITHREADED | HARDWARE_VERTEXPROCESSING。 */
static inline void open_device(DWORD cx, DWORD cy) {
    HINSTANCE instance = GetModuleHandleA(NULL);
    WNDCLASSA wc;
    RECT rect;
    DWORD words[14];
    DWORD hr;
    wc.style = 0;
    wc.proc = DefWindowProcA;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeD3d9target";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeD3d9target", "d3d9", 0x80000000u, 0, 0, (int)cx, (int)cy, NULL, NULL, instance, NULL);
    GetClientRect(window, &rect);
    line("client.cx", (DWORD)rect.right);
    line("client.cy", (DWORD)rect.bottom);
#ifdef WARP12
    d3d = warp_factory();
#else
    d3d = Direct3DCreate9(32);
#endif
    d3d_fill(words, 14, 0);
    words[3] = 1;
    words[6] = 3;
    words[7] = (DWORD)window;
    words[8] = 1;
    words[10] = 80;
    hr = d3d == NULL ? 1 : SLOT(CALL6, d3d, D3D9_CREATE_DEVICE)(d3d, 0, 1, (DWORD)window, 0x44, (DWORD)words, (DWORD)&dev);
    line("device", hr);
    if (hr != 0) {
        ExitProcess(1);
    }
    SLOT(CALL2, dev, DEVICE9_GET_RENDER_TARGET)(dev, 0, (DWORD)&target);
    line("memory", SLOT(CALL6, dev, DEVICE9_CREATE_OFFSCREEN_PLAIN_SURFACE)(dev, cx, cy, D3DFMT_X8R8G8B8, SYSTEMMEM, (DWORD)&memory, 0));
}

static inline void *texture_of(DWORD w, DWORD h, DWORD usage, DWORD format, DWORD pool) {
    void *made = NULL;
    DWORD hr = SLOT(CALL8, dev, DEVICE9_CREATE_TEXTURE)(dev, w, h, 1, usage, format, pool, (DWORD)&made, 0);
    if (hr != 0) {
        line("texture.failed", hr);
        ExitProcess(2);
    }
    return made;
}

static inline BYTE *lock_level(void *texture, DWORD flags, DWORD *pitch) {
    DWORD locked[2] = {0, 0};
    DWORD hr = SLOT(CALL4, texture, TEXTURE9_LOCK_RECT)(texture, 0, (DWORD)locked, 0, flags);
    if (hr != 0) {
        line("lock.failed", hr);
        ExitProcess(3);
    }
    *pitch = locked[0];
    return (BYTE *)locked[1];
}

static inline void unlock_level(void *texture) {
    SLOT(CALL1, texture, TEXTURE9_UNLOCK_RECT)(texture, 0);
}

/* 描く先を写した面を Lock したもの。読み終えたら close_target。 */
static inline BYTE *read_target(DWORD *pitch) {
    DWORD locked[2] = {0, 0};
    DWORD hr = SLOT(CALL2, dev, DEVICE9_GET_RENDER_TARGET_DATA)(dev, (DWORD)target, (DWORD)memory);
    if (hr == 0) {
        hr = SLOT(CALL3, memory, SURFACE9_LOCK_RECT)(memory, (DWORD)locked, 0, 0x10);
    }
    if (hr != 0) {
        line("read.failed", hr);
        ExitProcess(4);
    }
    *pitch = locked[0];
    return (BYTE *)locked[1];
}

static inline void close_target(void) {
    SLOT(CALL0, memory, SURFACE9_UNLOCK_RECT)(memory);
}

static inline DWORD word_at(const BYTE *bits, DWORD pitch, DWORD x, DWORD y) {
    return *(const DWORD *)(bits + y * pitch + 4 * x);
}

/* 決まった並びの乱数。 */
static inline DWORD noise(DWORD x, DWORD y) {
    DWORD v = x * 0x9E3779B1u + y * 0x85EBCA77u + 0x12345u;
    v ^= v >> 15;
    v *= 0x2C1B3C6Du;
    v ^= v >> 12;
    v *= 0x297A2D39u;
    v ^= v >> 15;
    return v;
}

static inline void render_state(DWORD state, DWORD value) {
    SLOT(CALL2, dev, DEVICE9_SET_RENDER_STATE)(dev, state, value);
}

static inline void stage_state(DWORD stage, DWORD state, DWORD value) {
    SLOT(CALL3, dev, DEVICE9_SET_TEXTURE_STAGE_STATE)(dev, stage, state, value);
}

static inline void sampler_state(DWORD state, DWORD value) {
    SLOT(CALL3, dev, DEVICE9_SET_SAMPLER_STATE)(dev, 0, state, value);
}

static void *corners;

/* 頂点を頂点バッファ (DEFAULT・WRITEONLY、体験版 47d8 と同じ) に書き、`primitive` を `count` 個描く。 */
static inline DWORD draw(DWORD primitive, DWORD count, const CORNER *list, DWORD vertices) {
    BYTE *bits = NULL;
    const BYTE *from = (const BYTE *)list;
    DWORD i;
    if (corners == NULL) {
        SLOT(CALL6, dev, DEVICE9_CREATE_VERTEX_BUFFER)(dev, 64 * sizeof(CORNER), 8, CORNER_FVF, DEFAULT, (DWORD)&corners, 0);
    }
    SLOT(CALL4, corners, VERTEXBUFFER9_LOCK)(corners, 0, 0, (DWORD)&bits, 0);
    for (i = 0; i < vertices * sizeof(CORNER); i++) {
        bits[i] = from[i];
    }
    SLOT(CALL0, corners, VERTEXBUFFER9_UNLOCK)(corners);
    SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, CORNER_FVF);
    SLOT(CALL4, dev, DEVICE9_SET_STREAM_SOURCE)(dev, 0, (DWORD)corners, 0, sizeof(CORNER));
    return SLOT(CALL3, dev, DEVICE9_DRAW_PRIMITIVE)(dev, primitive, 0, count);
}

static inline void corner(CORNER *to, float x, float y, DWORD color, float u, float v) {
    to->x = x;
    to->y = y;
    to->z = 0;
    to->rhw = 1;
    to->color = color;
    to->u = u;
    to->v = v;
}

/* 三角形ストリップ 2 枚の矩形。 */
static inline DWORD draw_quad(const float place[4], const float tex[4], DWORD color) {
    CORNER list[4];
    corner(&list[0], place[0], place[1], color, tex[0], tex[1]);
    corner(&list[1], place[2], place[1], color, tex[2], tex[1]);
    corner(&list[2], place[0], place[3], color, tex[0], tex[3]);
    corner(&list[3], place[2], place[3], color, tex[2], tex[3]);
    return draw(5, 2, list, 4);
}

static inline void clear_target(DWORD color) {
    SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 0, 0, 1, color, 0x3F800000u, 0);
}

static inline void close_device(void) {
    if (corners != NULL) {
        d3d_release("corners.release", corners);
    }
    d3d_release("memory.release", memory);
    d3d_release("target.release", target);
    d3d_release("dev.release", dev);
    d3d_release("d3d.release", d3d);
}

#endif
