/* 体積テクスチャを 3 成分の座標で標本して描く Direct3D 8 のゲスト。 */
#define SCENE_DUMP
#include "d3d8dev.h"

/* D3DFVF_XYZRHW | D3DFVF_TEX1 | D3DFVF_TEXCOORDSIZE3(0)。 */
#define DIRECTED 0x10104u

static DWORD scene_number;

/* `format` (1 テクセルが `bytes` バイト) の体積を、乱数の画素で作る。 */
static void *formatted(DWORD width, DWORD height, DWORD depth, DWORD levels, DWORD format, DWORD bytes);

static void *volume(DWORD width, DWORD height, DWORD depth, DWORD levels) {
    return formatted(width, height, depth, levels, 21, 4);
}

static void *formatted(DWORD width, DWORD height, DWORD depth, DWORD levels, DWORD format, DWORD bytes) {
    void *made = 0;
    DWORD locked[3];
    DWORD level, x, y, z;
    DWORD hr = SLOT(CALL8, dev, DEVICE8_CREATE_VOLUME_TEXTURE)(dev, width, height, depth, levels, 0, format, 1, (DWORD)&made);
    if (hr != 0) {
        line("create", hr);
        return 0;
    }
    for (level = 0; level < levels; level++) {
        DWORD w = width >> level ? width >> level : 1;
        DWORD h = height >> level ? height >> level : 1;
        DWORD d = depth >> level ? depth >> level : 1;
        SLOT(CALL4, made, VOLUMETEXTURE8_LOCK_BOX)(made, level, (DWORD)locked, 0, 0);
        for (z = 0; z < d; z++) {
            for (y = 0; y < h; y++) {
                DWORD *row = (DWORD *)(locked[2] + z * locked[1] + y * locked[0]);
                for (x = 0; x < (w * bytes + 3) / 4; x++) {
                    row[x] = word();
                }
            }
        }
        SLOT(CALL1, made, VOLUMETEXTURE8_UNLOCK_BOX)(made, level);
    }
    return made;
}

/* 左上の座標 `from` と、右と下の端までの変化 `right`・`down` の四角。`rhw` は四隅の逆数。 */
static void shown(const float from[3], const float right[3], const float down[3], const float rhw[4]) {
    const float low = -0.5f;
    const float high = (float)SIDE - 0.5f;
    DWORD list[4 * 7];
    DWORD i, k;
    for (i = 0; i < 4; i++) {
        list[7 * i] = bits((i & 1) ? high : low);
        list[7 * i + 1] = bits((i & 2) ? high : low);
        list[7 * i + 2] = bits(0.5f);
        list[7 * i + 3] = bits(rhw[i]);
        for (k = 0; k < 3; k++) {
            list[7 * i + 4 + k] = bits(from[k] + ((i & 1) ? right[k] : 0.0f) + ((i & 2) ? down[k] : 0.0f));
        }
    }
    clear(1, 0xFF000000u, ONE, 0);
    call0(DEVICE8_BEGIN_SCENE);
    draw_up(5, 2, list, 7);
    call0(DEVICE8_END_SCENE);
    picture("scene", scene_number++, 0);
}

static void filters(DWORD mag, DWORD mip) {
    stage(0, 16, mag);
    stage(0, 17, mag);
    stage(0, 18, mip);
}

static void addressed(DWORD u, DWORD v, DWORD w) {
    stage(0, 13, u);
    stage(0, 14, v);
    stage(0, 25, w);
}

static const float level[4] = {1.0f, 1.0f, 1.0f, 1.0f};
static const float deep[4] = {1.0f, 0.25f, 0.5f, 2.0f};

/* 同じ場面の組: 平行な二つと遠近の一つ。 */
static void plain_set(void) {
    static const float zero[3] = {0.0f, 0.0f, 0.0f};
    static const float across[3] = {1.0f, 0.0f, 0.83f};
    static const float below[3] = {0.0f, 1.0f, 0.0f};
    static const float from[3] = {0.03f, 0.11f, 0.07f};
    static const float right[3] = {0.71f, 0.13f, 0.29f};
    static const float down[3] = {0.19f, 0.77f, 0.61f};
    shown(zero, across, below, level);
    shown(from, right, down, level);
    shown(from, right, down, deep);
}

