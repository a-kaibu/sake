/*
 * Direct3D 9 の変換した頂点の形 (d3d9)。XYZRHW に色・二つ目の色・テクスチャの座標を足した各形と、同次座標の逆数が 1 でない頂点で、
 * 一枚の三角形を 32×16 の描く先に描き、黒でない画素の位置と色を書く。テクスチャを据えた描き方と据えない描き方の両方を測る。
 */
#include "d3d9target.h"

#define CX 32u
#define CY 16u
#define LIMIT 96u

static void dump(const char *name) {
    static DWORD places[LIMIT], colors[LIMIT];
    DWORD pitch, x, y, used = 0;
    const BYTE *bits = read_target(&pitch);
    for (y = 0; y < CY; y++) {
        for (x = 0; x < CX; x++) {
            DWORD color = word_at(bits, pitch, x, y) & 0xFFFFFFu;
            if (color != 0 && used < LIMIT) {
                places[used] = y << 16 | x;
                colors[used] = color;
                used++;
            }
        }
    }
    close_target();
    d3d_words(name, used, places, used);
    d3d_words(" colors", used, colors, used);
}

static void *texture;

static DWORD bits_of(float value) {
    union {
        float f;
        DWORD d;
    } wide;
    wide.f = value;
    return wide.d;
}

/* 形 `fvf` の三頂点。色は `colored` なら三頂点で違う値、そうでなければ同じ値。同次座標の逆数は `rhw`。 */
static void shape(DWORD fvf, const float rhw[3], int colored) {
    static const float PLACES[3][2] = {{2, 2}, {20, 3}, {5, 13}};
    static const float UVS[3][2] = {{0, 0}, {1, 0}, {0, 1}};
    static const DWORD MIXED[3] = {0xFFFF0000u, 0xFF00FF00u, 0xFF0000FFu};
    static DWORD words[3 * 12];
    DWORD at, used = 0, stride;
    for (at = 0; at < 3; at++) {
        words[used++] = bits_of(PLACES[at][0]);
        words[used++] = bits_of(PLACES[at][1]);
        words[used++] = bits_of(0.0f);
        words[used++] = bits_of(rhw[at]);
        if (fvf & 0x40u) {
            words[used++] = colored ? MIXED[at] : 0xFF80C0FFu;
        }
        if (fvf & 0x80u) {
            words[used++] = 0xFF202020u;
        }
        if (fvf & 0x300u) {
            words[used++] = bits_of(UVS[at][0]);
            words[used++] = bits_of(UVS[at][1]);
        }
        if (fvf & 0x200u) {
            words[used++] = bits_of(0.5f);
            words[used++] = bits_of(0.5f);
        }
    }
    stride = used / 3 * 4;
    SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, fvf);
    clear_target(0xFF000000u);
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    line("drawn", SLOT(CALL4, dev, DEVICE9_DRAW_PRIMITIVE_UP)(dev, 4, 1, (DWORD)words, stride));
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    dump(" pixels");
}

static void fill_texture(void) {
    static const DWORD TEXELS[4] = {0xFFFFFFFFu, 0xFFFF8040u, 0xFF40FF80u, 0x808040FFu};
    DWORD pitch, x, y;
    BYTE *bits;
    texture = texture_of(2, 2, 0, D3DFMT_A8R8G8B8, MANAGED);
    bits = lock_level(texture, 0, &pitch);
    for (y = 0; y < 2; y++) {
        for (x = 0; x < 2; x++) {
            ((DWORD *)(bits + y * pitch))[x] = TEXELS[y * 2 + x];
        }
    }
    unlock_level(texture);
}

static const DWORD FORMS[] = {0x004u, 0x044u, 0x084u, 0x0C4u, 0x104u, 0x144u, 0x184u, 0x1C4u, 0x204u, 0x244u};

static void forms(void) {
    static const float ONE[3] = {1, 1, 1};
    static const float HALF[3] = {0.5f, 0.5f, 0.5f};
    static const float MIXED[3] = {1, 0.5f, 0.25f};
    static const float *const RHWS[3] = {ONE, HALF, MIXED};
    DWORD textured, form, rhw, colored;
    for (textured = 0; textured < 2; textured++) {
        SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, textured ? (DWORD)texture : 0);
        for (form = 0; form < sizeof(FORMS) / sizeof(FORMS[0]); form++) {
            line("textured", textured);
            line("form", FORMS[form]);
            shape(FORMS[form], ONE, 0);
        }
        for (rhw = 1; rhw < 3; rhw++) {
            for (colored = 0; colored < 2; colored++) {
                /* テクスチャの面の違う色と、逆数の違う面の補間は測るだけで描けないので、ここでは描かない。 */
                if ((textured && (colored || rhw == 2)) || (colored && rhw == 2)) {
                    continue;
                }
                line("textured", textured);
                line("rhw", rhw * 2 + colored);
                shape(0x144u, RHWS[rhw], (int)colored);
            }
        }
        if (!textured) {
            line("gouraud", 0);
            shape(0x044u, ONE, 1);
        }
    }
    SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, 0);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9fvf: start\r\n");
    open_device(CX, CY);
    render_state(7, 0);
    render_state(137, 0);
    render_state(22, 1);
    fill_texture();
    forms();
    d3d_release("texture.release", texture);
    close_device();
    put("d3d9fvf: end\r\n");
    ExitProcess(42);
}
