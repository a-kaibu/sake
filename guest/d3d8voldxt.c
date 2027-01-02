/* 圧縮形式 (DXT) の体積テクスチャの Lock の幅と、3 成分の座標の標本を測る Direct3D 8 のゲスト。 */
#include "d3d8dev.h"

/* D3DFVF_XYZRHW | D3DFVF_TEX1 | D3DFVF_TEXCOORDSIZE3(0)。 */
#define DIRECTED 0x10104u

static DWORD scene_number;

/* `format` (4 × 4 の塊が `block` バイト) の 8 × 8 × 4 の体積を、乱数の塊で作り、段ごとの行と面の幅を書く。 */
static void *formatted(DWORD format, DWORD block) {
    void *made = 0;
    DWORD locked[3];
    DWORD level, x, y, z;
    DWORD hr = SLOT(CALL8, dev, DEVICE8_CREATE_VOLUME_TEXTURE)(dev, 8, 8, 4, 3, 0, format, 1, (DWORD)&made);
    line("create", hr);
    if (hr != 0) {
        return 0;
    }
    for (level = 0; level < 3; level++) {
        DWORD side = ((8u >> level) + 3) / 4;
        DWORD d = 4u >> level;
        hr = SLOT(CALL4, made, VOLUMETEXTURE8_LOCK_BOX)(made, level, (DWORD)locked, 0, 0);
        d3d_words("pitches", hr, locked, 2);
        for (z = 0; z < d; z++) {
            for (y = 0; y < side; y++) {
                DWORD *row = (DWORD *)(locked[2] + z * locked[1] + y * locked[0]);
                for (x = 0; x < side * block / 4; x++) {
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

void entry(void) {
    static const DWORD formats[][2] = {{0x31545844u, 8}, {0x32545844u, 16}, {0x33545844u, 16}, {0x34545844u, 16}, {0x35545844u, 16}};
    static const float from[3] = {-0.3f, -0.2f, 0.1f};
    static const float right[3] = {1.41f, 0.13f, 0.49f};
    static const float down[3] = {0.19f, 1.27f, 0.61f};
    static const float near[3] = {0.05f, 0.07f, 0.13f};
    static const float across[3] = {0.53f, 0.03f, 0.31f};
    static const float under[3] = {0.07f, 0.47f, 0.37f};
    DWORD kind, filter;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8voldxt");
    line("aim", aim(21, NULL));
    render(7, 0);
    render(22, 1);
    render(137, 0);
    stage(0, 1, 2);
    stage(0, 2, 2);
    call1(DEVICE8_SET_VERTEX_SHADER, DIRECTED);
    for (kind = 0; kind < COUNT(formats); kind++) {
        void *made;
        line("format", formats[kind][0]);
        made = formatted(formats[kind][0], formats[kind][1]);
        if (made == 0) {
            continue;
        }
        call2(DEVICE8_SET_TEXTURE, 0, (DWORD)made);
        addressed(1, 1, 1);
        for (filter = 1; filter <= 2; filter++) {
            filters(filter, 0);
            shown(from, right, down, level);
            shown(near, across, under, deep);
            filters(filter, 1);
            shown(from, right, down, level);
        }
        addressed(3, 2, 3);
        filters(2, 0);
        shown(from, right, down, level);
    }
    put("d3d8voldxt: end\r\n");
    ExitProcess(42);
}
