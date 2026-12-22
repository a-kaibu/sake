#pragma clang diagnostic ignored "-Wunused-function"
#define SCENE_DUMP
/*
 * Direct3D 8 の画素のシナリオ (d3d8)。乱数で選んだ状態・テクスチャ・頂点の場面を描き、描く先の画素の FNV-1a を書く。規則ごとの画素は
 * kikizake の d3d8draw が測り、ここは装置の状態と頂点と面から同じ画素になることを確かめる。
 */
/* Direct3D 8 の画素を測るゲスト (guest/d3d8scene.c など) が共に使う装置・描く先・乱数・書き出し。
 *
 * SCENE_DUMP を定義して作ると、picture が全ての画素も書く (違う場面の調べ物に使う)。 */
#ifndef SAKE_GUEST_D3D8DEV_H
#define SAKE_GUEST_D3D8DEV_H

#include "out.h"
#include "d3d8.h"

/* clang が浮動小数点を使う翻訳単位に付ける印。 */
int _fltused = 0;

#define ONE 0x3F800000u
#define SIDE 24u
#define COUNT(list) (sizeof(list) / sizeof((list)[0]))

static void *dev;
static void *target;
static DWORD seed = 0x2545F491u;

static inline DWORD call0(DWORD slot) {
    return SLOT(CALL0, dev, slot)(dev);
}

static inline DWORD call1(DWORD slot, DWORD a) {
    if (slot == DEVICE8_SET_VIEWPORT) d3d_words(" V", 0, (DWORD*)a, 6); else d3d_words(" c1", slot, &a, 1);
    return SLOT(CALL1, dev, slot)(dev, a);
}

static inline DWORD call2(DWORD slot, DWORD a, DWORD b) {
    DWORD t[2] = {a, b};
    if (slot == DEVICE8_SET_TRANSFORM) d3d_words(" T", a, (DWORD*)b, 16); else d3d_words(" c2", slot, t, 2);
    return SLOT(CALL2, dev, slot)(dev, a, b);
}

static inline DWORD call3(DWORD slot, DWORD a, DWORD b, DWORD c) {
    DWORD t[3] = {a, b, c};
    d3d_words(" c3", slot, t, 3);
    return SLOT(CALL3, dev, slot)(dev, a, b, c);
}

static inline DWORD word(void) {
    seed ^= seed << 13;
    seed ^= seed >> 17;
    seed ^= seed << 5;
    return seed;
}

static inline DWORD below(DWORD count) {
    return (word() >> 8) % count;
}

/* `odds` 回に一回だけ真。 */
static inline int rare(DWORD odds) {
    return below(odds) == 0;
}

/* -8 から 8 の、1/64 の刻みの値。 */
static inline float real(float scale) {
    return ((float)(int)below(1025) - 512.0f) * scale / 512.0f;
}

static inline DWORD bits(float value) {
    union {
        float value;
        DWORD bits;
    } both;
    both.value = value;
    return both.bits;
}

static inline void render(DWORD state, DWORD value) {
    call2(DEVICE8_SET_RENDER_STATE, state, value);
}

static inline void stage(DWORD index, DWORD state, DWORD value) {
    call3(DEVICE8_SET_TEXTURE_STAGE_STATE, index, state, value);
}

/* 描く先の語ごとの FNV-1a と、0 でない語の数。 */
static inline void picture(const char *name, DWORD number, DWORD hr) {
    DWORD locked[2] = {0, 0};
    DWORD form[8];
    DWORD got[3];
    DWORD hash = 0x811C9DC5u;
    DWORD y, x, bytes;
    DWORD lit = 0;
    SLOT(CALL1, target, SURFACE8_GET_DESC)(target, (DWORD)form);
    bytes = form[0] == 21 || form[0] == 22 ? 4 : 2;
    if (SLOT(CALL3, target, SURFACE8_LOCK_RECT)(target, (DWORD)locked, 0, 0x10) != 0) {
        line("unread", number);
        return;
    }
    for (y = 0; y < SIDE; y++) {
        const DWORD *row = (const DWORD *)(locked[1] + y * locked[0]);
#ifdef SCENE_DUMP
        d3d_words(" row", y, row, SIDE * bytes / 4);
#endif
        for (x = 0; x < SIDE * bytes / 4; x++) {
            hash = (hash ^ row[x]) * 0x01000193u;
            lit += row[x] != 0;
        }
    }
    SLOT(CALL0, target, SURFACE8_UNLOCK_RECT)(target);
    got[0] = number;
    got[1] = lit;
    got[2] = hash;
    d3d_words(name, hr, got, 3);
}

