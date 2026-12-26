/*
 * Direct3D 9 の傾いた三角形の画素の値と、描く先の端での切り方 (d3d9): FVF 0x1C4、線形の標本、端数のある位置。
 *
 * 隣り合うテクセルが 0 と 255 の絵で混ぜる重みを (青は横、緑は縦) 測る。回して拡大・縮小した四角形、乱数の三角形の並び・帯・扇、横の揃った帯、
 * 裏の向きを描かない帯を、端の外にも頂点を置いて描き、それぞれ面の画素の FNV-1a と間を空けた 8 画素を書く。最後に、同じ頂点を番号で分け持つ
 * インデックス付きの並び・帯・扇を描く。
 */
#include "d3d9trial.h"

/* 描く先の大きさ。 */
static const WORD SIZES[4][2] = {{160, 120}, {128, 128}, {201, 151}, {320, 180}};

static void *back;
static void *frame;
static DWORD wide, high;

/* 一辺 256 の、値が一つおきに 0 と 255 の絵か、乱数の絵。 */
static void *picture(BOOL ramp) {
    void *made = texture_of(256, 256, 0, D3DFMT_A8R8G8B8, MANAGED);
    DWORD pitch, x, y;
    BYTE *bits = lock_level(made, 0, &pitch);
    for (y = 0; y < 256; y++) {
        for (x = 0; x < 256; x++) {
            *(DWORD *)(bits + y * pitch + 4 * x) = ramp ? 0xFF000000u | (y & 1 ? 0xFF00u : 0u) | (x & 1 ? 0xFFu : 0u) : noise(x, y);
        }
    }
    unlock_level(made);
    return made;
}

/* 0 から 1 の乱数。 */
static float random(void) {
    static DWORD seed = 20261222;
    seed = seed * 1664525u + 1013904223u;
    return (float)(int)(seed >> 12) / 1048576.0f;
}

/* `list` の頂点から、型 `kind` の `faces` 個の三角形を描く。 */
static void drawn(const char *name, DWORD kind, DWORD faces, const VERTEX *list) {
    DWORD hr;
    SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 0, 0, 1, 0x204060u, 0x3F800000u, 0);
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    hr = SLOT(CALL4, dev, DEVICE9_DRAW_PRIMITIVE_UP)(dev, kind, faces, (DWORD)list, sizeof(VERTEX));
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    line(name, hr);
    digest_of(frame, wide, high);
}

static void vertex(VERTEX *at, float x, float y, float u, float v) {
    at->x = x;
    at->y = y;
    at->z = 1;
    at->rhw = 1;
    at->color = 0xFFFFFFFFu;
    at->specular = 0xFF000000u;
    at->u = u;
    at->v = v;
}

/* 中心の周りに回して大きさを変えた四角形。 */
static void turned(const char *name) {
    VERTEX list[4];
    DWORD i;
    float x = random() * (float)(int)wide, y = random() * (float)(int)high;
    float across = random() * 100 - 50, down = random() * 100 - 50;
    float size = 0.25f + random() / 2;
    for (i = 0; i < 4; i++) {
        float right = i & 1u ? 1 : -1, low = i >> 1 ? 1 : -1;
        vertex(&list[i], x + right * across - low * down, y + right * down + low * across, i & 1u ? size : 0, i >> 1 ? size : 0);
    }
    drawn(name, 5, 2, list);
}

/* 近い所をたどる乱数の頂点をつなぐ三角形。`step` が 0 でなければ、位置をその間隔に揃える。 */
static void joined(const char *name, DWORD kind, DWORD count, DWORD faces, float step) {
    VERTEX list[9];
    DWORD k;
    float x = (random() * 1.25f - 0.125f) * (float)(int)wide, y = (random() * 1.25f - 0.125f) * (float)(int)high;
    for (k = 0; k < count; k++) {
        float left = x + random() * 100 - 50, top = y + random() * 100 - 50;
        x += random() * 40 - 20;
        y += random() * 40 - 20;
        if (step > 0) {
            left = (float)(int)(left / step) * step + 0.3f;
            top = (float)(int)(top / step) * step + 0.7f;
        }
        vertex(&list[k], left, top, random(), random());
    }
    drawn(name, kind, faces, list);
}

