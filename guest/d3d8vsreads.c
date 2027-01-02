/*
 * 頂点シェーダーが oD0 と oD1 の一部の成分だけを書き、書かない成分を画素が読まない描画を測る Direct3D 8 のゲスト。
 */
#include "d3d8dev.h"

#define VERTICES 3u
/* 入力の一頂点の語の数: 位置と二つの色。 */
#define INPUT_WORDS 12u

static void *source;
static void *image;

/* 位置と座標と、書く成分 `diffuse` と `specular` の色を出すシェーダー。 */
static DWORD shader(DWORD diffuse, DWORD specular) {
    static const DWORD declaration[] = {0x20000000u, 0x40030000u, 0x40030001u, 0x40030002u, 0xFFFFFFFFu};
    DWORD code[20];
    DWORD length = 0;
    DWORD handle = 0;
    DWORD hr;
    code[length++] = 0xFFFE0101u;
    code[length++] = 0x01;
    code[length++] = 0xC00F0000u;
    code[length++] = 0x90E40000u;
    code[length++] = 0x01;
    code[length++] = 0xE0030000u;
    code[length++] = 0x90E40000u;
    if (diffuse != 0) {
        code[length++] = 0x01;
        code[length++] = 0xD0000000u | diffuse << 16;
        code[length++] = 0x90E40001u;
    }
    if (specular != 0) {
        code[length++] = 0x01;
        code[length++] = 0xD0000001u | specular << 16;
        code[length++] = 0x90E40002u;
    }
    code[length++] = 0xFFFFu;
    hr = SLOT(CALL4, dev, DEVICE8_CREATE_VERTEX_SHADER)(dev, (DWORD)declaration, (DWORD)code, (DWORD)&handle, 0);
    if (hr != 0) {
        d3d_words("shader", hr, &diffuse, 1);
    }
    return handle;
}

/* 三角形の三頂点。位置は切り取りの空間で描く先を覆い、色は頂点ごとに違う。 */
static void fill(void) {
    static const float places[VERTICES][2] = {{-1.0f, 3.0f}, {3.0f, -1.0f}, {-1.0f, -1.0f}};
    static const float colors[VERTICES][8] = {
        {0.9f, 0.2f, 0.4f, 0.7f, 0.1f, 0.3f, 0.2f, 0.9f},
        {0.3f, 0.8f, 0.6f, 0.2f, 0.4f, 0.1f, 0.35f, 0.5f},
        {0.5f, 0.55f, 1.0f, 0.45f, 0.25f, 0.2f, 0.05f, 0.1f},
    };
    DWORD *to = NULL;
    DWORD v, k;
    SLOT(CALL4, source, VERTEXBUFFER8_LOCK)(source, 0, 0, (DWORD)&to, 0);
    for (v = 0; v < VERTICES; v++) {
        to[0] = bits(places[v][0]);
        to[1] = bits(places[v][1]);
        to[2] = bits(0.5f);
        to[3] = ONE;
        for (k = 0; k < 8; k++) {
            to[4 + k] = bits(colors[v][k]);
        }
        to += INPUT_WORDS;
    }
    SLOT(CALL0, source, VERTEXBUFFER8_UNLOCK)(source);
}

/* 0 番の段の演算と引数、反射の色の足し込み、混ぜ、画素の試験。 */
struct look {
    DWORD color, color1, color2;
    DWORD alpha, alpha1, alpha2;
    DWORD specular, blend, test;
};