/* 一辺 SIDE の、CPU が読める描く先を作って据える。深度の面は `depth` (0 なら無し)。 */
static inline DWORD aim(DWORD format, void *depth) {
    line(" AIM", format);
    DWORD hr = SLOT(CALL6, dev, DEVICE8_CREATE_RENDER_TARGET)(dev, SIDE, SIDE, format, 0, 1, (DWORD)&target);
    return hr | call2(DEVICE8_SET_RENDER_TARGET, (DWORD)target, (DWORD)depth);
}

static inline DWORD clear(DWORD flags, DWORD color, DWORD z, DWORD stencil) {
    { DWORD t[3] = {color, z, stencil}; d3d_words(" CL", flags, t, 3); }
    return SLOT(CALL6, dev, DEVICE8_CLEAR)(dev, 0, 0, flags, color, z, stencil);
}

static int no_draw;
static inline DWORD draw_up(DWORD kind, DWORD count, const void *list, DWORD words) {
    DWORD n = kind == 1 ? count : kind == 2 ? 2 * count : kind == 3 ? count + 1 : kind == 4 ? 3 * count : count + 2;
    d3d_words(" L", kind, list, n * words);
    line(" count", count);
    if (no_draw) return 0;
    return SLOT(CALL4, dev, DEVICE8_DRAW_PRIMITIVE_UP)(dev, kind, count, (DWORD)list, 4 * words);
}

/* 窓と、旗 0x20 の装置を作る。 */
static inline void start(const char *name) {
    HINSTANCE instance = GetModuleHandleA(NULL);
    WNDCLASSA wc = {0, DefWindowProcA, 0, 0, NULL, NULL, NULL, NULL, NULL, name};
    DWORD words[PRESENT8_WORDS];
    void *d3d;
    HWND window;
    wc.instance = instance;
    RegisterClassA(&wc);
    window = CreateWindowExA(0, name, name, 0x00CA0000u, 26, 26, 336, 279, NULL, NULL, instance, NULL);
    d3d = Direct3DCreate8(220);
    if (d3d == NULL) {
        ExitProcess(1);
    }
    d3d_fill(words, PRESENT8_WORDS, 0);
    words[0] = 320;
    words[1] = 240;
    words[2] = D3DFMT_X8R8G8B8;
    words[3] = 1;
    words[5] = 1;
    words[6] = (DWORD)window;
    words[7] = 1;
    if (SLOT(CALL6, d3d, D3D8_CREATE_DEVICE)(d3d, 0, 1, (DWORD)window, 0x20, (DWORD)words, (DWORD)&dev) != 0) {
        ExitProcess(3);
    }
}

#endif


#define DRAWS 3u
#define SCENES 240u
#define BEYOND 60u
#define TEXTURES 16u
#define MOST 6u

static void *textures[TEXTURES];

static const DWORD target_formats[] = {21, 22, 23, 24, 25, 26, 21, 22};
static const DWORD texture_formats[TEXTURES] = {21, 22, 23, 25, 26, 28, 41, 50, 51, 60, 63, 34, 0x31545844, 0x33545844, 0x35545844, 24};

static void make_textures(void) {
    static DWORD palette[256];
    DWORD i;
    for (i = 0; i < 256; i++) {
        palette[i] = word();
    }
    d3d_words(" PAL", 0, palette, 256);
    line("palette", call2(DEVICE8_SET_PALETTE_ENTRIES, 3, (DWORD)palette));
    line("palette.current", call1(DEVICE8_SET_CURRENT_TEXTURE_PALETTE, 3));
    for (i = 0; i < TEXTURES; i++) {
        DWORD w = 4u << below(3);
        DWORD h = 4u << below(3);
        DWORD form[8];
        DWORD locked[2] = {0, 0};
        DWORD rows, y, x;
        DWORD hr = SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, w, h, 1, 0, texture_formats[i], 1, (DWORD)&textures[i]);
        d3d_words("texture", hr, &texture_formats[i], 1);
        SLOT(CALL2, textures[i], TEXTURE8_GET_LEVEL_DESC)(textures[i], 0, (DWORD)form);
        SLOT(CALL4, textures[i], TEXTURE8_LOCK_RECT)(textures[i], 0, (DWORD)locked, 0, 0);
        rows = texture_formats[i] > 0xFFFF ? h / 4 : h;
        for (y = 0; y < rows; y++) {
            for (x = 0; x < form[4] / rows; x++) {
                ((BYTE *)(locked[1] + y * locked[0]))[x] = (BYTE)(word() >> 11);
            }
        }
        { DWORD t[4] = {w, h, texture_formats[i], locked[0]}; d3d_words(" TX", i, t, 4); d3d_words(" TB", i, (DWORD*)locked[1], rows * locked[0] / 4); }
        SLOT(CALL1, textures[i], TEXTURE8_UNLOCK_RECT)(textures[i], 0);
    }
}