/* 端の内外に置いた 6 頂点を、乱数の番号で分け持つ三角形。番号は 16 ビット (D3DFMT_INDEX16 = 101)。 */
static void shared(const char *name, DWORD kind, DWORD count, DWORD faces) {
    VERTEX list[6];
    WORD numbers[18];
    DWORD k, hr;
    for (k = 0; k < 6; k++) {
        float x = (random() * 1.5f - 0.25f) * (float)(int)wide, y = (random() * 1.5f - 0.25f) * (float)(int)high;
        vertex(&list[k], x, y, random(), random());
    }
    for (k = 0; k < count; k++) {
        numbers[k] = (WORD)(int)(random() * 6);
    }
    SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 0, 0, 1, 0x204060u, 0x3F800000u, 0);
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    hr = SLOT(CALL8, dev, DEVICE9_DRAW_INDEXED_PRIMITIVE_UP)(dev, kind, 0, 6, faces, (DWORD)numbers, 101, (DWORD)list, sizeof(VERTEX));
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    line(name, hr);
    digest_of(frame, wide, high);
}

void entry(void) {
    void *ramp;
    void *noises;
    DWORD i, size;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9turn: start\r\n");
    open_trial();
    line("back", SLOT(CALL4, dev, DEVICE9_GET_BACK_BUFFER)(dev, 0, 0, 0, (DWORD)&back));
    ramp = picture(1);
    noises = picture(0);
    SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, TRIAL_FVF);
    render_state(0x1D, 1);
    render_state(0x13, 5);
    render_state(0x14, 6);
    sampler_state(5, 2);
    sampler_state(6, 2);
    d3d_release("memory", memory);
    for (size = 0; size < 4; size++) {
        wide = SIZES[size][0];
        high = SIZES[size][1];
        line("wide", wide);
        line("high", high);
        line("rendertarget", SLOT(CALL8, dev, DEVICE9_CREATE_RENDER_TARGET)(dev, wide, high, D3DFMT_X8R8G8B8, 0, 0, 1, (DWORD)&frame, 0));
        SLOT(CALL6, dev, DEVICE9_CREATE_OFFSCREEN_PLAIN_SURFACE)(dev, wide, high, D3DFMT_X8R8G8B8, SYSTEMMEM, (DWORD)&memory, 0);
        SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)frame);
        SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, (DWORD)ramp);
        render_state(0x16, 1);
        render_state(0x1B, 0);
        for (i = 0; i < 6; i++) { turned("turned"); }
        for (i = 0; i < 6; i++) { joined("list", 4, 9, 3, 0); }
        for (i = 0; i < 12; i++) { joined("strip", 5, 9, 7, 0); }
        for (i = 0; i < 6; i++) { joined("fan", 6, 8, 6, 0); }
        for (i = 0; i < 8; i++) { joined("even", 5, 9, 7, 20); }
        render_state(0x16, 3);
        for (i = 0; i < 6; i++) { joined("culled", 5, 9, 7, 0); }
        render_state(0x16, 1);
        SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, (DWORD)noises);
        render_state(0x1B, 1);
        for (i = 0; i < 4; i++) { turned("noise"); }
        SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)back);
        d3d_release("frame", frame);
        d3d_release("memory", memory);
    }
    SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, (DWORD)ramp);
    render_state(0x1B, 0);
    for (size = 0; size < 2; size++) {
        wide = SIZES[size][0];
        high = SIZES[size][1];
        line("shared.wide", wide);
        line("rendertarget", SLOT(CALL8, dev, DEVICE9_CREATE_RENDER_TARGET)(dev, wide, high, D3DFMT_X8R8G8B8, 0, 0, 1, (DWORD)&frame, 0));
        SLOT(CALL6, dev, DEVICE9_CREATE_OFFSCREEN_PLAIN_SURFACE)(dev, wide, high, D3DFMT_X8R8G8B8, SYSTEMMEM, (DWORD)&memory, 0);
        SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)frame);
        for (i = 0; i < 10; i++) { shared("shared.list", 4, 18, 6); }
        for (i = 0; i < 10; i++) { shared("shared.strip", 5, 12, 10); }
        for (i = 0; i < 6; i++) { shared("shared.fan", 6, 10, 8); }
        SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)back);
        d3d_release("frame", frame);
        d3d_release("memory", memory);
    }
    SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, 0);
    d3d_release("back", back);
    d3d_release("ramp", ramp);
    d3d_release("noise", noises);
    d3d_release("dev", dev);
    d3d_release("d3d", d3d);
    put("d3d9turn: end\r\n");
    ExitProcess(42);
}
