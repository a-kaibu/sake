/*
 * 画素の奥行を書く ps_1_3 の texm3x2depth と ps_1_4 の texdepth を測る Direct3D 8 のゲスト。
 * 固定できる 16 ビットの深度の面に描いて、色と奥行を読む。
 */
#define SCENE_DUMP
#include "d3d8dev.h"

/* D3DFVF_XYZRHW | D3DFVF_DIFFUSE | D3DFVF_TEX3、三つの組はどれも三成分。 */
#define FORM (0x004u | 0x040u | 0x300u | 0x00150000u)
#define WORDS 14u
#define END 0x0000FFFFu
#define T(n) (0xB0E40000u | (n))
#define SIGNED 0x04000000u

static void *depth;
/* 四角の頂点の奥行。 */
static float level = 0.625f;

static void deep(void) {
    DWORD locked[2] = {0, 0};
    DWORD y;
    if (SLOT(CALL3, depth, SURFACE8_LOCK_RECT)(depth, (DWORD)locked, 0, 0x10) != 0) {
        line("undeep", 0);
        return;
    }
    for (y = 0; y < SIDE; y++) {
        d3d_words(" deep", y, (const DWORD *)(locked[1] + y * locked[0]), SIDE / 2);
    }
    SLOT(CALL0, depth, SURFACE8_UNLOCK_RECT)(depth);
}

/* 左右で t1 の横が `ua` から `ub`、上下で t2 の横が `va` から `vb` に変わる四角。t0 は (t1, t2, 0)。 */
static DWORD square(float ua, float ub, float va, float vb) {
    DWORD list[4 * WORDS];
    DWORD i, k;
    for (i = 0; i < 4; i++) {
        DWORD *into = list + i * WORDS;
        float x = (i & 1) != 0 ? (float)SIDE - 0.5f : -0.5f;
        float y = (i & 2) != 0 ? (float)SIDE - 0.5f : -0.5f;
        float u = (i & 1) != 0 ? ub : ua;
        float v = (i & 2) != 0 ? vb : va;
        into[0] = bits(x);
        into[1] = bits(y);
        into[2] = bits(level);
        into[3] = ONE;
        into[4] = 0xFF4080C0u;
        for (k = 5; k < WORDS; k++) {
            into[k] = 0;
        }
        into[5] = bits(u);
        into[6] = bits(v);
        into[8] = bits(u);
        into[11] = bits(v);
    }
    call1(DEVICE8_SET_VERTEX_SHADER, FORM);
    return draw_up(5, 2, list, WORDS);
}

/* 画素の中心で値が `from` + 画素の番号 × `step` になる両端。 */
#define FROM(from, step) ((from) - (step) * 0.5f)
#define TO(from, step) ((from) + (step) * ((float)SIDE - 0.5f))

static void drawn(const char *name, DWORD number, const DWORD *code, float ua, float ub, float va, float vb) {
    DWORD handle = 0;
    DWORD hr = call2(DEVICE8_CREATE_PIXEL_SHADER, (DWORD)code, (DWORD)&handle);
    hr |= clear(3, 0xFF000000u, bits(0.5f), 0);
    call1(DEVICE8_SET_PIXEL_SHADER, handle);
    call0(DEVICE8_BEGIN_SCENE);
    hr |= square(ua, ub, va, vb);
    call0(DEVICE8_END_SCENE);
    call1(DEVICE8_SET_PIXEL_SHADER, 0);
    call1(DEVICE8_DELETE_PIXEL_SHADER, handle);
    picture(name, number, hr);
    deep();
}

