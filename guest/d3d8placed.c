/*
 * Direct3D 8 の変換済みの頂点の、座標を作る段のシナリオ (d3d8)。値の違う 0 から 3 個の組・段・作り方・組の番号・行列の数の
 * 全ての組み合わせで、座標がそのまま色になるテクスチャを描き、初めと終わりの画素を書く。
 */
#include "d3d8dev.h"

static void *ramp;

static void make_ramp(void) {
    DWORD locked[2] = {0, 0};
    DWORD y, x;
    SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 256, 256, 1, 0, 21, 1, (DWORD)&ramp);
    SLOT(CALL4, ramp, TEXTURE8_LOCK_RECT)(ramp, 0, (DWORD)locked, 0, 0);
    for (y = 0; y < 256; y++) {
        for (x = 0; x < 256; x++) {
            ((DWORD *)(locked[1] + y * locked[0]))[x] = 0xFF000000u | y << 8 | x;
        }
    }
    SLOT(CALL1, ramp, TEXTURE8_UNLOCK_RECT)(ramp, 0);
}

/* 段 `at` を、座標の見えるテクスチャをそのまま出す最後の段にする。 */
static void reveal(DWORD at) {
    stage(at, 1, 2);
    stage(at, 2, 2);
    stage(at, 4, 2);
    stage(at, 5, 2);
    stage(at, 13, 1);
    stage(at, 14, 1);
    stage(at, 16, 1);
    stage(at, 17, 1);
    stage(at, 18, 0);
    stage(at + 1, 1, 1);
    stage(at + 1, 4, 1);
    call2(DEVICE8_SET_TEXTURE, at, (DWORD)ramp);
    render(9, 2);
    render(27, 0);
    render(15, 0);
    render(7, 0);
    render(52, 0);
    render(29, 0);
    render(28, 0);
    render(168, 15);
    render(171, 1);
}

/* 変換済みの頂点の、座標を作る段が読む組。値の違う三つの組と、段・作り方・番号・行列の数の全ての組み合わせ。 */
static void passes(void) {
    static const DWORD fvfs[] = {0x44, 0x144, 0x244, 0x344};
    static DWORD at[4 * 11];
    DWORD n, s, g, i, m, v, k;
    for (n = 0; n < 4; n++) {
        DWORD words = 5 + 2 * n;
        for (v = 0; v < 4; v++) {
            DWORD *to = at + v * words;
            to[0] = bits((v & 1) != 0 ? 30.0f : -1.0f);
            to[1] = bits((v & 2) != 0 ? 30.0f : -1.0f);
            to[2] = bits(0.5f);
            to[3] = ONE;
            to[4] = 0xFF804020u;
            for (k = 0; k < n; k++) {
                to[5 + 2 * k] = bits(0.125f + 0.25f * (float)(int)k + ((v & 1) != 0 ? 0.0625f : 0.0f));
                to[6 + 2 * k] = bits(0.875f - 0.25f * (float)(int)k - ((v & 2) != 0 ? 0.0625f : 0.0f));
            }
        }
        for (s = 0; s < 4; s++) {
            for (g = 0; g < 4; g++) {
                for (i = 0; i < 4; i++) {
                    for (m = 0; m < 3; m++) {
                        DWORD hr;
                        aim(21, 0);
                        clear(1, 0x12345678u, ONE, 0);
                        for (k = 0; k < s; k++) {
                            stage(k, 1, 2); stage(k, 2, 0); stage(k, 4, 2); stage(k, 5, 0); stage(k, 11, k); stage(k, 24, 0);
                            call2(DEVICE8_SET_TEXTURE, k, 0);
                        }
                        reveal(s);
                        stage(s, 11, g << 16 | i);
                        stage(s, 24, m == 2 ? 3 : 2 * m);
                        call1(DEVICE8_SET_VERTEX_SHADER, fvfs[n]);
                        call0(DEVICE8_BEGIN_SCENE);
                        hr = draw_up(5, 2, at, words);
                        call0(DEVICE8_END_SCENE);
                        {
                            DWORD locked[2] = {0, 0};
                            DWORD t[7] = {n, s, g, i, m, 0, 0};
                            SLOT(CALL3, target, SURFACE8_LOCK_RECT)(target, (DWORD)locked, 0, 0x10);
                            t[5] = ((DWORD *)locked[1])[0];
                            t[6] = ((DWORD *)(locked[1] + 23 * locked[0]))[23];
                            SLOT(CALL0, target, SURFACE8_UNLOCK_RECT)(target);
                            d3d_words("pass", hr, t, 7);
                        }
                        SLOT(CALL0, target, SURFACE8_RELEASE)(target);
                    }
                }
            }
        }
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8placed");
    make_ramp();
    passes();
    put("d3d8placed: end\r\n");
    ExitProcess(42);
}