/* 頂点の形: 位置 (変換済みか)、点の大きさ、色、鏡面の色、座標の組の数。 */
typedef struct {
    DWORD fvf;
    DWORD words;
} VERTEX;

static const VERTEX placed[] = {{0x44, 5}, {0x144, 7}, {0x1C4, 8}, {0x2C4, 10}, {0x244, 9}, {0x104, 6}, {0x2E4, 11}};
static const VERTEX open[] = {{0x42, 4}, {0x142, 6}, {0x1C2, 7}, {0x2C2, 9}, {0x152, 9}};

/* `count` 個の頂点を作り、`into` に続けて書く。`is_flat` なら変換済みの頂点に遠近を付けない。 */
static void vertices(DWORD *into, const VERTEX *form, DWORD count, int is_flat) {
    DWORD i;
    DWORD fvf = form->fvf;
    for (i = 0; i < count; i++) {
        DWORD sets = fvf >> 8;
        if ((fvf & 0xE) == 4) {
            *into++ = bits(real(16) + 12);
            *into++ = bits(real(16) + 12);
            *into++ = bits(real(0.5f) + 0.5f);
            *into++ = bits(is_flat || rare(2) ? 1.0f : real(0.75f) + 1.0f);
        } else {
            *into++ = bits(real(1.5f));
            *into++ = bits(real(1.5f));
            *into++ = bits(real(0.75f) + 0.5f);
        }
        if ((fvf & 0x10) != 0) {
            *into++ = bits(real(1));
            *into++ = bits(real(1));
            *into++ = bits(real(1));
        }
        if ((fvf & 0x20) != 0) {
            *into++ = bits(real(4) + 5);
        }
        if ((fvf & 0x40) != 0) {
            *into++ = word();
        }
        if ((fvf & 0x80) != 0) {
            *into++ = word();
        }
        while (sets-- != 0) {
            *into++ = bits(real(2));
            *into++ = bits(real(2));
        }
    }
}

typedef struct {
    DWORD state;
    DWORD usual;
    DWORD least;
    DWORD count;
} CHOICE;

/* 半分の場面では `usual`、他では `least` から `count` 個のどれか。 */
static const CHOICE choices[] = {
    {7, 1, 0, 2}, {9, 2, 1, 2}, {14, 1, 0, 2}, {15, 0, 1, 1}, {19, 2, 1, 13}, {20, 1, 1, 11}, {22, 1, 1, 3}, {23, 4, 1, 8}, {25, 8, 1, 8},
    {27, 0, 1, 1}, {29, 0, 1, 1}, {35, 0, 0, 4}, {52, 0, 1, 1}, {53, 1, 1, 8}, {54, 1, 1, 8}, {55, 1, 1, 8}, {56, 8, 1, 8}, {168, 15, 0, 16}, {171, 1, 1, 5},
};

/* どの状態も `usual` にする。 */
static void usual_states(void) {
    DWORD i;
    for (i = 0; i < COUNT(choices); i++) {
        render(choices[i].state, choices[i].usual);
    }
    render(28, 0);
}

static void render_states(int is_open) {
    DWORD i;
    for (i = 0; i < COUNT(choices); i++) {
        const CHOICE *choice = &choices[i];
        render(choice->state, rare(2) ? choice->least + below(choice->count) : choice->usual);
    }
    render(24, below(256));
    render(28, !is_open && rare(3));
    render(34, word());
    render(36, bits(real(0.5f)));
    render(37, bits(real(0.5f) + 0.75f));
    render(38, bits(real(1) + 1.25f));
    render(57, below(256));
    render(58, rare(3) ? below(256) : 0xFFFFFFFFu);
    render(59, rare(3) ? below(256) : 0xFFFFFFFFu);
    render(60, word());
    render(137, 0);
    render(142, below(2));
    render(143, below(2));
    render(154, bits(real(4) + 5));
    render(157, is_open && rare(2));
    render(158, bits(real(0.5f) + 0.75f));
    render(159, bits(real(0.25f) + 0.25f));
    render(160, bits(real(0.25f) + 0.25f));
}

static DWORD argument(void) {
    return below(5) | (rare(4) ? 0x10 : 0) | (rare(4) ? 0x20 : 0);
}

/* 色かアルファの演算。`first` は演算の状態の番号。 */
static void combine(DWORD index, DWORD first, DWORD extra) {
    static const DWORD operations[] = {2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 24, 25, 26, 4, 4, 2};
    DWORD operation = operations[below(COUNT(operations))];
    stage(index, first, first == 4 && operation >= 18 && operation <= 21 ? 4 : operation);
    stage(index, first + 1, argument());
    stage(index, first + 2, argument());
    stage(index, extra, argument());
}