void entry(void) {
    static const float from[3] = {-0.7f, -0.6f, -0.65f};
    static const float right[3] = {2.3f, 0.0f, 0.9f};
    static const float down[3] = {0.0f, 2.2f, 1.3f};
    void *cube, *flat, *probe[3];
    DWORD filter, mode, mip, axis;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("SakeVolume");
    line("aim", aim(21, NULL));
    render(7, 0);
    render(22, 1);
    render(137, 0);
    stage(0, 1, 2);
    stage(0, 2, 2);
    cube = volume(8, 8, 8, 1);
    flat = volume(16, 8, 4, 5);
    probe[0] = volume(128, 2, 2, 1);
    probe[1] = volume(2, 128, 2, 1);
    probe[2] = volume(2, 2, 128, 1);
    call1(DEVICE8_SET_VERTEX_SHADER, DIRECTED);
    for (filter = 1; filter <= 2; filter++) {
        filters(filter, 0);
        addressed(1, 1, 1);
        call2(DEVICE8_SET_TEXTURE, 0, (DWORD)cube);
        plain_set();
        call2(DEVICE8_SET_TEXTURE, 0, (DWORD)flat);
        plain_set();
        /* 一つの軸だけが長い体積の、遠近の付いた場面。 */
        for (axis = 0; axis < 3; axis++) {
            float start[3] = {0.1f, 0.2f, 0.3f};
            float over[3] = {0.0f, 0.0f, 0.0f};
            float under[3] = {0.0f, 0.0f, 0.0f};
            start[axis] = 0.013f;
            over[axis] = 0.91f;
            under[axis] = 0.067f;
            call2(DEVICE8_SET_TEXTURE, 0, (DWORD)probe[axis]);
            shown(start, over, under, deep);
            shown(start, over, under, level);
        }
        /* 座標の外。 */
        call2(DEVICE8_SET_TEXTURE, 0, (DWORD)cube);
        render(0, 0);
        stage(0, 15, 0x80402010u);
        for (mode = 1; mode <= 5; mode++) {
            addressed(mode, mode, mode);
            shown(from, right, down, level);
        }
        addressed(1, 3, 2);
        shown(from, right, down, level);
        addressed(3, 2, 4);
        shown(from, right, down, level);
    }
    /* 小さい段。軸ごとに縮み方を変える。 */
    call2(DEVICE8_SET_TEXTURE, 0, (DWORD)flat);
    addressed(1, 1, 1);
    for (filter = 1; filter <= 2; filter++) {
        for (mip = 1; mip <= 2; mip++) {
            static const float zero[3] = {0.0f, 0.0f, 0.0f};
            static const float by[4][2][3] = {
                {{3.1f, 0.0f, 0.0f}, {0.0f, 0.4f, 0.0f}},
                {{0.4f, 0.0f, 0.0f}, {0.0f, 5.3f, 0.0f}},
                {{0.3f, 0.0f, 9.7f}, {0.0f, 0.3f, 0.0f}},
                {{2.2f, 0.7f, 1.9f}, {0.5f, 1.8f, 4.1f}},
            };
            filters(filter, mip);
            for (axis = 0; axis < 4; axis++) {
                shown(zero, by[axis][0], by[axis][1], level);
            }
            shown(zero, by[3][0], by[3][1], deep);
        }
    }
    /* 他の形式。X8R8G8B8、R5G6B5、A1R5G5B5、A4R4G4B4、L8、A8L8。 */
    {
        static const DWORD formats[][2] = {{22, 4}, {23, 2}, {25, 2}, {26, 2}, {50, 1}, {51, 2}};
        DWORD kind;
        for (kind = 0; kind < COUNT(formats); kind++) {
            void *other = formatted(8, 8, 4, 4, formats[kind][0], formats[kind][1]);
            static const float from_to[3] = {0.03f, 0.11f, 0.07f};
            static const float right_to[3] = {1.21f, 0.13f, 0.49f};
            static const float down_to[3] = {0.19f, 1.27f, 0.61f};
            if (other == 0) {
                continue;
            }
            call2(DEVICE8_SET_TEXTURE, 0, (DWORD)other);
            for (filter = 1; filter <= 2; filter++) {
                for (mip = 0; mip <= 2; mip += 2) {
                    filters(filter, mip);
                    shown(from_to, right_to, down_to, level);
                }
                /* 縁の色。 */
                filters(filter, 0);
                addressed(4, 4, 4);
                shown(from, right, down, level);
                addressed(1, 1, 1);
            }
        }
    }
    ExitProcess(42);
}
