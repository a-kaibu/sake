/*
 * Direct3D 9 のシェーダーの作成と、頂点のアルファの混ぜ (d3d9)。体験版 e155 (NeXAS) の順で、三つの ps_1_1 を作り、段の全てある
 * テクスチャを FVF 0x1C4 の矩形で、ALPHAOP SELECTARG1 DIFFUSE の混ぜで描く。描く先は 800x600 の X8R8G8B8 の面と、
 * 視野が左上の 800x600 だけの 1024x1024 の A8R8G8B8 のテクスチャ。
 *
 * 答え・参照の数と、面の画素の FNV-1a (テクスチャはアルファも) を書く。番地は書かず、同じかだけを書く。
 */
#include "d3d9trial.h"

/* c0 の内積を青緑赤に、テクスチャのアルファをそのまま。 */
static const DWORD GRAY[] = {
    0xffff0101, 0x51, 0xa00f0000, 0x3e991687, 0x3f1645a2, 0x3de978d5, 0, 0x42, 0xb00f0000, 8, 0x80070000, 0xb0e40000, 0xa0e40000,
    1, 0x80080000, 0xb0ff0000, 0xffff};
/* 上の値に c1 を掛ける。 */
static const DWORD TINTED[] = {
    0xffff0101, 0x51, 0xa00f0000, 0x3e991687, 0x3f1645a2, 0x3de978d5, 0, 0x42, 0xb00f0000, 8, 0x80070001, 0xb0e40000, 0xa0e40000,
    5, 0x80070000, 0x80e40001, 0xa0e40001, 1, 0x80080000, 0xb0ff0000, 0xffff};
/* 白との差に c1 を掛けて足す。 */
static const DWORD WHITER[] = {
    0xffff0101, 0x51, 0xa00f0000, 0x3f800000, 0x3f800000, 0x3f800000, 0, 0x42, 0xb00f0000, 3, 0x800f0001, 0xa0e40000, 0xb0e40000,
    5, 0x800f0000, 0xa0e40001, 0x80e40001, 2, 0x800f0000, 0xb0e40000, 0x80e40000, 1, 0x80080000, 0xb0ff0000, 0xffff};

static void *frame;
static void *canvas;
static void *level;
static void *readable;

static void shaders(void) {
    static const DWORD *const CODE[] = {GRAY, TINTED, WHITER};
    void *made[3];
    DWORD i;
    line("dev.refs", count_of(dev));
    for (i = 0; i < 3; i++) {
        made[i] = (void *)0xCCCCCCCCu;
        SetLastError(1234);
        line("shader", SLOT(CALL2, dev, DEVICE9_CREATE_PIXEL_SHADER)(dev, (DWORD)CODE[i], (DWORD)&made[i]));
        line("shader.error", GetLastError());
        line("shader.refs", count_of(made[i]));
        line("dev.refs", count_of(dev));
    }
    line("shader.apart", (DWORD)(made[0] != made[1] && made[1] != made[2]));
    d3d_release("shader.release", made[2]);
    d3d_release("shader.release", made[1]);
    line("shader.addref", SLOT(CALL0, made[0], D3D9_ADD_REF)(made[0]));
    d3d_release("shader.release", made[0]);
    d3d_release("shader.release", made[0]);
    line("dev.refs", count_of(dev));
}

/* 段の全てある絵。二つ目からの段は一色で、描いた画素に混ざれば分かる。 */
static void *leveled(void) {
    void *made = NULL;
    DWORD locked[2];
    DWORD count, i, x, y, side;
    line("texture", SLOT(CALL8, dev, DEVICE9_CREATE_TEXTURE)(dev, 1024, 1024, 0, 0, D3DFMT_A8R8G8B8, MANAGED, (DWORD)&made, 0));
    paint_noise(made);
    count = SLOT(CALL0, made, TEXTURE9_GET_LEVEL_COUNT)(made);
    line("texture.levels", count);
    for (i = 1; i < count; i++) {
        side = 1024u >> i;
        SLOT(CALL4, made, TEXTURE9_LOCK_RECT)(made, i, (DWORD)locked, 0, 0);
        for (y = 0; y < side; y++) {
            for (x = 0; x < side; x++) {
                *(DWORD *)(locked[1] + y * locked[0] + 4 * x) = 0xFFFF00FFu;
            }
        }
        SLOT(CALL1, made, TEXTURE9_UNLOCK_RECT)(made, i);
    }
    return made;
}

static void show(const char *name, DWORD size, DWORD color, DWORD specular, BOOL whole) {
    static const DWORD part[6] = {0, 0, 800, 600, 0, 0x3F800000u};
    DWORD hr;
    SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 0, 0, 1, 0x60204060u, 0x3F800000u, 0);
    SLOT(CALL1, dev, DEVICE9_SET_VIEWPORT)(dev, (DWORD)part);
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    hr = whole ? quad(0, 0, 800, 600, size, color, specular) : quad(580, 515, 220, 85, size, color, specular);
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    line(name, hr);
    if (readable == NULL) {
        digest_of(frame, 800, 600);
    } else {
        digest_in(level, readable, 1024, 1024, 0xFFFFFFFFu);
    }
}

