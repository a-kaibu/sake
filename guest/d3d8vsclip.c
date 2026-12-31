/*
 * 頂点シェーダーの出力を切り取りの面で切る描画を測る Direct3D 8 のゲスト。位置と色を写すだけのシェーダーで、切り取りの空間の頂点と面を
 * 乱数で選び、場面ごとに画素の FNV-1a を書く。
 */
#include "d3d8scene.h"

#define SCENES 264u
/* 位置の四成分と色。 */
#define WORDS 5u

static DWORD handle;

static void shader(void) {
    static const DWORD declaration[] = {0x20000000u, 0x40030000u, 0x40040001u, 0xFFFFFFFFu};
    static const DWORD code[] = {0xFFFE0101u, 1, 0xC00F0000u, 0x90E40000u, 1, 0xD00F0000u, 0x90E40001u, 0x0000FFFFu};
    line("shader", SLOT(CALL4, dev, DEVICE8_CREATE_VERTEX_SHADER)(dev, (DWORD)declaration, (DWORD)code, (DWORD)&handle, 0));
}

/* 三角形の重心の近くを通り、重心を内に残す面を六つ据える。 */
static void cuts(const float spots[6][4]) {
    DWORD n, k;
    for (n = 0; n < 6; n++) {
        DWORD plane[4];
        float at = 0;
        float share = real(0.3f) + 0.4f;
        DWORD corner = below(3);
        for (k = 0; k < 4; k++) {
            float center = (spots[0][k] + spots[1][k] + spots[2][k]) / 3;
            float near = spots[corner][k];
            float normal = (center - near) + real(k < 2 ? 0.5f : 0.1f);
            plane[k] = bits(normal);
            at += normal * (center + (near - center) * share);
        }
        /* 正規化しない面。定数の項は、面の上の点から決める。 */
        {
            float w = (spots[0][3] + spots[1][3] + spots[2][3]) / 3;
            float d;
            union {
                DWORD bits;
                float value;
            } last;
            last.bits = plane[3];
            d = last.value - at / w;
            plane[3] = bits(d);
        }
        call2(DEVICE8_SET_CLIP_PLANE, n, (DWORD)plane);
    }
}

static void scene(DWORD number, int is_shown) {
    float spots[6][4];
    DWORD list[6 * WORDS];
    DWORD count = 1 + below(2);
    DWORD mask = number % 4 == 0 ? 1u << below(6) : 1 + below(63);
    DWORD hr, i, k;
    for (i = 0; i < 6; i++) {
        float w = number & 1 ? real(0.75f) + 1.25f : 1.0f;
        spots[i][0] = real(1.3f) * w;
        spots[i][1] = real(1.3f) * w;
        spots[i][2] = (real(0.5f) + 0.5f) * w;
        spots[i][3] = w;
        for (k = 0; k < 4; k++) {
            list[i * WORDS + k] = bits(spots[i][k]);
        }
        list[i * WORDS + 4] = word();
    }
    hr = aim(21, NULL);
    hr |= clear(1, 0, ONE, 0);
    usual_states();
    stage(0, 1, 2);
    stage(0, 2, 0);
    stage(0, 4, 2);
    stage(0, 5, 0);
    stage(1, 1, 1);
    stage(1, 4, 1);
    call2(DEVICE8_SET_TEXTURE, 0, 0);
    render(7, 0);
    render(22, 1);
    render(137, 0);
    render(9, number % 8 == 7 ? 1 : 2);
    cuts((const float (*)[4])spots);
    render(152, mask);
    /* 後ろの場面は、面とシェーダーが読まないはずの視点と射影の行列を据える。 */
    if (number >= 240) {
        for (i = 2; i <= 3; i++) {
            DWORD matrix[16];
            for (k = 0; k < 16; k++) {
                matrix[k] = bits((k % 5 == 0 ? 1.0f : 0.0f) + real(0.5f));
            }
            call2(DEVICE8_SET_TRANSFORM, i, (DWORD)matrix);
        }
    }
    call1(DEVICE8_SET_VERTEX_SHADER, handle);
    call0(DEVICE8_BEGIN_SCENE);
    hr |= draw_up(4, count, list, WORDS);
    call0(DEVICE8_END_SCENE);
    render(152, 0);
    if (is_shown) {
        picture("clip", number, hr);
    }
    SLOT(CALL0, target, SURFACE8_RELEASE)(target);
}

void entry(void) {
    /* 切った三角形の補間が実機と一つ違う画素のある場面は、描くが書かない (docs/measured/d3d8.md)。 */
    static const DWORD unsettled[] = {24, 84, 136, 245};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8vsclip");
    shader();
    for (i = 0; i < SCENES; i++) {
        scene(i, is_settled(unsettled, COUNT(unsettled), i));
    }
    put("d3d8vsclip: end\r\n");
    ExitProcess(42);
}
