/*
 * Direct3D 11 の異方性の取り方を、始まりの座標をテクスチャの何枚分もずらして描いた答え。
 * 点は一歩ずつ足して置かれるので、座標が大きいと丸めが積もる。装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

static void *sample_pixel;

static void *sampler_of(DWORD filter, DWORD anisotropy) {
    DWORD desc[13] = {filter, 1, 1, 1, 0, anisotropy, 1, 0, 0, 0, 0, 0, 0x7F7FFFFF};
    return state(DEVICE3_CREATE_SAMPLER_STATE, desc);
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

static void far_draw(const char *name, TARGET *into, void *sampler, float u, float v, const float *steps) {
    float across_u = steps[0] * 32 / 16, across_v = steps[1] * 32 / 16, down_u = steps[2] * 2 / 16, down_v = steps[3] * 2 / 16;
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
    /* 始まりの座標 (テクスチャの枚数) をずらす。テクスチャは繰り返すので、大きさが答えに出なければ同じになる。 */
    static const float SHIFTS[] = {0, 8, 16, 24, 32, 48, 64, 256};
    static const char *NAMES[] = {"s0", "s8", "s16", "s24", "s32", "s48", "s64", "s256"};
    static const float SHAPES[][4] = {{1.25f, 0.1875f, 0.5f, 0.75f}, {5, 0.75f, 0.5f, 0.75f}, {5, 0, 0, 1}};
    static const char *HEADS[] = {"slant1", "slant5", "straight5", "linear"};
    DWORD desc[13] = {0x15, 1, 1, 1, 0, 1, 1, 0, 0, 0, 0, 0, 0};
    TARGET into;
    void *view, *sharp, *flat;
    DWORD shape, at;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11anisofar: start\r\n");
    open_paint();
    sample_pixel = shader(PS_SAMPLE, sizeof PS_SAMPLE);
    into = target(32, 2, FLOATS);
    view = noise();
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &view);
    use(sample_pixel);
    sharp = sampler_of(0x55, 16);
    flat = state(DEVICE3_CREATE_SAMPLER_STATE, desc);
    for (shape = 0; shape < 4; shape++) {
        put(HEADS[shape]);
        done();
        for (at = 0; at < MANY(SHIFTS); at++) {
            far_draw(NAMES[at], &into, shape == 3 ? flat : sharp, SHIFTS[at] + 0.00390625f * 5, 0.00390625f * 3, SHAPES[shape == 3 ? 1 : shape]);
        }
    }
    put("d3d11anisofar: end\r\n");
    ExitProcess(42);
}