static void texture_stages(const VERTEX *form, int is_open) {
    DWORD used = 1 + below(3);
    DWORD i, k;
    for (i = 0; i < used; i++) {
        DWORD kind = 0;
        combine(i, 1, 26);
        combine(i, 4, 27);
        if (is_open && rare(3)) {
            kind = (1 + below(3)) << 16;
        }
        stage(i, 11, kind | below(2));
        stage(i, 13, 1 + below(5));
        stage(i, 14, 1 + below(5));
        stage(i, 15, word());
        stage(i, 16, 1 + below(3));
        stage(i, 17, 1 + below(3));
        stage(i, 21, 1 + below(4));
        stage(i, 24, rare(4) ? 2 : 0);
        for (k = 7; k <= 10; k++) {
            stage(i, k, bits(real(0.5f)));
        }
        stage(i, 22, bits(real(0.5f) + 0.5f));
        stage(i, 23, bits(real(0.25f)));
        call2(DEVICE8_SET_TEXTURE, i, rare(6) || form->fvf < 0x100 ? 0 : (DWORD)textures[below(TEXTURES)]);
    }
    stage(used, 1, 1);
    stage(used, 4, 1);
}

static void matrices(void) {
    static const DWORD states[] = {2, 3, 16, 17, 18, 256};
    DWORD i, k;
    for (i = 0; i < COUNT(states); i++) {
        DWORD matrix[16];
        for (k = 0; k < 16; k++) {
            matrix[k] = bits((k % 5 == 0 ? 1.0f : 0.0f) + real(0.25f));
        }
        if (states[i] < 16 || states[i] == 256) {
            /* 奥行は手前と奥の面の間に、w は正に留める。 */
            matrix[2] = bits(real(0.015625f));
            matrix[6] = bits(real(0.015625f));
            matrix[10] = bits(0.25f);
            matrix[14] = bits(0.125f);
            matrix[3] = bits(real(0.0625f));
            matrix[7] = bits(real(0.0625f));
            matrix[11] = bits(real(states[i] == 3 ? 0.5f : 0.0625f));
            matrix[15] = ONE;
        }
        call2(DEVICE8_SET_TRANSFORM, states[i], (DWORD)matrix);
    }
}

static void viewport(void) {
    DWORD part[6] = {0, 0, SIDE, SIDE, 0, ONE};
    if (rare(3)) {
        part[0] = below(12);
        part[1] = below(12);
        part[2] = 1 + below(SIDE - part[0]);
        part[3] = 1 + below(SIDE - part[1]);
        part[4] = bits(real(0.25f) + 0.25f);
        part[5] = bits(real(0.125f) + 0.875f);
    }
    call1(DEVICE8_SET_VIEWPORT, (DWORD)part);
}

/* 一回の描画: 三角形を多く、時々点と線を描く。 */
static DWORD draw(void) {
    static DWORD list[MOST * 11];
    static const DWORD kinds[] = {4, 5, 6, 4, 5, 6, 1, 2, 3};
    static const DWORD most[] = {2, 4, 4, 2, 4, 4, 6, 3, 5};
    static const WORD order[MOST] = {5, 3, 1, 0, 2, 4};
    DWORD pick = below(COUNT(kinds));
    int is_line = kinds[pick] == 2 || kinds[pick] == 3;
    int is_open = !is_line && rare(3);
    const VERTEX *form = is_open ? &open[below(COUNT(open))] : &placed[below(COUNT(placed))];
    DWORD count = 1 + below(most[pick]);
    vertices(list, form, MOST, is_line);
    render_states(is_open);
    texture_stages(form, is_open);
    viewport();
    if (is_open) {
        matrices();
    }
    call1(DEVICE8_SET_VERTEX_SHADER, form->fvf);
    d3d_words(" L", kinds[pick], list, MOST * form->words);
    line(" count", count);
    if (rare(2)) {
        line(" indexed", 1);
        return SLOT(CALL8, dev, DEVICE8_DRAW_INDEXED_PRIMITIVE_UP)(dev, kinds[pick], 0, MOST, count, (DWORD)order, 101, (DWORD)list, 4 * form->words);
    }
    return draw_up(kinds[pick], count, list, form->words);
}

static void scenes(void) {
    void *depth = NULL;
    DWORD i, k;
    line("depth", SLOT(CALL5, dev, DEVICE8_CREATE_DEPTH_STENCIL_SURFACE)(dev, SIDE, SIDE, 75, 0, (DWORD)&depth));
    for (i = 0; i < SCENES; i++) {
        DWORD hr = aim(target_formats[below(COUNT(target_formats))], depth);
        hr |= clear(7, word(), bits(real(0.5f) + 0.5f), below(256));
        call0(DEVICE8_BEGIN_SCENE);
        for (k = 0; k < DRAWS; k++) {
            hr |= draw();
#ifdef SCENE_DUMP
            picture(" draw", k, hr);
#endif
        }
        call0(DEVICE8_END_SCENE);
        picture("scene", i, hr);
        SLOT(CALL0, target, SURFACE8_RELEASE)(target);
    }
    SLOT(CALL0, depth, SURFACE8_RELEASE)(depth);
}

