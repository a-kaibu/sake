/*
 * Direct3D 9 の 16 ビットと DXT のテクスチャの規則 (d3d9): 作れる大きさ、段の行の幅と並び、Lock の番地、画素の色の広げ方と
 * DXT の復号 (アルファを含む)、線形の標本、UpdateTexture と UpdateSurface。
 */
#include "d3d9guard.h"

#define DXT1 0x31545844u
#define DXT2 0x32545844u
#define DXT3 0x33545844u
#define DXT4 0x34545844u
#define DXT5 0x35545844u
#define SIDE 256u
#define POOLS 3u

static const DWORD FORMATS[] = {23, 24, 25, 26, 30, DXT1, DXT2, DXT3, DXT4, DXT5};
#define FORMAT_COUNT (sizeof(FORMATS) / sizeof(FORMATS[0]))
static const DWORD SIZES[][2] = {{16, 16}, {8, 4}, {4, 8}, {5, 3}, {6, 6}, {2, 2}, {1, 1}, {12, 20}};
#define SIZE_COUNT (sizeof(SIZES) / sizeof(SIZES[0]))

static void key(const char *name, DWORD a, DWORD b, DWORD c) {
    put(name);
    put(".");
    put_hex(a);
    put(".");
    put_hex(b);
    put(".");
    put_hex(c);
}

/* 段ごとの大きさ、行の幅、一番大きい段の先頭から段の先頭まで。Lock できなければ Lock の答えだけ。 */
static void levels_of(void *made) {
    DWORD count = SLOT(CALL0, made, TEXTURE9_GET_LEVEL_COUNT)(made);
    DWORD i, hr, first = 0;
    line(" levels", count);
    for (i = 0; i < count; i++) {
        DWORD desc[8];
        DWORD locked[2] = {0, 0};
        DWORD words[4];
        d3d_fill(desc, 8, 0);
        SLOT(CALL2, made, TEXTURE9_GET_LEVEL_DESC)(made, i, (DWORD)desc);
        hr = SLOT(CALL4, made, TEXTURE9_LOCK_RECT)(made, i, (DWORD)locked, 0, 0);
        words[0] = desc[6];
        words[1] = desc[7];
        words[2] = locked[0];
        if (i == 0) {
            first = locked[1];
        }
        words[3] = hr == 0 ? locked[1] - first : 0;
        d3d_words(" level", hr, words, 4);
        if (hr == 0) {
            SLOT(CALL1, made, TEXTURE9_UNLOCK_RECT)(made, i);
        }
    }
}

static void creation(void) {
    DWORD f, s, pool;
    for (f = 0; f < FORMAT_COUNT; f++) {
        for (s = 0; s < SIZE_COUNT; s++) {
            for (pool = 0; pool < POOLS; pool++) {
                void *made = NULL;
                DWORD hr = SLOT(CALL8, dev, DEVICE9_CREATE_TEXTURE)(dev, SIZES[s][0], SIZES[s][1], 0, 0, FORMATS[f], pool, (DWORD)&made, 0);
                key("texture", FORMATS[f], SIZES[s][0] * 0x10000u + SIZES[s][1], pool);
                line("", hr);
                if (hr == 0) {
                    if (pool != DEFAULT) {
                        levels_of(made);
                    } else {
                        line(" levels", SLOT(CALL0, made, TEXTURE9_GET_LEVEL_COUNT)(made));
                    }
                    SLOT(CALL0, made, TEXTURE9_RELEASE)(made);
                }
            }
        }
    }
}