static const DWORD fourth[] = {
    0xFFFF0104, 64, 0x80070005, 0xB0A40000, 0x0000FFFD, 87, 0x800F0005, 1, 0x800F0000, 0x90E40000, END,
};
static const DWORD third[] = {
    0xFFFF0103, 66, 0xB00F0000, 71, 0xB00F0001, T(0), 84, 0xB00F0002, T(0), 1, 0x800F0000, 0x90E40000, END,
};
static const DWORD third_signed[] = {
    0xFFFF0103, 66, 0xB00F0000, 71, 0xB00F0001, T(0) | SIGNED, 84, 0xB00F0002, T(0) | SIGNED, 1, 0x800F0000, 0x90E40000, END,
};

/* texm3x2depth の受ける形。版、pad の有無、後の読み、元の修飾、後のテクスチャの命令。 */
static void forms(void) {
    static const DWORD shapes[][20] = {
        {0xFFFF0101, 66, 0xB00F0000, 71, 0xB00F0001, T(0), 84, 0xB00F0002, T(0), 1, 0x800F0000, 0x90E40000, END},
        {0xFFFF0102, 66, 0xB00F0000, 71, 0xB00F0001, T(0), 84, 0xB00F0002, T(0), 1, 0x800F0000, 0x90E40000, END},
        {0xFFFF0103, 66, 0xB00F0000, 71, 0xB00F0001, T(0), 84, 0xB00F0002, T(0), 1, 0x800F0000, 0x90E40000, END},
        {0xFFFF0103, 66, 0xB00F0000, 84, 0xB00F0001, T(0), 1, 0x800F0000, 0x90E40000, END},
        {0xFFFF0103, 66, 0xB00F0000, 71, 0xB00F0001, T(0), 84, 0xB00F0002, T(0), 1, 0x800F0000, T(2), END},
        {0xFFFF0103, 66, 0xB00F0000, 71, 0xB00F0001, T(0), 84, 0xB00F0002, T(0), 1, 0x800F0000, T(1), END},
        {0xFFFF0103, 66, 0xB00F0000, 71, 0xB00F0001, T(0), 84, 0xB00F0002, T(0), 1, 0x800F0000, T(0), END},
        {0xFFFF0103, 66, 0xB00F0000, 71, 0xB00F0001, T(0) | SIGNED, 84, 0xB00F0002, T(0) | SIGNED, 1, 0x800F0000, 0x90E40000, END},
        {0xFFFF0103, 66, 0xB00F0000, 71, 0xB00F0001, T(0), 84, 0xB00F0002, T(0), 66, 0xB00F0003, 1, 0x800F0000, 0x90E40000, END},
        {0xFFFF0103, 66, 0xB00F0000, 66, 0xB00F0001, 71, 0xB00F0002, T(0), 84, 0xB00F0003, T(0), 1, 0x800F0000, 0x90E40000, END},
    };
    DWORD i;
    for (i = 0; i < COUNT(shapes); i++) {
        DWORD handle = 0;
        DWORD hr = call2(DEVICE8_CREATE_PIXEL_SHADER, (DWORD)shapes[i], (DWORD)&handle);
        d3d_words("form", hr, &i, 1);
        if (hr == 0) {
            call1(DEVICE8_DELETE_PIXEL_SHADER, handle);
        }
    }
}

/* 一つの色の 1x1 のテクスチャを段 0 に置く。 */
static void paint(DWORD color) {
    void *texture = NULL;
    DWORD locked[2] = {0, 0};
    SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 1, 1, 1, 0, 21, 1, (DWORD)&texture);
    SLOT(CALL4, texture, TEXTURE8_LOCK_RECT)(texture, 0, (DWORD)locked, 0, 0);
    *(DWORD *)locked[1] = color;
    SLOT(CALL1, texture, TEXTURE8_UNLOCK_RECT)(texture, 0);
    call2(DEVICE8_SET_TEXTURE, 0, (DWORD)texture);
}

/* 描く範囲の奥行を `near` から `far` にする。 */
static void ranged(float near, float far) {
    const DWORD view[] = {0, 0, SIDE, SIDE, bits(near), bits(far)};
    call1(DEVICE8_SET_VIEWPORT, (DWORD)view);
}