/* 画素を変えないはずの描画の状態を一つずつ変えた、同じ場面。 */
static void quiet(void) {
    static const DWORD states[][3] = {
        {16, 0, 1}, {26, 1, 0}, {40, 1, 0}, {48, 1, 0}, {136, 0, 1}, {139, 0xFF804020u, 0}, {140, 1, 0}, {141, 0, 1}, {145, 0, 1}, {146, 0, 2},
        {147, 1, 0}, {148, 1, 0}, {153, 1, 0}, {156, 1, 0}, {161, 0, 1}, {162, 0, 0xFFFFFFFFu}, {163, 1, 0}, {164, ONE + 0x800000u, ONE}, {165, 1, 0}, {167, 1, 0}, {170, 1, 0}, {172, 1, 3}, {173, 2, 1},
    };
    static const DWORD forms[] = {21, 23};
    DWORD f, i, k, v;
    for (f = 0; f < COUNT(forms); f++) {
        aim(forms[f], NULL);
        for (i = 0; i <= COUNT(states); i++) {
            static const DWORD kinds[] = {4, 3, 1};
            DWORD number = i == COUNT(states) ? 0 : states[i][0];
            DWORD hr = 0;
            if (number != 0) {
                render(number, states[i][1]);
            }
            seed = 0x9E3779B9u;
            clear(1, 0xFF102030u, ONE, 0);
            call0(DEVICE8_BEGIN_SCENE);
            for (k = 0; k < COUNT(kinds); k++) {
                DWORD list[MOST * 11];
                vertices(list, &placed[1], MOST, 1);
                call2(DEVICE8_SET_TEXTURE, 0, (DWORD)textures[0]);
                call1(DEVICE8_SET_VERTEX_SHADER, placed[1].fvf);
                render(154, bits(6));
                render(22, 1);
                hr |= draw_up(kinds[k], 2, list, placed[1].words);
                if (kinds[k] == 3) {
                    continue;
                }
                vertices(list, &open[1], MOST, 1);
                for (v = 0; v < MOST; v++) {
                    list[v * open[1].words + 2] = bits(0.5f);
                }
                render(137, 0);
                call1(DEVICE8_SET_VERTEX_SHADER, open[1].fvf);
                hr |= draw_up(kinds[k], 2, list, open[1].words);
            }
            call0(DEVICE8_END_SCENE);
            picture("quiet", number, hr);
            if (number != 0) {
                render(number, states[i][2]);
            }
        }
        SLOT(CALL0, target, SURFACE8_RELEASE)(target);
    }
}

/* 手前と奥の面をまたぐ三角形と、遠近のある線。状態は初めのまま、一枚ずつ。 */
static void beyond(void) {
    static const DWORD kinds[] = {4, 2, 4, 2, 2};
    DWORD i, k;
    call2(DEVICE8_SET_TEXTURE, 0, 0);
    for (i = 0; i < BEYOND; i++) {
        DWORD list[3 * 5];
        DWORD kind = kinds[i % COUNT(kinds)];
        int is_open = i % COUNT(kinds) != 4;
        const VERTEX *form = is_open ? &open[0] : &placed[0];
        DWORD hr = aim(21, NULL);
        clear(1, 0, ONE, 0);
        for (k = 0; k < 4; k++) {
            stage(k, 1, k == 0 ? 2 : 1);
            stage(k, 4, k == 0 ? 2 : 1);
            stage(k, 2, 0);
            stage(k, 5, 0);
        }
        usual_states();
        for (k = 2; k <= 256; k = k == 2 ? 3 : k == 3 ? 256 : 257) {
            DWORD matrix[16];
            DWORD at;
            for (at = 0; at < 16; at++) {
                matrix[at] = at % 5 == 0 ? ONE : 0;
            }
            if (k == 3 && i % 3 != 0) {
                matrix[11] = bits(real(0.5f));
            }
            call2(DEVICE8_SET_TRANSFORM, k, (DWORD)matrix);
        }
        vertices(list, form, 3, 0);
        for (k = 0; is_open && k < 3; k++) {
            list[k * form->words + 2] = bits(real(1) + 0.5f);
        }
        call1(DEVICE8_SET_VERTEX_SHADER, form->fvf);
        call0(DEVICE8_BEGIN_SCENE);
        hr |= draw_up(kind, 1, list, form->words);
        call0(DEVICE8_END_SCENE);
        picture("beyond", i, hr);
        SLOT(CALL0, target, SURFACE8_RELEASE)(target);
    }
}