/* Lock の矩形ごとの答えと、一番大きい段の先頭からの番地。 */
static void rects(void) {
    static const int RECTS[][4] = {{0, 0, 16, 16}, {4, 4, 8, 8}, {8, 4, 16, 16}, {1, 1, 3, 3}, {2, 0, 6, 4}, {4, 4, 6, 6}, {4, 4, 20, 20}, {15, 15, 16, 16}};
    DWORD f, r, pool;
    for (f = 0; f < FORMAT_COUNT; f++) {
        for (pool = MANAGED; pool <= SYSTEMMEM; pool++) {
            void *made = texture_of(16, 16, 0, FORMATS[f], pool);
            BYTE *base;
            DWORD pitch;
            base = lock_level(made, 0, &pitch);
            unlock_level(made);
            for (r = 0; r < sizeof(RECTS) / sizeof(RECTS[0]); r++) {
                DWORD locked[2] = {0, 0};
                DWORD words[2];
                DWORD hr = SLOT(CALL4, made, TEXTURE9_LOCK_RECT)(made, 0, (DWORD)locked, (DWORD)RECTS[r], 0);
                words[0] = locked[0];
                words[1] = hr == 0 ? locked[1] - (DWORD)base : 0;
                key("rect", FORMATS[f], r, pool);
                d3d_words("", hr, words, 2);
                if (hr == 0) {
                    unlock_level(made);
                }
                key("dirty", FORMATS[f], r, pool);
                line("", SLOT(CALL1, made, TEXTURE9_ADD_DIRTY_RECT)(made, (DWORD)RECTS[r]));
            }
            SLOT(CALL0, made, TEXTURE9_RELEASE)(made);
        }
    }
}

/* 立方体の面と段の番地と、面だけの面の作り。 */
static void other_shapes(void) {
    DWORD f, face, level;
    for (f = 0; f < FORMAT_COUNT; f++) {
        void *made = NULL;
        DWORD hr = SLOT(CALL7, dev, DEVICE9_CREATE_CUBE_TEXTURE)(dev, 8, 0, 0, FORMATS[f], MANAGED, (DWORD)&made, 0);
        DWORD first = 0;
        key("cube", FORMATS[f], 8, MANAGED);
        line("", hr);
        if (hr == 0) {
            for (face = 0; face < 6; face += 5) {
                for (level = 0; level < SLOT(CALL0, made, CUBETEXTURE9_GET_LEVEL_COUNT)(made); level++) {
                    DWORD locked[2] = {0, 0};
                    DWORD words[2];
                    hr = SLOT(CALL5, made, CUBETEXTURE9_LOCK_RECT)(made, face, level, (DWORD)locked, 0, 0);
                    if (face == 0 && level == 0) {
                        first = locked[1];
                    }
                    words[0] = locked[0];
                    words[1] = locked[1] - first;
                    d3d_words(" face", hr, words, 2);
                    SLOT(CALL2, made, CUBETEXTURE9_UNLOCK_RECT)(made, face, level);
                }
            }
            SLOT(CALL0, made, CUBETEXTURE9_RELEASE)(made);
        }
        for (level = 0; level < POOLS + 1; level++) {
            void *surface = NULL;
            DWORD locked[2] = {0, 0};
            hr = SLOT(CALL6, dev, DEVICE9_CREATE_OFFSCREEN_PLAIN_SURFACE)(dev, 8, 8, FORMATS[f], level, (DWORD)&surface, 0);
            key("plain", FORMATS[f], 8, level);
            line("", hr);
            if (hr == 0) {
                hr = SLOT(CALL3, surface, SURFACE9_LOCK_RECT)(surface, (DWORD)locked, 0, 0);
                line(" lock", hr);
                line(" pitch", locked[0]);
                if (hr == 0) {
                    SLOT(CALL0, surface, SURFACE9_UNLOCK_RECT)(surface);
                }
                SLOT(CALL0, surface, SURFACE9_RELEASE)(surface);
            }
        }
    }
}

/* 描く先。アルファも読むので A8R8G8B8。 */
static void *canvas;
static void *copied;

