/*
 * texbeml と texbem の、色の作り方を一点ずつ測る調べ物。元の値・倍率・ずれ・行列を決めて、真ん中の画素を書く。
 */
#include "d3d8scene.h"

static void *source_map;
static void *colors_map;
static DWORD code[16];
/* 元のテクスチャの画素のバイト数。 */
static DWORD width = 4;

static void one(DWORD number, DWORD minor, DWORD op, DWORD from, DWORD du_dv_l, float scale, float offset,
                const float matrix[4]) {
    DWORD list[6 * 8];
    DWORD handle = 0, hr, i, n = 0, y, x;
    DWORD locked[2] = {0, 0};
    DWORD got[3];
    static const float place[6][2] = {{-0.5f, -0.5f}, {24, -0.5f}, {-0.5f, 24}, {-0.5f, 24}, {24, -0.5f}, {24, 24}};
    code[n++] = 0xFFFF0100u | minor;
    code[n++] = 66;
    code[n++] = 0xB00F0000u;
    code[n++] = op;
    code[n++] = 0xB00F0001u;
    code[n++] = from;
    code[n++] = 1;
    code[n++] = 0x800F0000u;
    code[n++] = 0xB0E40001u;
    code[n++] = 0x0000FFFFu;
    hr = minor == 0 ? 0 : call2(DEVICE8_CREATE_PIXEL_SHADER, (DWORD)code, (DWORD)&handle);
    if (hr != 0) {
        d3d_words("refused", hr, &number, 1);
        return;
    }
    SLOT(CALL4, source_map, TEXTURE8_LOCK_RECT)(source_map, 0, (DWORD)locked, 0, 0);
    for (i = 0; i < width; i++) {
        ((BYTE *)locked[1])[i] = (BYTE)(du_dv_l >> (8 * i));
    }
    SLOT(CALL1, source_map, TEXTURE8_UNLOCK_RECT)(source_map, 0);
    for (i = 0; i < 6; i++) {
        list[8 * i] = bits(place[i][0]);
        list[8 * i + 1] = bits(place[i][1]);
        list[8 * i + 2] = bits(0.5f);
        list[8 * i + 3] = ONE;
        list[8 * i + 4] = bits(0.5f);
        list[8 * i + 5] = bits(0.5f);
        list[8 * i + 6] = bits(0.375f);
        list[8 * i + 7] = bits(0.375f);
    }
    aim(21, NULL);
    clear(1, 0, ONE, 0);
    usual_states();
    for (i = 0; i < 2; i++) {
        stage(i, 11, i);
        stage(i, 13, 3);
        stage(i, 14, 3);
        stage(i, 16, 1);
        stage(i, 17, 1);
        stage(i, 24, 0);
    }
    for (i = 0; i < 4; i++) {
        stage(1, 7 + i, bits(matrix[i]));
        stage(0, 7 + i, bits(0));
    }
    stage(1, 22, bits(scale));
    stage(1, 23, bits(offset));
    stage(0, 22, bits(0.125f));
    stage(0, 23, bits(0));
    if (minor == 0) {
        /* 固定機能: 段 0 が凹凸と明るさ、段 1 が色。 */
        stage(0, 1, 23);
        stage(0, 2, 2);
        stage(0, 4, 2);
        stage(0, 5, 2);
        stage(1, 1, 2);
        stage(1, 2, 2);
        stage(1, 4, 2);
        stage(1, 5, 2);
        stage(2, 1, 1);
        stage(0, 22, bits(scale));
        stage(0, 23, bits(offset));
        for (i = 0; i < 4; i++) {
            stage(0, 7 + i, bits(matrix[i]));
        }
    }
    call2(DEVICE8_SET_TEXTURE, 0, (DWORD)source_map);
    call2(DEVICE8_SET_TEXTURE, 1, (DWORD)colors_map);
    call1(DEVICE8_SET_VERTEX_SHADER, 0x204u);
    call1(DEVICE8_SET_PIXEL_SHADER, minor == 0 ? 0 : handle);
    call0(DEVICE8_BEGIN_SCENE);
    hr = draw_up(4, 2, list, 8);
    call0(DEVICE8_END_SCENE);
    call1(DEVICE8_SET_PIXEL_SHADER, 0);
    if (minor != 0) {
        call1(DEVICE8_DELETE_PIXEL_SHADER, handle);
    }
    SLOT(CALL3, target, SURFACE8_LOCK_RECT)(target, (DWORD)locked, 0, 0x10);
    y = 12;
    x = 12;
    got[0] = number;
    got[1] = *(const DWORD *)(locked[1] + y * locked[0] + 4 * x);
    got[2] = du_dv_l;
    d3d_words("px", hr, got, 3);
    SLOT(CALL0, target, SURFACE8_UNLOCK_RECT)(target);
    SLOT(CALL0, target, SURFACE8_RELEASE)(target);
}

