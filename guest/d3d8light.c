/*
 * Direct3D 8 の頂点の段のシナリオ (d3d8)。光と材質、霧、切り取りの面、座標の巻き (D3DRS_WRAP0)、行列の混ぜ、奥行のずらしの
 * どれか一つを乱数の状態で使う三角形を描き、描く先の画素の FNV-1a を書く。
 */
#define SCENE_DUMP
#include "d3d8scene.h"

#define PICTURES 480u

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

static void light(DWORD index, DWORD kind) {
    DWORD l[26];
    DWORD k;
    l[0] = kind;
    for (k = 1; k < 13; k++) {
        l[k] = bits((real(1) + 1) / 2);
    }
    l[13] = bits(real(2));
    l[14] = bits(real(2));
    l[15] = bits(-1 + real(1));
    l[16] = bits(real(1));
    l[17] = bits(real(1));
    l[18] = bits(1);
    l[19] = bits(8);
    l[20] = bits(rare(2) ? 1.0f : 1.5f);
    l[21] = bits(0.5f);
    l[22] = bits(0.25f);
    l[23] = bits(0.125f);
    l[24] = bits(0.6f);
    l[25] = bits(1.8f);
    call2(DEVICE8_SET_LIGHT, index, (DWORD)l);
    call2(DEVICE8_LIGHT_ENABLE, index, 1);
}

static DWORD lit(DWORD i) {
    static const DWORD forms[] = {0x12, 0x52, 0x1D2, 0x152, 0xD2, 0x42};
    DWORD m[17];
    DWORD k;
    for (k = 0; k < 16; k++) {
        m[k] = bits((real(1) + 1) / 2);
    }
    m[16] = bits(rare(4) ? 0.0f : real(4) + 6);
    call1(DEVICE8_SET_MATERIAL, (DWORD)m);
    render(137, 1);
    render(139, word());
    light(0, 1 + below(3));
    if (rare(2)) {
        light(1, 1 + below(3));
    }
    render(9, 1 + below(2));
    render(29, below(2));
    render(142, below(2));
    render(143, below(2));
    render(141, !rare(4));
    for (k = 145; k <= 148; k++) {
        render(k, below(3));
    }
    return forms[i % COUNT(forms)];
}

static DWORD fogged(void) {
    static const DWORD forms[] = {0x42, 0xC2, 0x44, 0xC4};
    DWORD end = bits(real(0.5f) + 1.25f);
    render(28, 1);
    render(34, word());
    render(36, bits(real(0.5f)));
    render(37, end);
    render(38, bits(real(0.5f) + 1));
    render(48, below(2));
    render(35, rare(2) ? below(4) : 0);
    render(140, below(4));
    return forms[below(COUNT(forms))];
}

static DWORD cut(void) {
    static const DWORD forms[] = {0x42, 0x142, 0x44};
    DWORD k, n;
    for (n = 0; n < 6; n++) {
        DWORD plane[4];
        for (k = 0; k < 4; k++) {
            plane[k] = bits(real(1) + (k == 3 ? 0.5f : 0));
        }
        call2(DEVICE8_SET_CLIP_PLANE, n, (DWORD)plane);
    }
    render(152, rare(2) ? 1u << below(6) : below(64));
    return forms[below(COUNT(forms))];
}

static DWORD wound(DWORD i) {
    static const DWORD forms[] = {0x142, 0x144, 0x104};
    stage(0, 1, 2);
    stage(0, 2, 2);
    stage(0, 11, 0);
    stage(0, 13, 1);
    stage(0, 14, 1);
    stage(0, 16, 1);
    stage(0, 17, 1);
    call2(DEVICE8_SET_TEXTURE, 0, (DWORD)textures[i % 8]);
    render(128, 1 + below(3));
    if (rare(2)) {
        render(8, 1 + below(2));
    }
    return forms[below(COUNT(forms))];
}

static DWORD mixed(void) {
    static const DWORD forms[] = {0x46, 0x48, 0x4A, 0x56};
    static const DWORD blends[] = {0, 1, 1, 2, 3, 255, 256};
    DWORD n, k;
    for (n = 0; n < 4; n++) {
        DWORD matrix[16];
        for (k = 0; k < 16; k++) {
            matrix[k] = bits((k % 5 == 0 ? 1.0f : 0.0f) + (k % 4 == 3 ? 0.0f : real(0.25f)));
        }
        call2(DEVICE8_SET_TRANSFORM, 256 + n, (DWORD)matrix);
    }
    render(151, blends[below(COUNT(blends))]);
    render(170, bits(real(0.5f) + 0.5f));
    return forms[below(COUNT(forms))];
}