/* 端数の色: 0.6 倍の座標で標本した絵と、テクスチャの無い一色、頂点ごとに違う色の矩形。 */
static void fractions(void *picture) {
    static const DWORD FLAT[4] = {0x80F03C96u, 0x80F03C96u, 0x80F03C96u, 0x80F03C96u};
    static const DWORD SHADED[4] = {0x10FF8000u, 0xF01020F0u, 0x80305070u, 0x40C0FF11u};
    static const DWORD PALE[4] = {0x9AFFFFFFu, 0x9AFFFFFFu, 0x9AFFFFFFu, 0x9AFFFFFFu};
    static const DWORD *const COLORS[7] = {PALE, PALE, FLAT, SHADED, SHADED, SHADED, SHADED};
    static const char *const NAMES[7] = {"zoom.over", "zoom.copy", "flat.over", "shaded.copy", "shaded.over", "shaded.glow", "shaded.sum"};
    DWORD i, k;
    for (i = 0; i < 7; i++) {
        VERTEX list[4];
        DWORD hr;
        for (k = 0; k < 4; k++) {
            list[k].x = k & 1 ? 799.5f : -0.5f;
            list[k].y = k >> 1 ? 599.5f : -0.5f;
            list[k].z = 0;
            list[k].rhw = 1;
            list[k].color = COLORS[i][k];
            list[k].specular = 0xFF000000u;
            list[k].u = k & 1 ? 0.46875f : 0;
            list[k].v = k >> 1 ? 0.3515625f : 0;
        }
        SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, i < 2 ? (DWORD)picture : 0);
        render_state(0x1D, i < 2);
        render_state(0x1B, i != 1 && i != 3);
        render_state(0x14, i < 5 ? 6 : 2);
        render_state(0x13, i == 6 ? 2 : 5);
        SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 0, 0, 1, 0x60204060u, 0x3F800000u, 0);
        SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
        hr = SLOT(CALL4, dev, DEVICE9_DRAW_PRIMITIVE_UP)(dev, 5, 2, (DWORD)list, sizeof(VERTEX));
        SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
        line(NAMES[i], hr);
        if (readable == NULL) {
            digest_of(frame, 800, 600);
        } else {
            digest_in(level, readable, 1024, 1024, 0xFFFFFFFFu);
        }
    }
    render_state(0x14, 6);
    render_state(0x13, 5);
    SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, (DWORD)picture);
    render_state(0x1D, 1);
    render_state(0x1B, 1);
}

/* 混ぜ先の割合 (INVSRCALPHA か ONE) と頂点のアルファの組。 */
static void blends(void) {
    render_state(0x14, 6);
    show("over.full", 1024, 0xFFFFFFFFu, 0xFF000000u, 1);
    show("over.gray", 1024, 0xFF787878u, 0xFF000000u, 1);
    show("over.half", 1024, 0x80FFFFFFu, 0xFF000000u, 1);
    show("over.few", 1024, 0x2B808080u, 0x00102030u, 1);
    show("over.none", 1024, 0x00FFFFFFu, 0xFF000000u, 1);
    render_state(0x14, 2);
    show("glow.full", 1024, 0xFFFFFFFFu, 0xFF000000u, 0);
    show("glow.few", 1024, 0x5D808080u, 0x00102030u, 0);
}

void entry(void) {
    static const DWORD whole[6] = {0, 0, 1024, 1024, 0, 0x3F800000u};
    void *picture;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9shade: start\r\n");
    open_trial();
    shaders();
    picture = leveled();
    line("rendertarget", SLOT(CALL8, dev, DEVICE9_CREATE_RENDER_TARGET)(dev, 800, 600, D3DFMT_X8R8G8B8, 0, 0, 1, (DWORD)&frame, 0));
    SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)frame);
    SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, TRIAL_FVF);
    render_state(0x16, 1);
    render_state(0x1D, 1);
    render_state(0x1B, 1);
    render_state(0x13, 5);
    sampler_state(5, 2);
    sampler_state(6, 2);
    stage_state(0, 4, 2);
    stage_state(0, 5, 0);
    SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, (DWORD)picture);
    put("frame\r\n");
    blends();
    fractions(picture);
    /* 1024x1024 のテクスチャの面へ。 */
    canvas = texture_of(1024, 1024, 1, D3DFMT_A8R8G8B8, DEFAULT);
    SLOT(CALL2, canvas, TEXTURE9_GET_SURFACE_LEVEL)(canvas, 0, (DWORD)&level);
    SLOT(CALL6, dev, DEVICE9_CREATE_OFFSCREEN_PLAIN_SURFACE)(dev, 1024, 1024, D3DFMT_A8R8G8B8, SYSTEMMEM, (DWORD)&readable, 0);
    SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)level);
    put("texture\r\n");
    blends();
    fractions(picture);
    stage_state(0, 5, 2);
    show("over.texture", 1024, 0xFFFFFFFFu, 0xFF000000u, 1);
    SLOT(CALL1, dev, DEVICE9_SET_VIEWPORT)(dev, (DWORD)whole);
    /* 描いたテクスチャを絵にして描く。 */
    SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)frame);
    SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, (DWORD)canvas);
    d3d_release("readable", readable);
    readable = NULL;
    put("drawn\r\n");
    show("over.drawn", 1024, 0xFFFFFFFFu, 0xFF000000u, 1);
    SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, 0);
    d3d_release("level", level);
    d3d_release("canvas", canvas);
    d3d_release("picture", picture);
    d3d_release("frame", frame);
    d3d_release("memory", memory);
    d3d_release("dev", dev);
    d3d_release("d3d", d3d);
    put("d3d9shade: end\r\n");
    ExitProcess(42);
}