#define PLANE FROM(-1.0f, 0.125f), TO(-1.0f, 0.125f), FROM(-1.0f, 0.125f), TO(-1.0f, 0.125f)
#define WIDE FROM(0.0f, 1.0f), TO(0.0f, 1.0f), FROM(16.0f, 0.0f), TO(16.0f, 0.0f)
#define FINE FROM(0.3333f, 0.0000025f), TO(0.3333f, 0.0000025f), FROM(1.0f, 0.0f), TO(1.0f, 0.0f)

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8psz");
    forms();
    line("depth", SLOT(CALL5, dev, DEVICE8_CREATE_DEPTH_STENCIL_SURFACE)(dev, SIDE, SIDE, 70, 0, (DWORD)&depth));
    line("aim", aim(21, depth));
    render(7, 1);
    render(14, 1);
    render(22, 1);
    render(23, 8);
    render(137, 0);
    drawn("case", 0, fourth, PLANE);
    drawn("case", 1, fourth, WIDE);
    drawn("case", 2, fourth, FINE);
    ranged(0.25f, 0.75f);
    drawn("case", 3, fourth, PLANE);
    ranged(0.0f, 1.0f);
    render(23, 4);
    drawn("case", 4, fourth, PLANE);
    render(14, 0);
    drawn("case", 5, fourth, PLANE);
    render(14, 1);
    render(7, 0);
    drawn("case", 6, fourth, PLANE);
    render(7, 1);
    render(23, 8);
    paint(0xFFFFFFFFu);
    drawn("case", 7, third, PLANE);
    drawn("case", 8, third, WIDE);
    paint(0xFF804000u);
    drawn("case", 9, third, PLANE);
    drawn("case", 10, third_signed, PLANE);
    ranged(0.25f, 0.75f);
    drawn("case", 11, third, PLANE);
    ranged(0.0f, 1.0f);
    /* 画素の霧は、書いた奥行と補間した奥行のどちらで決まるか。 */
    render(28, 1);
    render(34, 0x00FF00FFu);
    render(35, 3);
    render(36, bits(0.0f));
    render(37, ONE);
    drawn("case", 12, fourth, PLANE);
    render(28, 0);
    /* 24 ビットの深度の面で、書いた奥行が同じ値の頂点の奥行と等しくなるか。 */
    {
        static const float values[] = {0.3f, 0.625f, 0.1f, 0.9999999f, 0.0000001f, 0.33333334f, 0.7000001f, 0.5f};
        void *precise = NULL;
        DWORD i;
        SLOT(CALL5, dev, DEVICE8_CREATE_DEPTH_STENCIL_SURFACE)(dev, SIDE, SIDE, 75, 0, (DWORD)&precise);
        line("precise", call2(DEVICE8_SET_RENDER_TARGET, (DWORD)target, (DWORD)precise));
        for (i = 0; i < COUNT(values); i++) {
            DWORD handle = 0;
            DWORD hr = call2(DEVICE8_CREATE_PIXEL_SHADER, (DWORD)fourth, (DWORD)&handle);
            hr |= clear(3, 0xFF000000u, ONE, 0);
            render(23, 8);
            call1(DEVICE8_SET_PIXEL_SHADER, handle);
            call0(DEVICE8_BEGIN_SCENE);
            hr |= square(values[i], values[i], 1.0f, 1.0f);
            call1(DEVICE8_SET_PIXEL_SHADER, 0);
            render(23, 3);
            level = values[i];
            clear(1, 0xFF000000u, ONE, 0);
            hr |= square(0.0f, 0.0f, 0.0f, 0.0f);
            level = 0.625f;
            call0(DEVICE8_END_SCENE);
            call1(DEVICE8_DELETE_PIXEL_SHADER, handle);
            picture("equal", i, hr);
        }
    }
    put("d3d8psz: end\r\n");
    ExitProcess(42);
}