static void drawn(DWORD number, DWORD handle, const struct look *look) {
    static const DWORD at[6][2] = {{1, 1}, {9, 3}, {2, 11}, {13, 13}, {5, 7}, {7, 14}};
    DWORD locked[2] = {0, 0};
    DWORD got[7];
    DWORD i, hr;
    stage(0, 1, look->color);
    stage(0, 2, look->color1);
    stage(0, 3, look->color2);
    stage(0, 4, look->alpha);
    stage(0, 5, look->alpha1);
    stage(0, 6, look->alpha2);
    stage(1, 1, 1);
    render(22, 1);
    render(29, look->specular);
    render(137, 0);
    render(60, 0x80C0E040u);
    render(27, look->blend);
    render(19, 5);
    render(20, 6);
    render(15, look->test);
    render(24, 0x60);
    render(25, 5);
    hr = aim(21, NULL);
    hr |= clear(1, 0x11223344u, 0, 0);
    call0(DEVICE8_BEGIN_SCENE);
    call1(DEVICE8_SET_VERTEX_SHADER, handle);
    call2(DEVICE8_SET_TEXTURE, 0, (DWORD)image);
    call3(DEVICE8_SET_STREAM_SOURCE, 0, (DWORD)source, 4 * INPUT_WORDS);
    hr |= call3(DEVICE8_DRAW_PRIMITIVE, 4, 0, 1);
    call0(DEVICE8_END_SCENE);
    got[0] = number;
    SLOT(CALL3, target, SURFACE8_LOCK_RECT)(target, (DWORD)locked, 0, 0x10);
    for (i = 0; i < 6; i++) {
        got[1 + i] = ((const DWORD *)(locked[1] + at[i][1] * locked[0]))[at[i][0]];
    }
    SLOT(CALL0, target, SURFACE8_UNLOCK_RECT)(target);
    SLOT(CALL0, target, SURFACE8_RELEASE)(target);
    d3d_words("drawn", hr, got, 7);
}

void entry(void) {
    /* D3DTOP_SELECTARG1 は 2、MODULATE は 4、ADD は 7。D3DTA_DIFFUSE は 0、TEXTURE は 2、TFACTOR は 3、SPECULAR は 4。 */
    static const struct {
        DWORD diffuse, specular;
        struct look look;
    } cases[] = {
        {0x7, 0x0, {4, 2, 0, 2, 2, 0, 0, 0, 0}},
        {0x7, 0x0, {4, 2, 0, 2, 2, 0, 0, 1, 0}},
        {0x7, 0x0, {4, 2, 0, 2, 2, 0, 0, 0, 1}},
        {0x7, 0x0, {4, 2, 0, 2, 3, 0, 0, 1, 0}},
        {0x8, 0x0, {2, 2, 0, 4, 2, 0, 0, 1, 0}},
        {0x1, 0x0, {2, 2, 0, 2, 2, 0, 0, 0, 0}},
        {0x7, 0x0, {2, 0, 0, 2, 2, 0, 0, 1, 0}},
        {0x7, 0x7, {4, 2, 0, 2, 2, 0, 1, 0, 0}},
        {0xF, 0x7, {7, 4, 0, 2, 2, 0, 0, 0, 0}},
        {0xF, 0x8, {4, 2, 0, 2, 2, 0, 0, 0, 0}},
        {0x7, 0x1, {2, 2, 0, 2, 3, 0, 0, 1, 0}},
        {0x0, 0x7, {4, 2, 4, 2, 2, 0, 0, 0, 0}},
    };
    DWORD i, x, y;
    DWORD locked[2] = {0, 0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8vsreads");
    SLOT(CALL5, dev, DEVICE8_CREATE_VERTEX_BUFFER)(dev, VERTICES * 4 * INPUT_WORDS, 0, 0, 1, (DWORD)&source);
    line("create", SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 4, 4, 1, 0, 21, 1, (DWORD)&image));
    SLOT(CALL4, image, TEXTURE8_LOCK_RECT)(image, 0, (DWORD)locked, 0, 0);
    for (y = 0; y < 4; y++) {
        for (x = 0; x < 4; x++) {
            ((DWORD *)(locked[1] + y * locked[0]))[x] = (x * 60 + 40) << 24 | (y * 50 + 70) << 16 | (x * 40 + 100) << 8 | (y * 30 + 130);
        }
    }
    SLOT(CALL1, image, TEXTURE8_UNLOCK_RECT)(image, 0);
    fill();
    for (i = 0; i < COUNT(cases); i++) {
        DWORD handle = shader(cases[i].diffuse, cases[i].specular);
        drawn(i, handle, &cases[i].look);
        call1(DEVICE8_DELETE_VERTEX_SHADER, handle);
    }
    put("d3d8vsreads: end\r\n");
    ExitProcess(42);
}
