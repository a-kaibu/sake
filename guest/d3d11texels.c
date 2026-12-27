/*
 * Direct3D 11 の画素のシェーダーが読むテクスチャの形ごとの標本の答えと、sRGB の描く先へ書く答え。
 * 装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

typedef struct {
    const char *name;
    DWORD format, size, kind;
} FORMAT;

enum { BITS, HALF_REALS, REALS };

static const FORMAT FORMATS[] = {
    {"r8g8b8a8_srgb", 29, 4, BITS}, {"b8g8r8a8_srgb", 91, 4, BITS}, {"b8g8r8x8", 88, 4, BITS},    {"r8", 61, 1, BITS},
    {"r8g8", 49, 2, BITS},          {"r10g10b10a2", 24, 4, BITS},   {"r16g16b16a16", 11, 8, BITS}, {"r16g16", 35, 4, BITS},
    {"r16_float", 54, 2, HALF_REALS}, {"r16g16_float", 34, 4, HALF_REALS}, {"r16g16b16a16_float", 10, 8, HALF_REALS},
    {"r32g32_float", 16, 8, REALS}, {"r32g32b32a32_float", 2, 16, REALS},
};

static void *sample_pixel;

static void *sampler_of(DWORD filter) {
    DWORD desc[13] = {filter, 3, 3, 3, 0, 1, 1, 0, 0, 0, 0, 0, 0x7F7FFFFF};
    return state(DEVICE3_CREATE_SAMPLER_STATE, desc);
}

/* 8×8 の中身。浮動小数点の形には有限の値だけを置く。 */
static void filled(unsigned char *bytes, const FORMAT *of) {
    DWORD i, many = 64 * of->size;
    if (of->kind == HALF_REALS) {
        unsigned short *words = (unsigned short *)bytes;
        for (i = 0; i < many / 2; i++) {
            words[i] = (unsigned short)(next() & 0xBFFF);
        }
    } else if (of->kind == REALS) {
        float *words = (float *)bytes;
        for (i = 0; i < many / 4; i++) {
            words[i] = (float)(next() & 0xFFFF) / 256.0f - 64.0f;
        }
    } else {
        for (i = 0; i < many; i++) {
            bytes[i] = (unsigned char)(next() >> 3);
        }
    }
}

static void *view_of(void *memory) {
    void *view = NULL;
    must("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, memory, NULL, &view));
    return view;
}

static void sampled(const char *name, TARGET *into, void *view, void *sampler, float from, float to) {
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &view);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SAMPLERS)(context, 0, 1, &sampler);
    use(sample_pixel);
    clear(into, 9, 9, 9, 9);
    whole(0.5f, from, from, to, to, 0, 0);
    show(name, into, 1);
}

static void formats(void *point, void *linear) {
    static unsigned char bytes[64 * 16];
    TARGET into = target(8, 8, FLOATS);
    DWORD i;
    for (i = 0; i < MANY(FORMATS); i++) {
        const FORMAT *of = &FORMATS[i];
        TEXTURE2 desc = {8, 8, 1, 1, of->format, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
        INITIAL data = {bytes, 8 * of->size, 0};
        void *memory, *view;
        filled(bytes, of);
        memory = texture(&desc, &data);
        view = view_of(memory);
        put(of->name);
        done();
        sampled("point", &into, view, point, 0, 1);
        sampled("linear", &into, view, linear, -0.125f, 1.1875f);
        release(view);
        release(memory);
    }
    drop(&into);
}

/* 全ての 8 ビットの値の、sRGB から線形への答え。 */
static void decoded(void *point) {
    static unsigned char bytes[256 * 4];
    TEXTURE2 desc = {256, 1, 1, 1, 29, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    INITIAL data = {bytes, 256 * 4, 0};
    TARGET into = target(256, 1, FLOATS);
    void *memory, *view;
    DWORD i;
    for (i = 0; i < 256 * 4; i++) {
        bytes[i] = (unsigned char)(i / 4);
    }
    memory = texture(&desc, &data);
    view = view_of(memory);
    sampled("decode", &into, view, point, 0, 1);
    release(view);
    release(memory);
    drop(&into);
}

/* 線形の色を sRGB の描く先へ書く。 */
static void encoded(const char *name, DWORD format, void *pixel) {
    TARGET into = target(512, 1, format);
    void *none = NULL;
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &none);
    use(pixel);
    clear(&into, 0.5f, 0.25f, 0.002f, 0.5f);
    show(name, &into, 1);
    whole(0.5f, 0, 0, 1, 1, 0, 0);
    show(name, &into, 1);
    clear(&into, 0, 0, 0, 0);
    whole(0.5f, 0, 0, 0.0078125f, 1, 0, 0);
    show(name, &into, 1);
    drop(&into);
}

void entry(void) {
    void *point, *linear, *pass_pixel;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11texels: start\r\n");
    open_paint();
    sample_pixel = shader(PS_SAMPLE, sizeof PS_SAMPLE);
    pass_pixel = shader(PS_PASS, sizeof PS_PASS);
    point = sampler_of(0);
    linear = sampler_of(0x15);
    formats(point, linear);
    decoded(point);
    encoded("encode.rgba", 29, pass_pixel);
    encoded("encode.bgra", 91, pass_pixel);
    put("d3d11texels: end\r\n");
    ExitProcess(42);
}
