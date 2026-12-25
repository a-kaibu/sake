/*
 * Direct3D 9 の体験版 2037 (Softpal の PAL.dll) の縦断シナリオ (d3d9): 裏の面を A8R8G8B8・Lock できる旗で作る装置、SetDialogBoxMode、
 * アルファの試験 (GREATEREQUAL、1) と混ぜる描画を入れた、三角形の扇 (D3DPT_TRIANGLEFAN) 2 枚の矩形の DrawPrimitiveUP。
 *
 * 頂点は FVF 0x144 (28 バイト)、位置は画素の角から 0.5 引き、テクスチャの座標は等倍、標本は POINT。答え・参照の数・面の形と、
 * 描いた面の全てのビットの FNV-1a を書く。番地は書かない。
 */
#include "d3d9trial.h"

static void *copy;
static void *back;

static void desc(const char *name, void *surface) {
    DWORD words[8];
    DWORD hr;
    d3d_fill(words, 8, 0xCCCCCCCCu);
    hr = SLOT(CALL1, surface, SURFACE9_GET_DESC)(surface, (DWORD)words);
    d3d_words(name, hr, words, 8);
}

static DWORD dialog_mode(DWORD on) {
    return SLOT(CALL1, dev, DEVICE9_SET_DIALOG_BOX_MODE)(dev, on);
}

/* `format`・`flags`・標本の数 `samples` の、窓の大きさの装置。 */
static DWORD device_of(DWORD format, DWORD flags, DWORD swap) {
    DWORD words[14];
    DWORD hr;
    d3d_fill(words, 14, 0);
    words[2] = format;
    words[3] = 1;
    words[6] = swap;
    words[7] = (DWORD)window;
    words[8] = 1;
    words[11] = flags;
    words[13] = 0x80000000u;
    hr = SLOT(CALL6, d3d, D3D9_CREATE_DEVICE)(d3d, 0, 1, (DWORD)window, 0x44, (DWORD)words, (DWORD)&dev);
    words[7] = (HWND)words[7] == window;
    d3d_words("device", hr, words, 14);
    return hr;
}

/* 旗と入れ替え方ごとの SetDialogBoxMode。 */
static void dialogs(void) {
    static const DWORD kinds[4][3] = {{D3DFMT_A8R8G8B8, 0, 1}, {D3DFMT_X8R8G8B8, 1, 1}, {D3DFMT_A8R8G8B8, 1, 3}, {0, 1, 1}};
    DWORD i;
    for (i = 0; i < 4; i++) {
        if (device_of(kinds[i][0], kinds[i][1], kinds[i][2]) == 0) {
            line("dialog.on", dialog_mode(1));
            line("dialog.off", dialog_mode(0));
            d3d_release("dev", dev);
        }
    }
}

/* 頂点の奥行き。深度の検査は無い。 */
static float depth;

static void frame(const char *name, const float place[4], const float tex[4], DWORD color) {
    CORNER list[4];
    DWORD i;
    corner(&list[0], place[0], place[1], color, tex[0], tex[1]);
    corner(&list[1], place[2], place[1], color, tex[2], tex[1]);
    corner(&list[2], place[2], place[3], color, tex[2], tex[3]);
    corner(&list[3], place[0], place[3], color, tex[0], tex[3]);
    for (i = 0; i < 4; i++) {
        list[i].z = depth;
    }
    SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 0, 0, 1, 0x40204060u, 0x3F800000u, 0);
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    line(name, SLOT(CALL4, dev, DEVICE9_DRAW_PRIMITIVE_UP)(dev, 6, 2, (DWORD)list, sizeof(CORNER)));
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    digest_in(back, copy, 800, 600, 0xFFFFFFFFu);
}

/* 段の左上の 256x256 を `color` で塗る。 */
static void fill(BYTE *bits, DWORD pitch, DWORD color) {
    DWORD x, y;
    for (y = 0; y < 256; y++) {
        for (x = 0; x < 256; x++) {
            *(DWORD *)(bits + y * pitch + 4 * x) = color;
        }
    }
}

/* MANAGED のテクスチャを一度描いた後の、書き方ごとに次の描画に出る色。 */
static void writes(void *texture, const float whole[4], const float tex[4]) {
    static const DWORD flags[] = {0, 0x10, 0x8000, 0x10, 0};
    DWORD pitch, i;
    BYTE *bits = 0;
    for (i = 0; i < sizeof flags / sizeof flags[0]; i++) {
        DWORD locked[2] = {0, 0};
        line("lock.flags", flags[i]);
        line("lock", SLOT(CALL4, texture, TEXTURE9_LOCK_RECT)(texture, 0, (DWORD)locked, 0, flags[i]));
        pitch = locked[0];
        bits = (BYTE *)locked[1];
        fill(bits, pitch, 0xFF102030u + i * 0x202020u);
        unlock_level(texture);
        frame("write.locked", whole, tex, 0xFFFFFFFFu);
        fill(bits, pitch, 0xFF203010u + i * 0x202020u);
        frame("write.unlocked", whole, tex, 0xFFFFFFFFu);
    }
}