static void open_canvas(void) {
    DWORD hr = SLOT(CALL8, dev, DEVICE9_CREATE_RENDER_TARGET)(dev, SIDE, SIDE, D3DFMT_A8R8G8B8, 0, 0, 0, (DWORD)&canvas, 0);
    line("canvas", hr);
    line("copied", SLOT(CALL6, dev, DEVICE9_CREATE_OFFSCREEN_PLAIN_SURFACE)(dev, SIDE, SIDE, D3DFMT_A8R8G8B8, SYSTEMMEM, (DWORD)&copied, 0));
    SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)canvas);
    stage_state(0, 1, 2);
    stage_state(0, 2, 2);
    stage_state(0, 4, 2);
    stage_state(0, 5, 2);
    render_state(7, 0);
    render_state(137, 0);
    render_state(22, 1);
    sampler_state(1, 3);
    sampler_state(2, 3);
}

/* テクスチャ全体を `side` 四方に描いて読む。読み終えたら done。 */
static const BYTE *shown(void *texture, DWORD side, DWORD filter, DWORD *pitch) {
    float place[4];
    static const float whole[4] = {0, 0, 1, 1};
    DWORD locked[2] = {0, 0};
    place[0] = place[1] = -0.5f;
    place[2] = place[3] = (float)(int)side - 0.5f;
    sampler_state(5, filter);
    sampler_state(6, filter);
    SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 0, 0, 1, 0x11223344u, 0x3F800000u, 0);
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, (DWORD)texture);
    draw_quad(place, whole, 0xFFFFFFFFu);
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, 0);
    if (SLOT(CALL2, dev, DEVICE9_GET_RENDER_TARGET_DATA)(dev, (DWORD)canvas, (DWORD)copied) != 0 ||
        SLOT(CALL3, copied, SURFACE9_LOCK_RECT)(copied, (DWORD)locked, 0, 0x10) != 0) {
        line("read.failed", 1);
        ExitProcess(4);
    }
    *pitch = locked[0];
    return (const BYTE *)locked[1];
}

static void done(void) {
    SLOT(CALL0, copied, SURFACE9_UNLOCK_RECT)(copied);
}

/* 左上の `side` 四方の要約。 */
static DWORD digest(const BYTE *bits, DWORD pitch, DWORD side) {
    DWORD x, y, sum = 0x811C9DC5u;
    for (y = 0; y < side; y++) {
        for (x = 0; x < side; x++) {
            sum = (sum ^ word_at(bits, pitch, x, y)) * 0x01000193u;
        }
    }
    return sum;
}

/* `value` の `shift` から `bits` 桁。 */
static DWORD field(DWORD value, DWORD shift, DWORD bits) {
    return (value >> shift) & ((1u << bits) - 1u);
}

/* 16 ビットの全ての値を点の標本で等倍に描き、段ごとの広げた値と、その組み合わせに合わない画素の数を書く。 */
static void expand(DWORD format, const DWORD shift[4], const DWORD width[4]) {
    void *texture = texture_of(SIDE, SIDE, 0, format, MANAGED);
    DWORD pitch, x, y, c, i, off = 0;
    static DWORD table[4][64];
    BYTE *bits = lock_level(texture, 0, &pitch);
    const BYTE *got;
    for (y = 0; y < SIDE; y++) {
        for (x = 0; x < SIDE; x++) {
            *(WORD *)(bits + y * pitch + 2 * x) = (WORD)(y * SIDE + x);
        }
    }
    unlock_level(texture);
    got = shown(texture, SIDE, 1, &pitch);
    for (c = 0; c < 4; c++) {
        DWORD count = 1u << width[c];
        for (i = 0; i < count; i++) {
            DWORD value = i << shift[c];
            table[c][i] = (word_at(got, pitch, value % SIDE, value / SIDE) >> (8 * c)) & 0xFFu;
        }
        key("expand", format, c, width[c]);
        for (i = 0; i < count; i++) {
            put(i == 0 ? "=" : ",");
            put_hex(table[c][i]);
        }
        put("\r\n");
    }
    for (y = 0; y < SIDE; y++) {
        for (x = 0; x < SIDE; x++) {
            DWORD value = y * SIDE + x;
            DWORD expected = 0;
            for (c = 0; c < 4; c++) {
                expected |= table[c][field(value, shift[c], width[c])] << (8 * c);
            }
            off += word_at(got, pitch, x, y) != expected;
        }
    }
    key("expand.off", format, 0, 0);
    line("", off);
    key("expand.digest", format, 0, 0);
    line("", digest(got, pitch, SIDE));
    done();
    SLOT(CALL0, texture, TEXTURE9_RELEASE)(texture);
}

