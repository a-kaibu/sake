/*
 * Direct3D 8 の段の位置の対数のシナリオ (d3d8)。ずらし (D3DTSS_MIPMAPLODBIAS) ごとに、段の混ぜが 16/32 から 17/32 へ移る足跡の長さの
 * 語を二分探索で求めて書く。段は一色で、番号 1 が黒、番号 2 が白。
 */
#include "d3d8scene.h"

#define STEPS 256u

static void *ladder;

static void make_ladder(void) {
    static const BYTE shades[7] = {0, 0, 255, 255, 255, 255, 255};
    DWORD k, y, x;
    line("ladder", SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 64, 64, 0, 0, 21, 1, (DWORD)&ladder));
    for (k = 0; k < COUNT(shades); k++) {
        DWORD locked[2] = {0, 0};
        DWORD side = 64u >> k;
        SLOT(CALL4, ladder, TEXTURE8_LOCK_RECT)(ladder, k, (DWORD)locked, 0, 0);
        for (y = 0; y < side; y++) {
            for (x = 0; x < side * 4; x++) {
                ((BYTE *)(locked[1] + y * locked[0]))[x] = shades[k];
            }
        }
        SLOT(CALL1, ladder, TEXTURE8_UNLOCK_RECT)(ladder, k);
    }
}

/* 左上の画素の青。`slopes` は右と下への 1 画素の、u と v のテクセルの変化。 */
static DWORD shade(const float *slopes) {
    static DWORD list[4 * 7];
    DWORD locked[2] = {0, 0};
    DWORD v, answer;
    for (v = 0; v < 4; v++) {
        float x = (v & 1) != 0 ? 4.0f : 0.0f;
        float y = (v & 2) != 0 ? 4.0f : 0.0f;
        DWORD *at = list + 7 * v;
        at[0] = bits(x);
        at[1] = bits(y);
        at[2] = 0;
        at[3] = ONE;
        at[4] = 0xFFFFFFFFu;
        at[5] = bits((x * slopes[0] + y * slopes[2]) / 64.0f);
        at[6] = bits((x * slopes[1] + y * slopes[3]) / 64.0f);
    }
    call0(DEVICE8_BEGIN_SCENE);
    draw_up(5, 2, list, 7);
    call0(DEVICE8_END_SCENE);
    SLOT(CALL3, target, SURFACE8_LOCK_RECT)(target, (DWORD)locked, 0, 0x10);
    answer = *(DWORD *)locked[1] & 255;
    SLOT(CALL0, target, SURFACE8_UNLOCK_RECT)(target);
    return answer;
}

typedef struct {
    float slopes[4];
    DWORD filter;
} KIND;

static const KIND kinds[] = {
    {{1, 0, 0, 0}, 1},
    {{0, 0, 0, 1}, 1},
    {{0.6f, 0.8f, 0.1f, 0}, 1},
    {{1, 0, 0, 2}, 3},
    {{1, 0, 0, 16}, 3},
    {{1, 0.5f, -0.5f, 1.5f}, 3},
};

void entry(void) {
    DWORD kind, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8lod");
    make_ladder();
    usual_states();
    render(22, 1);
    render(7, 0);
    stage(0, 1, 2);
    stage(0, 2, 2);
    stage(0, 4, 2);
    stage(0, 5, 2);
    stage(0, 11, 0);
    stage(0, 24, 0);
    stage(0, 13, 1);
    stage(0, 14, 1);
    stage(0, 16, 1);
    stage(0, 18, 2);
    stage(0, 20, 0);
    stage(0, 21, 4);
    stage(1, 1, 1);
    stage(1, 4, 1);
    call2(DEVICE8_SET_TEXTURE, 0, (DWORD)ladder);
    call1(DEVICE8_SET_VERTEX_SHADER, 0x144);
    aim(21, NULL);
    for (kind = 0; kind < COUNT(kinds); kind++) {
        const KIND *of = &kinds[kind];
        stage(0, 17, of->filter);
        for (i = 0; i < STEPS; i++) {
            DWORD low = bits(0.25f);
            DWORD high = bits(64.0f);
            stage(0, 19, bits((float)((int)i - 128) / 256.0f));
            while (high - low > 1) {
                DWORD middle = low + (high - low) / 2;
                float scale = *(const float *)&middle;
                float slopes[4];
                DWORD k;
                for (k = 0; k < 4; k++) {
                    slopes[k] = of->slopes[k] * scale;
                }
                if (shade(slopes) >= 135) {
                    high = middle;
                } else {
                    low = middle;
                }
            }
            d3d_words("lod", kind << 8 | i, &high, 1);
        }
    }
    put("d3d8lod: end\r\n");
    ExitProcess(42);
}