/* 形式ごとの、置き場所と使い道の組で平らなテクスチャを作る答え (0 なら作れた) と、Lock の行の幅。 */
static void pools(void) {
    static const DWORD formats[] = {
        20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 40, 41, 50, 51, 52, 60, 61, 62, 63, 64, 65, 67, 70, 71, 75, 77, 79, 80,
        81, 82, 83, 110, 111, 112, 113, 114, 115, 116, 0x31545844, 0x32545844, 0x33545844, 0x34545844, 0x35545844, 0x59565955, 0x32595559,
    };
    static const DWORD places[][2] = {{0, 0}, {0, 1}, {0, 2}, {0, 3}, {1, 0}, {0x200, 0}, {0x200, 2}};
    DWORD i, k;
    for (i = 0; i < COUNT(formats); i++) {
        DWORD got[COUNT(places) + 1];
        got[COUNT(places)] = 0;
        for (k = 0; k < COUNT(places); k++) {
            void *made = NULL;
            got[k] = SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 8, 8, 1, places[k][0], formats[i], places[k][1], (DWORD)&made);
            if (made != NULL) {
                if (k == 3) {
                    DWORD locked[2] = {0, 0};
                    SLOT(CALL4, made, TEXTURE8_LOCK_RECT)(made, 0, (DWORD)locked, 0, 0);
                    SLOT(CALL1, made, TEXTURE8_UNLOCK_RECT)(made, 0);
                    got[COUNT(places)] = locked[0];
                }
                SLOT(CALL0, made, TEXTURE8_RELEASE)(made);
            }
        }
        d3d_words("pool", formats[i], got, COUNT(got));
    }
}


/* 一つの規則だけを効かせた描画。 */
static void plain(void) {
    usual_states();
    render(22, 1);
    render(137, 0);
    render(24, 0);
    render(60, word());
    render(142, 1);
    render(143, 0);
    render(154, bits(real(4) + 5));
    render(157, 0);
}

static void still(DWORD index, DWORD flip) {
    DWORD k;
    stage(index, 11, 0);
    stage(index, 24, 0);
    stage(index, 13, 1 + below(5));
    stage(index, 14, 1 + below(5));
    stage(index, 15, word());
    stage(index, 16, 1 + below(flip));
    stage(index, 17, 1 + below(flip));
    stage(index, 21, 1 + below(4));
    for (k = 7; k <= 10; k++) {
        stage(index, k, bits(real(0.5f)));
    }
}

static void end_stage(DWORD index) {
    stage(index, 1, 1);
    stage(index, 4, 1);
}

static DWORD list2[MOST * 11];

static DWORD shape(const VERTEX *form, int is_line, int is_flat) {
    static const DWORD kinds[] = {4, 5, 6};
    static const DWORD most[] = {2, 4, 4};
    DWORD pick = below(3);
    vertices(list2, form, MOST, is_flat);
    call1(DEVICE8_SET_VERTEX_SHADER, form->fvf);
    if (is_line) {
        return rare(2) ? draw_up(2, 3, list2, form->words) : draw_up(3, 5, list2, form->words);
    }
    if (rare(12)) {
        return draw_up(1, 6, list2, form->words);
    }
    return draw_up(kinds[pick], most[pick], list2, form->words);
}

/* 全ての画素が同じ値になる四角。 */
static DWORD even(const VERTEX *form) {
    DWORD i, k;
    vertices(list2, form, MOST, 1);
    for (i = 0; i < 4; i++) {
        DWORD *at = list2 + i * form->words;
        for (k = 4; k < form->words; k++) {
            at[k] = list2[k];
        }
        at[0] = bits((i & 1) != 0 ? 30.0f : -1.0f);
        at[1] = bits((i & 2) != 0 ? 30.0f : -1.0f);
        at[2] = bits(0.5f);
        at[3] = ONE;
    }
    call1(DEVICE8_SET_VERTEX_SHADER, form->fvf);
    return draw_up(5, 2, list2, form->words);
}

static DWORD fetch(DWORD i) {
    int is_open = rare(3);
    const VERTEX *form = is_open ? &open[1 + below(3)] : &placed[1 + below(4)];
    plain();
    if (is_open) {
        matrices();
    }
    still(0, 3);
    stage(0, 24, rare(4) ? 2 : rare(6) ? 0x102 : 0);
    if (is_open && rare(4)) {
        stage(0, 11, (1 + below(3)) << 16);
    }
    call2(DEVICE8_SET_TEXTURE, 0, (DWORD)textures[i % TEXTURES]);
    stage(0, 1, 2);
    stage(0, 2, 2);
    stage(0, 4, 2);
    stage(0, 5, 2);
    end_stage(1);
    return shape(form, !is_open && rare(5), rare(2));
}