static void widening(void) {
    /* 青、緑、赤、アルファの順。 */
    static const DWORD R565[2][4] = {{0, 5, 11, 0}, {5, 6, 5, 0}};
    static const DWORD R555[2][4] = {{0, 5, 10, 15}, {5, 5, 5, 0}};
    static const DWORD A555[2][4] = {{0, 5, 10, 15}, {5, 5, 5, 1}};
    static const DWORD A444[2][4] = {{0, 4, 8, 12}, {4, 4, 4, 4}};
    static const DWORD X444[2][4] = {{0, 4, 8, 12}, {4, 4, 4, 0}};
    expand(23, R565[0], R565[1]);
    expand(24, R555[0], R555[1]);
    expand(25, A555[0], A555[1]);
    expand(26, A444[0], A444[1]);
    expand(30, X444[0], X444[1]);
}

/* 手で作った塊: 色の端の大小と添字の全て、アルファの端の大小と添字の全て。 */
static const DWORD COLOR_ENDS[] = {0x0000FFFFu, 0xFFFF0000u, 0x07E0F800u, 0xF800001Fu, 0x84108410u, 0x12349ABCu, 0x9ABC1234u, 0x0821FFDFu};
static const DWORD ALPHA_ENDS[] = {0x00FFu, 0xFF00u, 0x1080u, 0x8010u, 0x7777u, 0x01FEu, 0xC837u, 0x37C8u};
#define HAND 8u

static DWORD block_bytes(DWORD format) {
    return format == DXT1 ? 8 : 16;
}

/* `side` 四方の DXT の段を書く: 上の一列は手で作った塊、他は決まった乱数。 */
static void fill_blocks(DWORD format, BYTE *bits, DWORD pitch, DWORD side) {
    DWORD bx, by, i, size = block_bytes(format);
    for (by = 0; by < (side + 3) / 4; by++) {
        for (bx = 0; bx < (side + 3) / 4; bx++) {
            DWORD *words = (DWORD *)(bits + by * pitch + bx * size);
            for (i = 0; i < size / 4; i++) {
                words[i] = noise(bx * 4 + i, by);
            }
            if (by == 0 && bx < HAND) {
                words[size / 4 - 2] = COLOR_ENDS[bx];
                words[size / 4 - 1] = 0xE4E4E4E4u;
                if (format == DXT2 || format == DXT3) {
                    words[0] = 0x76543210u;
                    words[1] = 0xFEDCBA98u;
                } else if (size == 16) {
                    /* 添字 0 から 7 を二度。 */
                    words[0] = ALPHA_ENDS[bx] | 0xC6880000u;
                    words[1] = 0xFAC688FAu;
                }
            }
        }
    }
}

static void decoding(void) {
    DWORD f, b, i, pitch;
    for (f = 5; f < FORMAT_COUNT; f++) {
        DWORD format = FORMATS[f];
        void *texture = texture_of(64, 64, 0, format, MANAGED);
        BYTE *bits = lock_level(texture, 0, &pitch);
        const BYTE *got;
        fill_blocks(format, bits, pitch, 64);
        unlock_level(texture);
        got = shown(texture, 64, 1, &pitch);
        for (b = 0; b < HAND; b++) {
            DWORD words[16];
            for (i = 0; i < 16; i++) {
                words[i] = word_at(got, pitch, b * 4 + i % 4, i / 4);
            }
            key("decode", format, b, 0);
            d3d_words("", 0, words, 16);
        }
        key("decode.digest", format, 0, 0);
        line("", digest(got, pitch, 64));
        done();
        SLOT(CALL0, texture, TEXTURE9_RELEASE)(texture);
    }
}

