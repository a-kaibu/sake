/* Direct2D のウィンドウの描画先へ描いて、見えた画素を書くゲストの共通の部分。 */
#ifndef SAKE_GUEST_D2DPAINT_H
#define SAKE_GUEST_D2DPAINT_H

#include "d2dtarget.h"
#include "gdi.h"

IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);

#define WIDE 24
#define TALL 16
#define PER_PRIMITIVE 0u
#define ALIASED 1u
#define NEAREST 0u
#define LINEAR 1u

static void *target;

static inline DWORD bits(float value) {
    union {
        float value;
        DWORD bits;
    } got;
    got.value = value;
    return got.bits;
}

/* ウィンドウの画素を行ごとに、赤・緑・青の 6 桁で書く。 */
static inline void show(const char *name, DWORD hr) {
    static const char digits[] = "0123456789ABCDEF";
    static char rows[2][WIDE * 7 + 8];
    HDC dc = GetDC(window);
    int x, y, i, now = 0;
    line(name, hr);
    for (y = 0; y < TALL; y++) {
        char *row = rows[now];
        int same = y > 0;
        for (x = 0; x < WIDE; x++) {
            DWORD color = GetPixel(dc, x, y);
            row[x * 7] = ' ';
            for (i = 0; i < 3; i++) {
                row[x * 7 + 1 + i * 2] = digits[(color >> (i * 8 + 4)) & 15];
                row[x * 7 + 2 + i * 2] = digits[(color >> (i * 8)) & 15];
            }
        }
        row[WIDE * 7] = 0;
        for (i = 0; same && i < WIDE * 7; i++) {
            same = rows[0][i] == rows[1][i];
        }
        put(same ? " =" : row);
        put("\r\n");
        now = 1 - now;
    }
    ReleaseDC(window, dc);
}

static inline void clear(void *to, float red, float green, float blue, float alpha) {
    float color[4];
    color[0] = red;
    color[1] = green;
    color[2] = blue;
    color[3] = alpha;
    SLOT(CALL1, to, TARGET_CLEAR)(to, (DWORD)color);
}

/* 描き始めて、同じ下地 (0.25, 0.5, 0.75) で塗る。 */
static inline void start(void) {
    begin(target);
    clear(target, 0.25f, 0.5f, 0.75f, 1.0f);
}

static inline void *solid(void *from, float red, float green, float blue, float alpha) {
    void *made = NULL;
    float color[4];
    color[0] = red;
    color[1] = green;
    color[2] = blue;
    color[3] = alpha;
    SLOT(CALL3, from, TARGET_CREATE_SOLID_COLOR_BRUSH)(from, (DWORD)color, 0, (DWORD)&made);
    return made;
}

static inline void rectangle(void *to, float left, float top, float right, float bottom, void *brush) {
    float place[4];
    place[0] = left;
    place[1] = top;
    place[2] = right;
    place[3] = bottom;
    SLOT(CALL2, to, TARGET_FILL_RECTANGLE)(to, (DWORD)place, (DWORD)brush);
}

static inline void transform(void *to, float xx, float xy, float yx, float yy, float x, float y) {
    float matrix[6];
    matrix[0] = xx;
    matrix[1] = xy;
    matrix[2] = yx;
    matrix[3] = yy;
    matrix[4] = x;
    matrix[5] = y;
    SLOT(CALL1, to, TARGET_SET_TRANSFORM)(to, (DWORD)matrix);
}

static inline void smoothing(DWORD mode) {
    SLOT(CALL1, target, TARGET_SET_ANTIALIAS_MODE)(target, mode);
}

static inline void clip(float left, float top, float right, float bottom, DWORD mode) {
    float place[4];
    place[0] = left;
    place[1] = top;
    place[2] = right;
    place[3] = bottom;
    SLOT(CALL2, target, TARGET_PUSH_AXIS_ALIGNED_CLIP)(target, (DWORD)place, mode);
}

static inline void unclip(void) {
    SLOT(CALL0, target, TARGET_POP_AXIS_ALIGNED_CLIP)(target);
}

static inline void release(void *object) {
    SLOT(CALL0, object, D3D9_RELEASE)(object);
}

static inline void *bitmap_from(DWORD width, DWORD height, const DWORD *data, DWORD format, DWORD alpha, float dots) {
    void *made = NULL;
    DWORD properties[4];
    properties[0] = format;
    properties[1] = alpha;
    properties[2] = bits(dots);
    properties[3] = bits(dots);
    SLOT(CALL6, target, TARGET_CREATE_BITMAP)(target, width, height, (DWORD)data, width * 4, (DWORD)properties, (DWORD)&made);
    return made;
}

static inline void draw_bitmap(void *to, void *bitmap, const float *place, float opacity, DWORD mode, const float *source) {
    SLOT(CALL5, to, TARGET_DRAW_BITMAP)(to, (DWORD)bitmap, (DWORD)place, bits(opacity), mode, (DWORD)source);
}

static const DWORD picture[16] = {
    0xFFFF0000u, 0xFF00FF00u, 0xFF0000FFu, 0xFFFFFFFFu, 0x80400000u, 0x80004000u, 0x80000040u, 0x80808080u,
    0xFF123456u, 0xFF654321u, 0x00000000u, 0x40404040u, 0xFFFFFF00u, 0xFF00FFFFu, 0xFFFF00FFu, 0xFF000000u,
};

/* 24 x 16 画素のクライアントのウィンドウと、それに描く描画先を作る。 */
static inline void paint_start(const char *name) {
    static const DWORD properties[7] = {0, 0, 0, 0, 0, 0, 0};
    DWORD place[4];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    target_start_at(name, 320, 30, WIDE, TALL);
    place[0] = (DWORD)window;
    place[1] = WIDE;
    place[2] = TALL;
    place[3] = 0;
    line("target", target_with(properties, place, &target));
}

#endif
