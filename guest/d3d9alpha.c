/*
 * Direct3D 9 のアルファの段の計算と逆向きの混ぜ (d3d9): ALPHAOP の MODULATE と ADD (テクスチャのアルファと頂点のアルファ)、
 * SRCBLEND = INVSRCALPHA と DESTBLEND = SRCALPHA。
 *
 * X8R8G8B8 の面と A8R8G8B8 のテクスチャの面へ、等倍と 0.6 倍の座標の矩形を描き、答えと、面の画素の FNV-1a と間を空けた 8 画素を書く。
 */
#include "d3d9trial.h"

static void *frame;
static void *canvas;
static void *level;
static void *readable;

/* 描く先と、乱数の絵と、アルファのある描く先の大きさ。 */
#define WIDE 240u
#define HIGH 180u
#define SIDE 1024u
#define CANVAS 256u

static void show(DWORD color, BOOL zoom) {
    static const DWORD part[6] = {0, 0, WIDE, HIGH, 0, 0x3F800000u};
    DWORD hr;
    SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 0, 0, 1, 0x60204060u, 0x3F800000u, 0);
    SLOT(CALL1, dev, DEVICE9_SET_VIEWPORT)(dev, (DWORD)part);
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    hr = quad(0, 0, WIDE, HIGH, SIDE, 0xFFFFFFFFu, 0xFF000000u);
    hr |= quad(0, 0, WIDE, HIGH, zoom ? 1720 : SIDE, color, 0xFF000000u);
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    line(zoom ? "zoom" : "same", hr);
    line("color", color);
    if (readable == NULL) {
        digest_of(frame, WIDE, HIGH);
    } else {
        digest_in(level, readable, CANVAS, CANVAS, 0xFFFFFFFFu);
    }
}

static void every(void) {
    static const DWORD COLORS[6] = {0xFFFFFFFFu, 0xD4FFFFFFu, 0x80FFFFFFu, 0x2B804020u, 0x00FFFFFFu, 0xF6000000u};
    static const DWORD BLENDS[3][2] = {{5, 6}, {6, 5}, {5, 2}};
    DWORD op, blend, i;
    for (op = 4; op <= 7; op += 3) {
        for (blend = 0; blend < 3; blend++) {
            stage_state(0, 4, op);
            render_state(0x13, BLENDS[blend][0]);
            render_state(0x14, BLENDS[blend][1]);
            line("alphaop", op);
            line("blend", BLENDS[blend][0] << 4 | BLENDS[blend][1]);
            for (i = 0; i < 6; i++) {
                show(COLORS[i], 0);
            }
            show(0xD4FFFFFFu, 1);
        }
    }
}

void entry(void) {
    void *picture;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9alpha: start\r\n");
    open_trial();
    d3d_release("memory", memory);
    SLOT(CALL6, dev, DEVICE9_CREATE_OFFSCREEN_PLAIN_SURFACE)(dev, WIDE, HIGH, D3DFMT_X8R8G8B8, SYSTEMMEM, (DWORD)&memory, 0);
    picture = texture_of(SIDE, SIDE, 0, D3DFMT_A8R8G8B8, MANAGED);
    paint_noise(picture);
    line("rendertarget", SLOT(CALL8, dev, DEVICE9_CREATE_RENDER_TARGET)(dev, WIDE, HIGH, D3DFMT_X8R8G8B8, 0, 0, 1, (DWORD)&frame, 0));
    SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)frame);
    SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, TRIAL_FVF);
    render_state(0x16, 1);
    render_state(0x1D, 1);
    render_state(0x1B, 1);
    sampler_state(5, 2);
    sampler_state(6, 2);
    SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, (DWORD)picture);
    put("frame\r\n");
    every();
    canvas = texture_of(CANVAS, CANVAS, 1, D3DFMT_A8R8G8B8, DEFAULT);
    SLOT(CALL2, canvas, TEXTURE9_GET_SURFACE_LEVEL)(canvas, 0, (DWORD)&level);
    SLOT(CALL6, dev, DEVICE9_CREATE_OFFSCREEN_PLAIN_SURFACE)(dev, CANVAS, CANVAS, D3DFMT_A8R8G8B8, SYSTEMMEM, (DWORD)&readable, 0);
    SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)level);
    put("texture\r\n");
    every();
    SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, 0);
    SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)frame);
    d3d_release("readable", readable);
    d3d_release("level", level);
    d3d_release("canvas", canvas);
    d3d_release("picture", picture);
    d3d_release("frame", frame);
    d3d_release("memory", memory);
    d3d_release("dev", dev);
    d3d_release("d3d", d3d);
    put("d3d9alpha: end\r\n");
    ExitProcess(42);
}