/* 線形の標本: 4 四方を 13 四方へ、16 四方を 61 四方へ。 */
static void blending(void) {
    static const DWORD SIDES[][2] = {{4, 13}, {16, 61}};
    DWORD f, s, x, pitch;
    for (f = 0; f < FORMAT_COUNT; f++) {
        DWORD format = FORMATS[f];
        for (s = 0; s < 2; s++) {
            DWORD side = SIDES[s][0], wide = SIDES[s][1], words[13];
            void *texture = texture_of(side, side, 0, format, MANAGED);
            BYTE *bits = lock_level(texture, 0, &pitch);
            const BYTE *got;
            if (f >= 5) {
                fill_blocks(format, bits, pitch, side);
            } else {
                DWORD y;
                for (y = 0; y < side; y++) {
                    for (x = 0; x < side; x++) {
                        *(WORD *)(bits + y * pitch + 2 * x) = (WORD)noise(x, y);
                    }
                }
            }
            unlock_level(texture);
            got = shown(texture, wide, 2, &pitch);
            for (x = 0; x < 13; x++) {
                words[x] = word_at(got, pitch, x, wide / 2);
            }
            key("linear", format, side, wide);
            d3d_words("", 0, words, 13);
            key("linear.digest", format, side, wide);
            line("", digest(got, pitch, wide));
            done();
            SLOT(CALL0, texture, TEXTURE9_RELEASE)(texture);
        }
    }
}

/* SYSTEMMEM から DEFAULT へ、汚れた矩形を写す。 */
static void updating(void) {
    static const RECT DIRT = {5, 5, 7, 7};
    DWORD f, i, pitch;
    for (f = 0; f < FORMAT_COUNT; f += 5) {
        DWORD format = FORMATS[f];
        void *from = texture_of(16, 16, 0, format, SYSTEMMEM);
        void *to = texture_of(16, 16, 0, format, DEFAULT);
        DWORD bytes = format == DXT1 ? 128 : 512;
        BYTE *bits = lock_level(from, 0, &pitch);
        const BYTE *got;
        DWORD words[16];
        for (i = 0; i < bytes; i++) {
            bits[i] = (BYTE)noise(i, 1);
        }
        unlock_level(from);
        line("update.first", SLOT(CALL2, dev, DEVICE9_UPDATE_TEXTURE)(dev, (DWORD)from, (DWORD)to));
        bits = lock_level(from, 0x8000, &pitch);
        for (i = 0; i < bytes; i++) {
            bits[i] = (BYTE)noise(i, 2);
        }
        unlock_level(from);
        SLOT(CALL1, from, TEXTURE9_ADD_DIRTY_RECT)(from, (DWORD)&DIRT);
        line("update.part", SLOT(CALL2, dev, DEVICE9_UPDATE_TEXTURE)(dev, (DWORD)from, (DWORD)to));
        got = shown(to, 16, 1, &pitch);
        for (i = 0; i < 16; i++) {
            words[i] = word_at(got, pitch, i, i);
        }
        key("update", format, 0, 0);
        d3d_words("", 0, words, 16);
        key("update.digest", format, 0, 0);
        line("", digest(got, pitch, 16));
        done();
        SLOT(CALL0, to, TEXTURE9_RELEASE)(to);
        SLOT(CALL0, from, TEXTURE9_RELEASE)(from);
    }
}