static void draws(void) {
    static const DWORD colors[] = {
        0xFFFFFFFFu, 0x80FFFFFFu, 0x7FFFFFFFu, 0x10FFFFFFu, 0x03FFFFFFu, 0x02FFFFFFu, 0x01FFFFFFu, 0x00FFFFFFu, 0xFF000000u, 0xFF804020u, 0x40C0A0E0u,
    };
    static const float whole[4] = {-0.5f, -0.5f, 799.5f, 599.5f};
    static const float whole_tex[4] = {0, 0, 0.78125f, 0.5859375f};
    static const float part[4] = {299.5f, 307.5f, 499.5f, 361.5f};
    static const float part_tex[4] = {0, 0.31640625f, 0.1953125f, 0.369140625f};
    static const float past[4] = {39.5f, 479.5f, 1063.5f, 607.5f};
    static const float past_tex[4] = {0, 0, 1, 0.125f};
    static const float larger[4] = {-0.5f, -0.5f, 1023.5f, 1023.5f};
    static const float larger_tex[4] = {0, 0, 1, 1};
    void *texture = texture_of(1024, 1024, 0, D3DFMT_A8R8G8B8, MANAGED);
    DWORD i;
    paint_noise(texture);
    line("fvf", SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, CORNER_FVF));
    render_state(7, 0);
    render_state(9, 2);
    render_state(0x89, 1);
    render_state(0x1D, 1);
    render_state(0x16, 3);
    render_state(0x1B, 1);
    render_state(0x13, 5);
    render_state(0x14, 6);
    render_state(0x0F, 1);
    render_state(0x18, 1);
    render_state(0x19, 7);
    stage_state(0, 4, 4);
    stage_state(0, 5, 0);
    stage_state(0, 6, 2);
    sampler_state(5, 1);
    sampler_state(6, 1);
    SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, (DWORD)texture);
    for (i = 0; i < sizeof colors / sizeof colors[0]; i++) {
        line("color", colors[i]);
        frame("draw.whole", whole, whole_tex, colors[i]);
    }
    depth = 0.4866f;
    frame("draw.part", part, part_tex, 0xFFFFFFFFu);
    frame("draw.past", past, past_tex, 0xC0FFFFFFu);
    depth = 1;
    frame("draw.larger", larger, larger_tex, 0x90FFFFFFu);
    /* 混ぜないと、試験で落ちた画素だけが元のまま残る。 */
    render_state(0x1B, 0);
    for (i = 0; i < sizeof colors / sizeof colors[0]; i++) {
        line("opaque", colors[i]);
        frame("draw.opaque", whole, whole_tex, colors[i]);
    }
    render_state(0x18, 0x80);
    frame("draw.half", whole, whole_tex, 0xFFFFFFFFu);
    frame("draw.half.faded", whole, whole_tex, 0xC0FFFFFFu);
    render_state(0x18, 0);
    frame("draw.least", whole, whole_tex, 0x01FFFFFFu);
    render_state(0x0F, 0);
    frame("draw.untested", whole, whole_tex, 0x01FFFFFFu);
    writes(texture, whole, whole_tex);
    SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, 0);
    d3d_release("picture", texture);
}

void entry(void) {
    HINSTANCE instance = GetModuleHandleA(NULL);
    WNDCLASSA wc = { 0, DefWindowProcA, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeD3d9pal" };
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9pal: start\r\n");
    wc.instance = instance;
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeD3d9pal", "d3d9", 0x80000000u, 0, 0, 800, 600, NULL, NULL, instance, NULL);
    d3d = Direct3DCreate9(32);
    dialogs();
    if (device_of(D3DFMT_A8R8G8B8, 1, 1) != 0) {
        ExitProcess(1);
    }
    line("dev.refs", count_of(dev));
    line("dialog.on", dialog_mode(1));
    line("dialog.on.again", dialog_mode(1));
    line("dialog.any", dialog_mode(7));
    line("back", SLOT(CALL4, dev, DEVICE9_GET_BACK_BUFFER)(dev, 0, 0, 0, (DWORD)&back));
    desc("back.desc", back);
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    line("dialog.scene", dialog_mode(0));
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    line("dialog.on", dialog_mode(1));
    line("memory", SLOT(CALL6, dev, DEVICE9_CREATE_OFFSCREEN_PLAIN_SURFACE)(dev, 800, 600, D3DFMT_A8R8G8B8, SYSTEMMEM, (DWORD)&copy, 0));
    draws();
    line("present", SLOT(CALL4, dev, DEVICE9_PRESENT)(dev, 0, 0, 0, 0));
    d3d_release("copy", copy);
    d3d_release("back", back);
    d3d_release("dev", dev);
    d3d_release("d3d", d3d);
    put("d3d9pal: end\r\n");
    ExitProcess(42);
}