static DWORD make(void **into, DWORD w, DWORD h, DWORD format) {
    return SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, w, h, 1, 0, format, 1, (DWORD)into);
}

void entry(void) {
    DWORD i, k, number = 0;
    DWORD locked[2] = {0, 0};
    static const DWORD ls[4] = {0x00u, 0x40u, 0x80u, 0xFFu};
    static const float scales[6] = {-2, -1, 0, 0.5f, 1, 2};
    static const float offsets[4] = {-0.5f, 0, 0.25f, 1};
    static const float none[4] = {0, 0, 0, 0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8beml");
    make(&source_map, 1, 1, 21);
    make(&colors_map, 4, 4, 21);
    SLOT(CALL4, colors_map, TEXTURE8_LOCK_RECT)(colors_map, 0, (DWORD)locked, 0, 0);
    for (i = 0; i < 16; i++) {
        ((DWORD *)(locked[1] + (i / 4) * locked[0]))[i % 4] =
            0x60000000u + i * 0x01000000u + ((200 - i * 8) << 16) + ((100 + i * 4) << 8) + (50 + i);
    }
    SLOT(CALL1, colors_map, TEXTURE8_UNLOCK_RECT)(colors_map, 0);
    /* 倍率とずれと明るさの元。行列は 0。 */
    for (i = 0; i < 4 * 6 * 4; i++) {
        one(number++, 1 + i % 2 * 2, 68, 0xB0E40000u, 0xFF000000u | ls[i / 24], scales[i / 4 % 6], offsets[i % 4], none);
    }
    /* 行列の一つずつ。texbem (67) と texbeml (68)。元の赤と緑は別の値。 */
    for (i = 0; i < 4; i++) {
        for (k = 0; k < 8; k++) {
            float matrix[4] = {0, 0, 0, 0};
            static const DWORD values[8] = {0x00400000u, 0x00004000u, 0x00800000u, 0x00008000u,
                                            0x00FF0000u, 0x0000FF00u, 0x00804000u, 0x00408000u};
            matrix[i] = 1.0f;
            one(number++, 1, 67, 0xB0E40000u, 0xFF0000FFu | values[k], 1, 0, matrix);
            one(number++, 1, 68, 0xB0E40000u, 0xFF0000FFu | values[k], 1, 0, matrix);
            /* _bx2 の元。 */
            one(number++, 3, 68, 0xB4E40000u, 0xFF0000FFu | values[k], 1, 0, matrix);
        }
    }
    /* 元の形式ごとの明るさ。texbeml と、固定機能の BUMPENVMAPLUMINANCE。 */
    {
        static const DWORD formats[6] = {21, 50, 60, 61, 62, 63};
        static const DWORD sources[6] = {0x00000000u, 0x40404040u, 0x80808080u, 0xFFFFFFFFu, 0xFF40FF00u, 0x2000FFFFu};
        static const float pairs[4][2] = {{1, 0}, {0.5f, 0.25f}, {2, -0.5f}, {-1, 1}};
        for (i = 0; i < 6; i++) {
            static const DWORD widths[6] = {4, 1, 2, 2, 4, 4};
            SLOT(CALL0, source_map, TEXTURE8_RELEASE)(source_map);
            width = widths[i];
            source_map = NULL;
            {
                DWORD made = make(&source_map, 1, 1, formats[i]);
                d3d_words("source", made, &formats[i], 1);
                if (made != 0) {
                    make(&source_map, 1, 1, 21);
                    width = 4;
                    continue;
                }
            }
            for (k = 0; k < 24; k++) {
                one(number++, 1, 68, 0xB0E40000u, sources[k % 6], pairs[k / 6][0], pairs[k / 6][1], none);
                one(number++, 0, 0, 0, sources[k % 6], pairs[k / 6][0], pairs[k / 6][1], none);
            }
        }
    }
    /* 行列とずれを合わせた場面。同じ値を texbem と texbeml と、固定機能で描く。 */
    SLOT(CALL0, source_map, TEXTURE8_RELEASE)(source_map);
    make(&source_map, 1, 1, 21);
    width = 4;
    for (k = 0; k < 48; k++) {
        float matrix[4];
        DWORD from = 0xFF000000u | (word() & 0x00FFFFFFu);
        float scale = real(2);
        float offset = k < 16 ? 1.0f : k < 32 ? real(1) : 0.5f;
        for (i = 0; i < 4; i++) {
            matrix[i] = real(1);
        }
        d3d_words("case", k, &from, 1);
        one(number++, 1, 67, 0xB0E40000u, from, scale, offset, matrix);
        one(number++, 1, 68, 0xB0E40000u, from, scale, offset, matrix);
        one(number++, 0, 0, 0, from, scale, offset, matrix);
    }
    put("d3d8beml: end\r\n");
    ExitProcess(42);
}