static DWORD share(DWORD i) {
    static const DWORD operations[] = {13, 15, 13, 15, 18, 19, 20, 21, 4, 26};
    plain();
    still(0, 3);
    call2(DEVICE8_SET_TEXTURE, 0, (DWORD)textures[i % TEXTURES]);
    stage(0, 1, operations[below(COUNT(operations))]);
    stage(0, 2, argument());
    stage(0, 3, argument());
    stage(0, 26, argument());
    stage(0, 4, operations[below(4)]);
    stage(0, 5, argument());
    stage(0, 6, argument());
    end_stage(1);
    return shape(&placed[1 + below(4)], rare(4), 1);
}

static DWORD combined(DWORD i) {
    static const VERTEX forms[] = {{0x144, 7}, {0x1C4, 8}, {0x2C4, 10}, {0x244, 9}, {0x44, 5}};
    const VERTEX *form = &forms[below(COUNT(forms))];
    DWORD used = 1 + below(i % 4 == 0 ? 1 : 3);
    DWORD k;
    plain();
    for (k = 0; k < used; k++) {
        combine(k, 1, 26);
        combine(k, 4, 27);
        still(k, 1);
        call2(DEVICE8_SET_TEXTURE, k, rare(4) || form->fvf < 0x100 ? 0 : (DWORD)textures[below(TEXTURES)]);
    }
    end_stage(used);
    render(29, rare(3));
    return even(form);
}

static DWORD mixed(DWORD i) {
    const VERTEX *form = &placed[2];
    plain();
    call2(DEVICE8_SET_TEXTURE, 0, 0);
    stage(0, 1, 2);
    stage(0, 2, i % 3 == 0 ? 4 : 0);
    stage(0, 4, 2);
    stage(0, 5, i % 5 == 0 ? 4 : 0);
    end_stage(1);
    render(27, 1);
    render(19, 1 + below(13));
    render(20, 1 + below(11));
    render(171, rare(2) ? 1 : 1 + below(5));
    render(29, rare(4));
    render(9, 1 + below(2));
    if (rare(4)) {
        render(15, 1);
        render(24, 100 + below(56));
        render(25, 1 + below(8));
    }
    return shape(form, rare(5), rare(2));
}

static DWORD foggy(DWORD i) {
    int is_open = i % 3 == 0;
    const VERTEX *form = is_open ? &open[2] : &placed[2];
    plain();
    matrices();
    call2(DEVICE8_SET_TEXTURE, 0, 0);
    stage(0, 1, 2);
    stage(0, 2, 0);
    stage(0, 4, 2);
    stage(0, 5, 0);
    end_stage(1);
    render(28, !is_open);
    render(35, below(4));
    render(34, word());
    render(36, bits(real(0.5f)));
    render(37, bits(real(0.5f) + 0.75f));
    render(38, bits(real(1) + 1.25f));
    render(9, 1 + below(2));
    render(29, rare(2));
    return shape(form, rare(5) && !is_open, rare(2));
}

/* 切り詰めの表: 段 0 の色とアルファの演算の全ての組を、溢れた値がそのまま次の段の掛け算に見える形で描く。 */
static DWORD clamped(DWORD i) {
    static const DWORD operations[] = {2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 14, 16, 24, 25, 26};
    plain();
    call2(DEVICE8_SET_TEXTURE, 0, (DWORD)textures[i % 3]);
    stage(0, 1, operations[i % 16]);
    stage(0, 4, operations[i / 16 % 16]);
    still(0, 1);
    stage(0, 2, argument() & 0x17);
    stage(0, 3, argument() & 0x17);
    stage(0, 26, argument() & 0x17);
    stage(0, 5, argument() & 0x17);
    stage(0, 6, argument() & 0x17);
    stage(0, 27, argument() & 0x17);
    stage(1, 1, 4);
    stage(1, 2, 1 | (rare(3) ? 0x20 : 0));
    stage(1, 3, 3);
    stage(1, 4, 4);
    stage(1, 5, 1);
    stage(1, 6, 3);
    still(1, 1);
    call2(DEVICE8_SET_TEXTURE, 1, 0);
    end_stage(2);
    return even(&placed[2]);
}

/* 直線の霧の始まりと終わりの順。 */
static DWORD reversed(DWORD i) {
    DWORD hr = foggy(3 * i + 1);
    static const float ends[][2] = {{0.5f, 0.5f}, {0.75f, 0.25f}, {0.25f, 0.75f}, {0, 0}, {1, 0}, {0.5f, 0.25f}};
    render(28, 1);
    render(35, 3);
    render(36, bits(ends[i % 6][0]));
    render(37, bits(ends[i % 6][1]));
    return hr | shape(&placed[2], 0, rare(2));
}

