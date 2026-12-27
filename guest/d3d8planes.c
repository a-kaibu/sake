#define SCENE_DUMP
/*
 * Direct3D 8 の切り取りの面の順を測るシナリオ (d3d8)。三角形の角を何枚もの面で切り、描く先の画素の FNV-1a を書く。
 */
#include "d3d8scene.h"

#define PICTURES 400u

static void *depth;

/* 広さのある三角形を 2 枚。`fvf` の位置・重み・法線・色・座標を乱数で埋める。 */
static DWORD list[6 * 24];

static DWORD fill(DWORD fvf, int is_wide) {
    static const float corners[6][2] = {{-0.8f, -0.8f}, {0, 0.9f}, {0.8f, -0.7f}, {-0.9f, 0.6f}, {0.9f, 0.7f}, {0.1f, -0.9f}};
    DWORD *into = list;
    DWORD v, k;
    DWORD kind = fvf & 0xE;
    for (v = 0; v < 6; v++) {
        if (kind == 4) {
            *into++ = bits(corners[v][0] * 11 + 12 + real(1));
            *into++ = bits(corners[v][1] * 11 + 12 + real(1));
            *into++ = bits(real(0.5f) + 0.5f);
            *into++ = bits(is_wide ? real(0.75f) + 1.0f : 1.0f);
        } else {
            *into++ = bits(corners[v][0] * (is_wide ? 1.5f : 1.0f) + real(0.125f));
            *into++ = bits(corners[v][1] * (is_wide ? 1.5f : 1.0f) + real(0.125f));
            *into++ = bits(real(0.75f) + 0.5f);
            for (k = kind >= 6 ? (kind - 4) / 2 : 0; k > 0; k--) {
                *into++ = bits(real(0.5f) + 0.5f);
            }
        }
        for (k = (fvf & 0x10) != 0 ? 3 : 0; k > 0; k--) {
            *into++ = bits(real(1) - (k == 1 ? 0.75f : 0));
        }
        for (k = ((fvf >> 6) & 1) + ((fvf >> 7) & 1); k > 0; k--) {
            *into++ = word();
        }
        for (k = 2 * (fvf >> 8); k > 0; k--) {
            *into++ = bits(real(2));
        }
    }
    return (DWORD)(into - list) / 6;
}

static void plain(void) {
    DWORD k;
    usual_states();
    for (k = 0; k < 3; k++) {
        call2(DEVICE8_LIGHT_ENABLE, k, 0);
    }
    render(7, 0);
    render(8, 3);
    render(22, 1);
    render(35, 0);
    render(47, 0);
    render(128, 0);
    render(137, 0);
    render(140, 0);
    render(151, 0);
    render(152, 0);
    stage(0, 1, 2);
    stage(0, 2, 0);
    stage(0, 4, 2);
    stage(0, 5, 0);
    stage(1, 1, 1);
    stage(1, 4, 1);
    call2(DEVICE8_SET_TEXTURE, 0, 0);
    matrices();
}


/* 三角形の重心を内に残し、角の近くを通る面。 */
static void cuts(DWORD words) {
    DWORD n, k;
    for (n = 0; n < 6; n++) {
        DWORD plane[4];
        float normal[3];
        float middle = 0;
        float at = 0;
        float share = real(0.25f) + 0.5f;
        const DWORD *corner = list + below(3) * words;
        for (k = 0; k < 3; k++) {
            const float *a = (const float *)list + k;
            float center = (a[0] + a[words] + a[2 * words]) / 3;
            float near = ((const float *)corner)[k];
            normal[k] = (center - near) + real(1);
            middle += normal[k] * center;
            at += normal[k] * (center + (near - center) * share);
        }
        for (k = 0; k < 3; k++) {
            plane[k] = bits(middle < at ? -normal[k] : normal[k]);
        }
        plane[3] = bits(middle < at ? at : -at);
        call2(DEVICE8_SET_CLIP_PLANE, n, (DWORD)plane);
    }
}

void entry(void) {
    static const DWORD unsettled[] = {8, 42};
    DWORD one[16];
    DWORD i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8planes");
    make_textures();
    line("depth", SLOT(CALL5, dev, DEVICE8_CREATE_DEPTH_STENCIL_SURFACE)(dev, SIDE, SIDE, 75, 0, (DWORD)&depth));
    for (k = 0; k < 16; k++) {
        one[k] = bits(k % 5 == 0 ? 1.0f : 0.0f);
    }
    for (i = 0; i < PICTURES; i++) {
        DWORD hr = aim(21, depth);
        DWORD words;
        hr |= clear(3, 0, ONE, 0);
        plain();
        call2(DEVICE8_SET_TRANSFORM, 256, (DWORD)one);
        if (i & 1) {
            call2(DEVICE8_SET_TRANSFORM, 2, (DWORD)one);
            call2(DEVICE8_SET_TRANSFORM, 3, (DWORD)one);
        }
        words = fill(0x42, i >> 1 & 1);
        cuts(words);
        render(152, 1 + below(63));
        render(22, 1);
        call1(DEVICE8_SET_VERTEX_SHADER, 0x42);
        call0(DEVICE8_BEGIN_SCENE);
        hr |= draw_up(4, 1, list, words);
        call0(DEVICE8_END_SCENE);
        if (is_settled(unsettled, COUNT(unsettled), i)) {
            picture("planes", i, hr);
        }
        SLOT(CALL0, target, SURFACE8_RELEASE)(target);
    }
    put("d3d8planes: end\r\n");
    ExitProcess(42);
}
