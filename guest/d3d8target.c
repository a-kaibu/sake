/* 描く先にしたテクスチャへ描き、そのテクスチャを貼って描く Direct3D 8 のゲスト。 */
#include "d3d8dev.h"

/* D3DFVF_XYZRHW | D3DFVF_DIFFUSE と D3DFVF_XYZRHW | D3DFVF_TEX1。 */
#define COLORED 0x44u
#define TEXTURED 0x104u
#define SMALL 16u

static void *made_texture(DWORD format) {
    void *tex = NULL;
    line("texture", SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, SMALL, SMALL, 1, 1, format, 0, (DWORD)&tex));
    return tex;
}

/* 色の三角形を今の描く先へ描く。`alpha` は頂点の色のアルファ。 */
static DWORD triangle(DWORD alpha) {
    const DWORD list[] = {
        bits(1.5f),  bits(1.0f),  bits(0.5f), ONE, alpha << 24 | 0x00FF2010u,
        bits(14.0f), bits(3.5f),  bits(0.5f), ONE, alpha << 24 | 0x0020FF40u,
        bits(4.0f),  bits(15.0f), bits(0.5f), ONE, alpha << 24 | 0x003060FFu,
    };
    call1(DEVICE8_SET_VERTEX_SHADER, COLORED);
    return draw_up(4, 1, list, 5);
}

/* テクスチャを貼った四角を、左上 `left`・辺 `side` で今の描く先へ描く。 */
static DWORD square(float left, float side) {
    const DWORD near = bits(left - 0.5f);
    const DWORD far = bits(left + side - 0.5f);
    const DWORD list[] = {
        near, near, bits(0.5f), ONE, 0,   0,   far, near, bits(0.5f), ONE, ONE, 0,
        near, far,  bits(0.5f), ONE, 0,   ONE, far, far,  bits(0.5f), ONE, ONE, ONE,
    };
    call1(DEVICE8_SET_VERTEX_SHADER, TEXTURED);
    return draw_up(5, 2, list, 6);
}

static void pictured(const char *name, void *tex, void *level) {
    void *memory = NULL;
    void *back = NULL;
    DWORD locked[2] = {0, 0};
    DWORD hr;
    line(name, 0);
    line(" lock", SLOT(CALL4, tex, TEXTURE8_LOCK_RECT)(tex, 0, (DWORD)locked, 0, 0x10));
    SLOT(CALL1, dev, DEVICE8_GET_RENDER_TARGET)(dev, (DWORD)&back);
    SLOT(CALL4, dev, DEVICE8_CREATE_IMAGE_SURFACE)(dev, SMALL, SMALL, 21, (DWORD)&memory);
    hr = SLOT(CALL5, dev, DEVICE8_COPY_RECTS)(dev, (DWORD)level, 0, 0, (DWORD)memory, 0);
    line(" copy", hr);
    if (hr == 0 && SLOT(CALL3, memory, SURFACE8_LOCK_RECT)(memory, (DWORD)locked, 0, 0x10) == 0) {
        DWORD hash = FNV_BASIS;
        DWORD y;
        for (y = 0; y < SMALL; y++) {
            hash = digest(hash, (const DWORD *)(locked[1] + y * locked[0]), SMALL);
        }
        line(" hash", hash);
        SLOT(CALL0, memory, SURFACE8_UNLOCK_RECT)(memory);
    }
    SLOT(CALL0, memory, SURFACE8_RELEASE)(memory);
    SLOT(CALL0, back, SURFACE8_RELEASE)(back);
}

static void one(DWORD format) {
    void *tex = made_texture(format);
    void *level = NULL;
    DWORD hr;
    line("format", format);
    if (tex == NULL) {
        return;
    }
    SLOT(CALL2, tex, TEXTURE8_GET_SURFACE_LEVEL)(tex, 0, (DWORD)&level);
    line("set", call2(DEVICE8_SET_RENDER_TARGET, (DWORD)level, 0));
    clear(1, 0x40102030u, ONE, 0);
    call2(DEVICE8_SET_TEXTURE, 0, 0);
    call0(DEVICE8_BEGIN_SCENE);
    line("triangle", triangle(0x80));
    call0(DEVICE8_END_SCENE);
    pictured("drawn", tex, level);

    line("aim", aim(D3DFMT_X8R8G8B8, NULL));
    clear(1, 0xFF808080u, ONE, 0);
    call2(DEVICE8_SET_TEXTURE, 0, (DWORD)tex);
    call0(DEVICE8_BEGIN_SCENE);
    hr = square(2.0f, 16.0f);
    call0(DEVICE8_END_SCENE);
    picture("sampled", format, hr);

    /* 描いた後で描き直したテクスチャを、貼り直さずに使う。 */
    call2(DEVICE8_SET_TEXTURE, 0, 0);
    line("set", call2(DEVICE8_SET_RENDER_TARGET, (DWORD)level, 0));
    call2(DEVICE8_SET_TEXTURE, 0, 0);
    call0(DEVICE8_BEGIN_SCENE);
    triangle(0xFF);
    call0(DEVICE8_END_SCENE);
    call2(DEVICE8_SET_RENDER_TARGET, (DWORD)target, 0);
    call2(DEVICE8_SET_TEXTURE, 0, (DWORD)tex);
    call0(DEVICE8_BEGIN_SCENE);
    hr = square(0.0f, 24.0f);
    call0(DEVICE8_END_SCENE);
    picture("again", format, hr);

    /* 貼ったまま描く先にする。 */
    line("bound", call2(DEVICE8_SET_RENDER_TARGET, (DWORD)level, 0));
    clear(1, 0xFF445566u, ONE, 0);
    call2(DEVICE8_SET_RENDER_TARGET, (DWORD)target, 0);
    call0(DEVICE8_BEGIN_SCENE);
    hr = square(0.0f, 24.0f);
    call0(DEVICE8_END_SCENE);
    picture("cleared", format, hr);

    call2(DEVICE8_SET_TEXTURE, 0, 0);
    SLOT(CALL0, target, SURFACE8_RELEASE)(target);
    SLOT(CALL0, level, SURFACE8_RELEASE)(level);
    d3d_release("release", tex);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("SakeTarget");
    render(7, 0);
    render(22, 1);
    render(137, 0);
    one(D3DFMT_X8R8G8B8);
    one(D3DFMT_A8R8G8B8);
    one(23);
    put("d3d8target: end\r\n");
    ExitProcess(42);
}
