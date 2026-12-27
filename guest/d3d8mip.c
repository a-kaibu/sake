#define SCENE_DUMP
/*
 * Direct3D 8 の小さい段を持つテクスチャのシナリオ (d3d8)。大きさ・形式・段の間の標本 (D3DTSS_MIPFILTER)・ずらし・一番大きい段・SetLOD・
 * 縮め方を乱数で選んだ四角を描き、描く先の画素の FNV-1a を書く。
 */
#include "d3d8scene.h"

#define PICTURES 240u
#define LADDERS 8u

static void *ladders[LADDERS];

static void make_ladders(void) {
    static const DWORD formats[LADDERS] = {21, 22, 23, 21, 0x31545844, 28, 21, 26};
    static const DWORD sizes[LADDERS][2] = {{64, 64}, {32, 16}, {16, 64}, {64, 32}, {32, 32}, {16, 16}, {8, 128}, {64, 8}};
    DWORD i;
    for (i = 0; i < LADDERS; i++) {
        DWORD levels, k;
        DWORD hr = SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, sizes[i][0], sizes[i][1], 0, 0, formats[i], 1, (DWORD)&ladders[i]);
        levels = SLOT(CALL0, ladders[i], TEXTURE8_GET_LEVEL_COUNT)(ladders[i]);
        d3d_words("ladder", hr, &levels, 1);
        for (k = 0; k < levels; k++) {
            DWORD form[8];
            DWORD locked[2] = {0, 0};
            DWORD rows, y, x;
            SLOT(CALL2, ladders[i], TEXTURE8_GET_LEVEL_DESC)(ladders[i], k, (DWORD)form);
            SLOT(CALL4, ladders[i], TEXTURE8_LOCK_RECT)(ladders[i], k, (DWORD)locked, 0, 0);
            rows = formats[i] > 0xFFFF ? (form[7] + 3) / 4 : form[7];
            for (y = 0; y < rows; y++) {
                for (x = 0; x < form[4] / rows; x++) {
                    ((BYTE *)(locked[1] + y * locked[0]))[x] = (BYTE)(word() >> 11);
                }
            }
            SLOT(CALL1, ladders[i], TEXTURE8_UNLOCK_RECT)(ladders[i], k);
        }
    }
}

/* 足跡が 1/4 から 32 テクセルの四角。横と縦の縮め方は別。 */
static DWORD shrunk(DWORD i) {
    static const float scales[] = {0.25f, 0.5f, 0.75f, 1.0f, 1.25f, 1.5f, 2.0f, 2.5f, 3.0f, 4.0f, 5.5f, 8.0f, 13.0f, 20.0f, 32.0f};
    static DWORD list[4 * 7];
    void *texture = ladders[below(LADDERS)];
    DWORD form[8];
    float w = scales[below(COUNT(scales))];
    float h = rare(2) ? w : scales[below(COUNT(scales))];
    float skew = rare(3) ? real(0.5f) : 0;
    DWORD v;
    usual_states();
    render(22, 1);
    render(7, 0);
    SLOT(CALL2, texture, TEXTURE8_GET_LEVEL_DESC)(texture, 0, (DWORD)form);
    stage(0, 1, 2);
    stage(0, 2, 2);
    stage(0, 4, 2);
    stage(0, 5, 2);
    stage(0, 11, 0);
    stage(0, 24, 0);
    stage(0, 13, 1 + below(3));
    stage(0, 14, 1 + below(3));
    stage(0, 16, 1 + below(3));
    stage(0, 17, 1 + below(3));
    stage(0, 18, i % 4 == 0 ? 0 : 1 + (i & 1));
    stage(0, 19, rare(3) ? bits(real(3)) : 0);
    stage(0, 20, rare(3) ? below(6) : 0);
    stage(0, 21, 1 + below(4));
    stage(1, 1, 1);
    stage(1, 4, 1);
    SLOT(CALL1, texture, TEXTURE8_SET_LOD)(texture, rare(4) ? below(5) : 0);
    call2(DEVICE8_SET_TEXTURE, 0, (DWORD)texture);
    for (v = 0; v < 4; v++) {
        float x = (v & 1) != 0 ? 24.0f : 0.0f;
        float y = (v & 2) != 0 ? 24.0f : 0.0f;
        DWORD *at = list + 7 * v;
        at[0] = bits(x);
        at[1] = bits(y);
        at[2] = 0;
        at[3] = bits(rare(6) ? 0.5f : 1.0f);
        at[4] = 0xFFFFFFFFu;
        at[5] = bits((x * w + y * skew * h) / (float)(int)form[6] + real(0.125f) * 0.01f);
        at[6] = bits((y * h - x * skew * w) / (float)(int)form[7]);
    }
    call1(DEVICE8_SET_VERTEX_SHADER, 0x144);
    return draw_up(5, 2, list, 7);
}

void entry(void) {
    static const DWORD unsettled[] = {33, 59, 75, 211, 213, 217, 235};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8mip");
    make_ladders();
    for (i = 0; i < PICTURES; i++) {
        DWORD hr = aim(21, NULL);
        hr |= clear(1, 0, ONE, 0);
        call0(DEVICE8_BEGIN_SCENE);
        hr |= shrunk(i);
        call0(DEVICE8_END_SCENE);
        if (is_settled(unsettled, COUNT(unsettled), i)) {
            picture("mip", i, hr);
        }
        SLOT(CALL0, target, SURFACE8_RELEASE)(target);
    }
    put("d3d8mip: end\r\n");
    ExitProcess(42);
}