/* 頂点を分け合う番号の描画。 */
static DWORD shared(DWORD i) {
    static const VERTEX forms[] = {{0x44, 5}, {0x1C4, 8}, {0x142, 6}, {0x42, 4}};
    const VERTEX *form = &forms[below(4)];
    static WORD order[12];
    static const DWORD kinds[] = {4, 4, 5, 6};
    static const DWORD most[] = {4, 4, 6, 6};
    DWORD kind = below(4);
    DWORD wide[12];
    DWORD k;
    plain();
    matrices();
    call2(DEVICE8_SET_TEXTURE, 0, 0);
    stage(0, 1, 2);
    stage(0, 2, 0);
    stage(0, 4, 2);
    stage(0, 5, 0);
    end_stage(1);
    render(22, 1 + below(3));
    render(9, 1 + (i % 4 != 0));
    vertices(list2, form, MOST, rare(2));
    for (k = 0; k < 12; k++) {
        do {
            order[k] = (WORD)below(MOST);
        } while ((k > 0 && order[k] == order[k - 1]) || (k > 1 && order[k] == order[k - 2]));
        wide[k] = order[k];
    }
    call1(DEVICE8_SET_VERTEX_SHADER, form->fvf);
    d3d_words(" L", kinds[kind], list2, MOST * form->words);
    d3d_words(" IX", 0, wide, 12);
    line(" count", most[kind]);
    return SLOT(CALL8, dev, DEVICE8_DRAW_INDEXED_PRIMITIVE_UP)(dev, kinds[kind], 0, MOST, most[kind], (DWORD)order, 101, (DWORD)list2, 4 * form->words);
}

/* 前の段の溢れた値を、補数か、色の演算 12・15・17 から 21 の後で読む。 */
static DWORD spilled(DWORD i) {
    static const DWORD usual[] = {2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 14, 16, 24, 25, 26};
    static const DWORD over[] = {6, 7, 8, 9, 10, 25};
    static const DWORD rest[] = {12, 15, 17, 18, 19, 20, 21};
    DWORD k = i / 2, wide = i & 1, first, second, read;
    plain();
    call2(DEVICE8_SET_TEXTURE, 0, (DWORD)textures[i % 3]);
    if (k < 96) {
        first = usual[k % 16];
        second = over[k / 16];
        read = 0x31;
    } else {
        k -= 96;
        first = rest[k % 7];
        second = usual[k / 7 % 16];
        read = wide ? 0x11 : 1;
    }
    stage(0, 1, first);
    stage(0, 4, second);
    still(0, 1);
    stage(0, 2, argument() & 0x17);
    stage(0, 3, argument() & 0x17);
    stage(0, 26, argument() & 0x17);
    stage(0, 5, argument() & 0x17);
    stage(0, 6, argument() & 0x17);
    stage(0, 27, argument() & 0x17);
    stage(1, 1, 4);
    stage(1, 2, read == 0x31 && wide ? 0x11 : read);
    stage(1, 3, 3);
    stage(1, 4, 4);
    stage(1, 5, read);
    stage(1, 6, 3);
    still(1, 1);
    call2(DEVICE8_SET_TEXTURE, 1, 0);
    end_stage(2);
    return even(&placed[2]);
}

typedef DWORD (*FAMILY)(DWORD);

void entry(void) {
    static const FAMILY families[] = {fetch, share, combined, mixed, foggy, clamped, reversed, shared, spilled};
    static const DWORD counts[] = {640, 256, 640, 240, 60, 512, 48, 400, 640};
    static const DWORD whole[6] = {0, 0, SIDE, SIDE, 0, ONE};
    DWORD f, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8scene");
    make_textures();
    d3d_words(" tex", 0, (DWORD*)textures, TEXTURES);
    for (f = 0; f < COUNT(families); f++) {
        for (i = 0; i < counts[f]; i++) {
            DWORD hr = aim(f == 3 ? target_formats[below(COUNT(target_formats))] : 21, NULL);
            call1(DEVICE8_SET_VIEWPORT, (DWORD)whole);
            hr |= clear(1, word(), ONE, 0);
            call0(DEVICE8_BEGIN_SCENE);
            hr |= families[f](i);
            call0(DEVICE8_END_SCENE);
            picture(" draw", f << 16 | i, hr);
            SLOT(CALL0, target, SURFACE8_RELEASE)(target);
        }
    }
    put("d3d8scene: end\r\n");
    ExitProcess(42);
}
