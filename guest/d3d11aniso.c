/*
 * Direct3D 11 の異方性の取り方 (0x55) の答え。テクスチャは浮動小数点で、
 * 赤は横に、緑は縦に 16 テクセルごとの 1、青は段の番号を持つ。
 * 装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

static void *sample_pixel;

static void *sampler_of(DWORD filter, DWORD anisotropy) {
    DWORD desc[13] = {filter, 1, 1, 1, 0, anisotropy, 1, 0, 0, 0, 0, 0, 0x7F7FFFFF};
    return state(DEVICE3_CREATE_SAMPLER_STATE, desc);
}

static void *impulses(void) {
    static float texels[7][64 * 64 * 4];
    TEXTURE2 desc = {64, 64, 7, 1, FLOATS, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    INITIAL data[7];
    void *view = NULL, *memory;
    DWORD level, x, y;
    for (level = 0; level < 7; level++) {
        DWORD side = 64 >> level;
        DWORD period = level < 4 ? 16u >> level : 1;
        for (y = 0; y < side; y++) {
            for (x = 0; x < side; x++) {
                float *texel = &texels[level][(y * side + x) * 4];
                texel[0] = x % period == 0 ? 1.0f : 0.0f;
                texel[1] = y % period == 0 ? 1.0f : 0.0f;
                texel[2] = (float)level;
                texel[3] = 1.0f;
            }
        }
        data[level].memory = texels[level];
        data[level].pitch = side * 16;
        data[level].slice = 0;
    }
    memory = texture(&desc, data);
    must("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, memory, NULL, &view));
    return view;
}

/* 画素の幅が `across` テクセル、高さが `down` テクセルになる座標で描く。 */
static void stretched(const char *name, TARGET *into, void *sampler, float across, float down) {
    float left = 0.00390625f * 5, top = 0.00390625f * 3;
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SAMPLERS)(context, 0, 1, &sampler);
    clear(into, 9, 9, 9, 9);
    whole(0.5f, left, top, left + across * 32.0f / 64.0f, top + down * 2.0f / 64.0f, 0, 0);
    show(name, into, 1);
}

/* 16×16 から 1×1 までの段に、段ごとに別の乱数を置いた 8 ビットのテクスチャ。 */
static void *noise(void) {
    static unsigned char bytes[5][16 * 16 * 4];
    TEXTURE2 desc = {16, 16, 5, 1, 28, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    INITIAL data[5];
    void *view = NULL, *memory;
    DWORD level, i;
    for (level = 0; level < 5; level++) {
        DWORD side = 16 >> level;
        for (i = 0; i < side * side * 4; i++) {
            bytes[level][i] = (unsigned char)(next() >> 3);
        }
        data[level].memory = bytes[level];
        data[level].pitch = side * 4;
        data[level].slice = 0;
    }
    memory = texture(&desc, data);
    must("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, memory, NULL, &view));
    return view;
}

/* 画素の右と下の一歩が、`side` 四方のテクスチャのテクセルで (`right`, `sink`) と (`left`, `down`) になる座標で描く。 */
static void slanted(const char *name, TARGET *into, void *sampler, float side, const float *steps) {
    float u = 0.00390625f * 5, v = 0.00390625f * 3;
    float across_u = steps[0] * 32 / side, across_v = steps[1] * 32 / side, down_u = steps[2] * 2 / side, down_v = steps[3] * 2 / side;
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SAMPLERS)(context, 0, 1, &sampler);
    clear(into, 9, 9, 9, 9);
    corner(0, -1, 1, 0.5f, 1, u, v, 0, 0);
    corner(1, 1, 1, 0.5f, 1, u + across_u, v + across_v, 0, 0);
    corner(2, -1, -1, 0.5f, 1, u + down_u, v + down_v, 0, 0);
    corner(3, -1, -1, 0.5f, 1, u + down_u, v + down_v, 0, 0);
    corner(4, 1, 1, 0.5f, 1, u + across_u, v + across_v, 0, 0);
    corner(5, 1, -1, 0.5f, 1, u + across_u + down_u, v + across_v + down_v, 0, 0);
    draw(6);
    show(name, into, 1);
}

void entry(void) {
    static const float SLANTS[][4] = {{6, 0, 3, 1}, {4, 4, -1, 1}, {5, 2, 1, 3}, {8, 0, 8, 1}, {3, 3, -3, 3}, {1, 3, 6, 2}, {0, 1, 6, 0}, {2.125f, 0, 0, 1}, {4, 1, 1, 4}, {6, 0, 6, 0}, {1.0625f, 0, 0, 1}, {20, 3, 0.5f, 0.75f}};
    static const char *TURNS[] = {"t0", "t1", "t2", "t3", "t4", "t5", "t6", "t7", "t8", "t9", "t10", "t11"};
    static const float SHAPES[][2] = {{1, 1}, {2, 1}, {3, 1}, {4, 1}, {5, 1}, {6, 1}, {8, 1}, {16, 1}, {32, 1}, {8, 2}, {6, 1.5f}, {3, 1.75f}, {1, 4}, {1.5f, 0.5f}, {0.5f, 0.25f}, {4, 4}, {2.5f, 1}, {1.25f, 1}};
    static const char *NAMES[] = {"1x1", "2x1", "3x1", "4x1", "5x1", "6x1", "8x1", "16x1", "32x1", "8x2", "6x1.5", "3x1.75", "1x4", "1.5x0.5", "0.5x0.25", "4x4", "2.5x1", "1.25x1"};
    static const DWORD LIMITS[] = {16, 2, 4};
    static const char *HEADS[] = {"limit16", "limit2", "limit4"};
    TARGET into;
    void *view;
    DWORD limit, at;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11aniso: start\r\n");
    open_paint();
    sample_pixel = shader(PS_SAMPLE, sizeof PS_SAMPLE);
    into = target(32, 2, FLOATS);
    view = impulses();
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &view);
    use(sample_pixel);
    for (limit = 0; limit < MANY(LIMITS); limit++) {
        void *sampler = sampler_of(0x55, LIMITS[limit]);
        put(HEADS[limit]);
        done();
        for (at = 0; at < MANY(SHAPES); at++) {
            stretched(NAMES[at], &into, sampler, SHAPES[at][0], SHAPES[at][1]);
        }
    }
    put("slanted");
    done();
    {
        void *sampler = sampler_of(0x55, 16);
        for (at = 0; at < MANY(SLANTS); at++) {
            slanted(TURNS[at], &into, sampler, 64, SLANTS[at]);
        }
        view = noise();
        CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &view);
        put("bytes");
        done();
        for (at = 0; at < MANY(SHAPES); at++) {
            stretched(NAMES[at], &into, sampler, SHAPES[at][0], SHAPES[at][1]);
        }
        for (at = 0; at < MANY(SLANTS); at++) {
            slanted(TURNS[at], &into, sampler, 16, SLANTS[at]);
        }
    }
    put("linear");
    done();
    {
        DWORD desc[13] = {0x15, 1, 1, 1, 0, 1, 1, 0, 0, 0, 0, 0, 0};
        slanted("flat11", &into, state(DEVICE3_CREATE_SAMPLER_STATE, desc), 16, SLANTS[11]);
    }
    put("d3d11aniso: end\r\n");
    ExitProcess(42);
}