/* テクスチャの段の面どうしの UpdateSurface の答え。 */
static void surfaces(void) {
    static const RECT RECTS[] = {{0, 0, 8, 8}, {4, 4, 8, 8}, {1, 1, 5, 5}, {4, 4, 6, 6}, {12, 12, 16, 16}};
    static const POINT PLACES[] = {{0, 0}, {4, 4}, {2, 2}, {12, 12}};
    DWORD f, r, p;
    for (f = 0; f < FORMAT_COUNT; f += 5) {
        DWORD format = FORMATS[f];
        void *from = texture_of(16, 16, 0, format, SYSTEMMEM);
        void *to = texture_of(16, 16, 0, format, DEFAULT);
        void *source = NULL;
        void *target_level = NULL;
        SLOT(CALL2, from, TEXTURE9_GET_SURFACE_LEVEL)(from, 0, (DWORD)&source);
        SLOT(CALL2, to, TEXTURE9_GET_SURFACE_LEVEL)(to, 0, (DWORD)&target_level);
        for (r = 0; r < sizeof(RECTS) / sizeof(RECTS[0]); r++) {
            for (p = 0; p < sizeof(PLACES) / sizeof(PLACES[0]); p++) {
                key("surface", format, r, p);
                line("", SLOT(CALL4, dev, DEVICE9_UPDATE_SURFACE)(dev, (DWORD)source, (DWORD)&RECTS[r], (DWORD)target_level, (DWORD)&PLACES[p]));
            }
        }
        SLOT(CALL0, source, SURFACE9_RELEASE)(source);
        SLOT(CALL0, target_level, SURFACE9_RELEASE)(target_level);
        SLOT(CALL0, to, TEXTURE9_RELEASE)(to);
        SLOT(CALL0, from, TEXTURE9_RELEASE)(from);
    }
}

/* 端が 4 の倍数でない段 (12 × 20 の二段目は 6 × 10) の UpdateSurface。 */
static void uneven(void) {
    static const RECT RECTS[] = {{0, 0, 6, 10}, {4, 8, 6, 10}, {0, 0, 4, 4}, {0, 0, 6, 8}, {0, 0, 2, 2}, {4, 0, 6, 4}};
    DWORD f, r;
    for (f = 0; f < FORMAT_COUNT; f += 5) {
        DWORD format = FORMATS[f];
        void *from = NULL;
        void *to = NULL;
        void *source = NULL;
        void *into = NULL;
        POINT place = {0, 0};
        SLOT(CALL8, dev, DEVICE9_CREATE_TEXTURE)(dev, 12, 20, 0, 0, format, SYSTEMMEM, (DWORD)&from, 0);
        SLOT(CALL8, dev, DEVICE9_CREATE_TEXTURE)(dev, 12, 20, 0, 0, format, DEFAULT, (DWORD)&to, 0);
        SLOT(CALL2, from, TEXTURE9_GET_SURFACE_LEVEL)(from, 1, (DWORD)&source);
        SLOT(CALL2, to, TEXTURE9_GET_SURFACE_LEVEL)(to, 1, (DWORD)&into);
        key("uneven.null", format, 0, 0);
        line("", SLOT(CALL4, dev, DEVICE9_UPDATE_SURFACE)(dev, (DWORD)source, 0, (DWORD)into, 0));
        for (r = 0; r < sizeof(RECTS) / sizeof(RECTS[0]); r++) {
            key("uneven", format, r, 0);
            line("", SLOT(CALL4, dev, DEVICE9_UPDATE_SURFACE)(dev, (DWORD)source, (DWORD)&RECTS[r], (DWORD)into, (DWORD)&place));
        }
        SLOT(CALL0, source, SURFACE9_RELEASE)(source);
        SLOT(CALL0, into, SURFACE9_RELEASE)(into);
        SLOT(CALL0, to, TEXTURE9_RELEASE)(to);
        SLOT(CALL0, from, TEXTURE9_RELEASE)(from);
    }
}

