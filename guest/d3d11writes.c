/*
 * Direct3D 11 の描く先の形ごとの、画素のシェーダーの色の書き込みと混ぜ合わせの答え。
 * 装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

static const DWORD FORMATS[] = {28, 29, 87, 91, 88, 61, 49, 65, 24, 26, 56, 35, 11, 54, 34, 16, 85, 86, 115};

enum { WIDE = 64, HIGH = 4 };

static void *point, *sample_pixel;

/* 端の外も含む色。行ごとに、乱数、丸めの真ん中の付近、特別な値を置く。 */
static void *sampler_of_point(void) {
    DWORD desc[13] = {0, 3, 3, 3, 0, 1, 1, 0, 0, 0, 0, 0, 0x7F7FFFFF};
    return state(DEVICE3_CREATE_SAMPLER_STATE, desc);
}

static void colored(float *values) {
    static const DWORD SPECIAL[16] = {0x7FC00000, 0x7F800000, 0xFF800000, 0x00000001, 0x80000000, 0x3F800000, 0x3F800001, 0x3F7FFFFF,
                                      0x47800000, 0x477FE000, 0x38800000, 0x33800000, 0xBF800000, 0x40000000, 0x4B800000, 0x00800000};
    DWORD i, *words = (DWORD *)values;
    for (i = 0; i < WIDE * HIGH * 4; i++) {
        if (i < WIDE * 4) {
            values[i] = (float)(next() & 0xFFFFFF) / 11184810.0f - 0.25f;
        } else if (i < WIDE * 8) {
            values[i] = ((float)(next() & 255) + 0.5f) / 255.0f;
        } else if (i < WIDE * 12) {
            values[i] = (float)(next() & 0xFFFF) / 65536.0f * ((next() & 1) ? 1.0f : 70000.0f);
        } else {
            words[i] = SPECIAL[next() >> 4 & 15];
        }
    }
}

static void *source(void) {
    static float values[WIDE * HIGH * 4];
    TEXTURE2 desc = {WIDE, HIGH, 1, 1, FLOATS, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    INITIAL data = {values, WIDE * 16, 0};
    void *view = NULL, *memory;
    colored(values);
    memory = texture(&desc, &data);
    must("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, memory, NULL, &view));
    return view;
}

static void *blending(DWORD enabled, DWORD mask) {
    static DWORD desc[66];
    DWORD i;
    for (i = 0; i < 8; i++) {
        DWORD *one = desc + 2 + i * 8;
        one[0] = enabled;
        one[1] = 5;
        one[2] = 6;
        one[3] = 1;
        one[4] = 2;
        one[5] = 1;
        one[6] = 1;
        one[7] = mask;
    }
    return state(DEVICE3_CREATE_BLEND_STATE, desc);
}

static void painted(const char *name, TARGET *into, void *view, void *blend) {
    static const float FACTOR[4] = {0, 0, 0, 0};
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &view);
    CTX(BLEND_CALL, CONTEXT2_OM_SET_BLEND_STATE)(context, blend, FACTOR, 0xFFFFFFFF);
    whole(0.5f, 0, 0, 1, 1, 0, 0);
    if (name) {
        show(name, into, 1);
    }
}

void entry(void) {
    void *colors, *under, *replace, *mix, *masked;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11writes: start\r\n");
    open_paint();
    sample_pixel = shader(PS_SAMPLE, sizeof PS_SAMPLE);
    point = sampler_of_point();
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SAMPLERS)(context, 0, 1, &point);
    use(sample_pixel);
    colors = source();
    under = source();
    replace = blending(0, 15);
    mix = blending(1, 15);
    masked = blending(0, 5);
    for (i = 0; i < MANY(FORMATS); i++) {
        TARGET into = target(WIDE, HIGH, FORMATS[i]);
        put("format ");
        put_hex(FORMATS[i]);
        done();
        clear(&into, 0, 0, 0, 0);
        painted("write", &into, colors, replace);
        painted(NULL, &into, under, replace);
        painted("blend", &into, colors, mix);
        painted(NULL, &into, under, replace);
        painted("masked", &into, colors, masked);
        clear(&into, 1, 1, 1, 1);
        painted("kept", &into, colors, masked);
        drop(&into);
    }
    put("d3d11writes: end\r\n");
    ExitProcess(42);
}