static DWORD shifted(DWORD i) {
    static const DWORD forms[] = {0x42, 0x44};
    render(7, 1);
    render(14, 1);
    render(23, 4);
    render(47, below(17));
    (void)i;
    return forms[below(COUNT(forms))];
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

/* 頂点 `a` と `b` を入れ替える。 */
static void swap(DWORD a, DWORD b, DWORD words) {
    DWORD k;
    for (k = 0; k < words; k++) {
        DWORD held = list[a * words + k];
        list[a * words + k] = list[b * words + k];
        list[b * words + k] = held;
    }
}

void entry(void) {
    static const DWORD kinds[] = {4, 5, 6, 4, 5, 1, 2, 3};
    static const DWORD counts[] = {2, 4, 4, 2, 4, 6, 3, 5};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8light");
    make_textures();
    line("depth", SLOT(CALL5, dev, DEVICE8_CREATE_DEPTH_STENCIL_SURFACE)(dev, SIDE, SIDE, 75, 0, (DWORD)&depth));
    for (i = 0; i < PICTURES; i++) {
        DWORD hr = aim(21, depth);
        DWORD fvf = 0;
        DWORD words, k, pick, kind, count;
        hr |= clear(3, 0, ONE, 0);
        plain();
        switch (i % 6) {
        case 0:
            fvf = lit(i / 6);
            break;
        case 1:
            fvf = fogged();
            break;
        case 2:
            fvf = cut();
            break;
        case 3:
            fvf = wound(i / 6);
            break;
        case 4:
            fvf = mixed();
            break;
        default:
            fvf = shifted(i);
            break;
        }
        words = fill(fvf, rare(2));
        for (k = below(4); k > 0; k--) {
            swap(below(6), below(6), words);
        }
        pick = below(COUNT(kinds));
        kind = kinds[pick];
        count = counts[pick];
        render(154, bits(real(3) + 4));
        if (rare(4)) {
            render(9, 1);
        }
        call1(DEVICE8_SET_VERTEX_SHADER, fvf);
        {
            static const DWORD which[] = {151, 152, 47, 128, 140, 35, 48, 9, 29, 137, 141, 142, 143, 145, 146, 147, 148};
            DWORD got[COUNT(which)];
            for (k = 0; k < COUNT(which); k++) {
                call2(DEVICE8_GET_RENDER_STATE, which[k], (DWORD)&got[k]);
            }
            d3d_words("info", fvf, got, COUNT(which));
            for (k = 0; k < 6; k++) {
                d3d_words("vert", k, list + k * words, words);
            }
            {
                DWORD held[26];
                call1(DEVICE8_GET_MATERIAL, (DWORD)held);
                d3d_words("material", held[16], held, 17);
                for (k = 0; k < 2; k++) {
                    call2(DEVICE8_GET_LIGHT, k, (DWORD)held);
                    d3d_words("lamp", k, held, 26);
                }
            }
            for (k = 0; k < 6; k++) {
                DWORD plane[16];
                call2(DEVICE8_GET_CLIP_PLANE, k, (DWORD)plane);
                d3d_words("plane", k, plane, 4);
                call2(DEVICE8_GET_TRANSFORM, k < 2 ? 2 + k : 254 + k, (DWORD)plane);
                d3d_words("matrix", k < 2 ? 2 + k : 254 + k, plane, 16);
            }
        }
        call0(DEVICE8_BEGIN_SCENE);
        hr |= draw_up(kind, count, list, words);
        if (i % 6 == 5) {
            /* 同じ場所に、ずらしを変えて重ねる。 */
            render(47, below(17));
            for (k = 0; k < 6; k++) {
                list[k * words + words - 1] = word();
            }
            hr |= draw_up(kind, count, list, words);
        }
        call0(DEVICE8_END_SCENE);
        picture("light", i, hr);
        SLOT(CALL0, target, SURFACE8_RELEASE)(target);
    }
    put("d3d8light: end\r\n");
    ExitProcess(42);
}