/* 面の全ての行の先頭の 8 バイトを二語ずつ。 */
static void rows_of(const char *name, void *surface) {
    DWORD locked[2] = {0, 0};
    DWORD words[16];
    DWORD y, hr = SLOT(CALL3, surface, SURFACE9_LOCK_RECT)(surface, (DWORD)locked, 0, 0x10);
    for (y = 0; y < 8; y++) {
        const DWORD *row = (const DWORD *)(locked[1] + y * locked[0]);
        words[2 * y] = hr == 0 ? row[0] : 0;
        words[2 * y + 1] = hr == 0 ? row[1] : 0;
    }
    d3d_words(name, hr, words, 16);
    if (hr == 0) {
        SLOT(CALL0, surface, SURFACE9_UNLOCK_RECT)(surface);
    }
}

/* 面に対する GetDC、DEFAULT の面の ColorFill と StretchRect。 */
static void drawing_on(void) {
    static const RECT PART = {1, 1, 3, 3};
    static const RECT LEFT = {0, 0, 4, 4};
    DWORD f;
    for (f = 0; f < FORMAT_COUNT; f++) {
        DWORD format = FORMATS[f];
        void *texture = texture_of(8, 8, 0, format, MANAGED);
        void *surface = NULL;
        void *plain = NULL;
        void *other = NULL;
        HDC dc = NULL;
        DWORD hr;
        SLOT(CALL2, texture, TEXTURE9_GET_SURFACE_LEVEL)(texture, 0, (DWORD)&surface);
        hr = SLOT(CALL1, surface, SURFACE9_GET_DC)(surface, (DWORD)&dc);
        key("dc", format, 0, 0);
        line("", hr);
        if (hr == 0) {
            DWORD pitch, words[2];
            BYTE *bits;
            line("dc.set", SetPixel(dc, 0, 0, 0x00C86432u));
            line("dc.set", SetPixel(dc, 1, 0, 0x00123456u));
            line("dc.get", GetPixel(dc, 0, 0));
            SLOT(CALL1, surface, SURFACE9_RELEASE_DC)(surface, (DWORD)dc);
            bits = lock_level(texture, 0, &pitch);
            words[0] = *(const DWORD *)bits;
            words[1] = pitch;
            unlock_level(texture);
            d3d_words("dc.bits", 0, words, 2);
        }
        SLOT(CALL0, surface, SURFACE9_RELEASE)(surface);
        SLOT(CALL0, texture, TEXTURE9_RELEASE)(texture);
        hr = SLOT(CALL6, dev, DEVICE9_CREATE_OFFSCREEN_PLAIN_SURFACE)(dev, 8, 8, format, DEFAULT, (DWORD)&plain, 0);
        if (hr != 0) {
            continue;
        }
        SLOT(CALL6, dev, DEVICE9_CREATE_OFFSCREEN_PLAIN_SURFACE)(dev, 8, 8, format, DEFAULT, (DWORD)&other, 0);
        key("fill", format, 0, 0);
        line("", SLOT(CALL3, dev, DEVICE9_COLOR_FILL)(dev, (DWORD)plain, 0, 0x80C86432u));
        key("fill.part", format, 0, 0);
        line("", SLOT(CALL3, dev, DEVICE9_COLOR_FILL)(dev, (DWORD)plain, (DWORD)&PART, 0x7F13579Bu));
        rows_of("fill.rows", plain);
        key("stretch", format, 0, 0);
        line("", SLOT(CALL5, dev, DEVICE9_STRETCH_RECT)(dev, (DWORD)plain, 0, (DWORD)other, 0, 0));
        key("stretch.wide", format, 0, 0);
        line("", SLOT(CALL5, dev, DEVICE9_STRETCH_RECT)(dev, (DWORD)plain, (DWORD)&LEFT, (DWORD)other, 0, 1));
        rows_of("stretch.rows", other);
        SLOT(CALL0, other, SURFACE9_RELEASE)(other);
        SLOT(CALL0, plain, SURFACE9_RELEASE)(plain);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9format: start\r\n");
    open_device(SIDE, SIDE);
    creation();
    rects();
    other_shapes();
    open_canvas();
    widening();
    decoding();
    blending();
    updating();
    surfaces();
    uneven();
    drawing_on();
    put("d3d9format: end\r\n");
    ExitProcess(42);
}
