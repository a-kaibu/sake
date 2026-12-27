/*
 * Direct3D 11 の画素のシェーダーが読むテクスチャの形ごとの標本の答え。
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
    {"r8g8b8a8", 28, 4, BITS},       {"b8g8r8a8", 87, 4, BITS},      {"a8", 65, 1, BITS},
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

static void *edged(DWORD filter) {
    DWORD desc[13] = {filter, 4, 4, 4, 0, 1, 1, 0x3E800000, 0x3F000000, 0x3F400000, 0x3E000000, 0, 0x7F7FFFFF};
    return state(DEVICE3_CREATE_SAMPLER_STATE, desc);
}

static void formats(void *point, void *linear, void *edge, void *smooth) {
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
        sampled("border", &into, view, edge, -0.125f, 1.1875f);
        sampled("smooth", &into, view, smooth, -0.125f, 1.1875f);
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

/* 有限でない値と非正規化数の答え。 */
static void special(void *point, void *linear) {
    static const DWORD SMALL[8] = {0x00000001, 0x007FFFFF, 0x00800000, 0x80000003, 0x00800001, 0x02000000, 0x00000005, 0x3F800000};
    static const unsigned short HALVES[8] = {0x7C00, 0xFC00, 0x7E00, 0x7C01, 0xFE55, 0x0001, 0x83FF, 0x8000};
    static const DWORD SINGLES[8] = {0x7F800000, 0xFF800000, 0x7FC00000, 0x7F800001, 0xFFD55555, 0x00000001, 0x807FFFFF, 0x80000000};
    TEXTURE2 halves = {8, 1, 1, 1, 54, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0}, singles = {8, 1, 1, 1, 41, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    INITIAL first = {HALVES, sizeof HALVES, 0}, second = {SINGLES, sizeof SINGLES, 0};
    TARGET into = target(8, 1, FLOATS);
    void *memory, *view;
    memory = texture(&halves, &first);
    view = view_of(memory);
    sampled("special.halves", &into, view, point, 0, 1);
    release(view);
    release(memory);
    memory = texture(&singles, &second);
    view = view_of(memory);
    sampled("special.singles", &into, view, point, 0, 1);
    release(view);
    release(memory);
    second.memory = SMALL;
    memory = texture(&singles, &second);
    view = view_of(memory);
    sampled("special.between", &into, view, linear, 0.03125f, 1.03125f);
    sampled("special.centres", &into, view, linear, 0, 1);
    release(view);
    release(memory);
    second.memory = SINGLES;
    memory = texture(&singles, &second);
    view = view_of(memory);
    sampled("special.wild.between", &into, view, linear, 0.03125f, 1.03125f);
    sampled("special.wild.centres", &into, view, linear, 0, 1);
    release(view);
    release(memory);
    drop(&into);
}

/* 一つだけのテクセルの面の線形の標本。 */
static void lone(void *linear, DWORD word) {
    TEXTURE2 desc = {1, 1, 1, 1, 41, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    INITIAL data = {&word, 4, 0};
    TARGET into = target(1, 1, FLOATS);
    void *memory = texture(&desc, &data), *view = view_of(memory);
    sampled("lone", &into, view, linear, 0.03125f, 1.03125f);
    release(view);
    release(memory);
    drop(&into);
}

/* 幅が 1 の面を、縦に混ぜる。 */
static void column(void *linear) {
    static const DWORD SINGLES[8] = {0x7F800000, 0xFF800000, 0x7FC00000, 0x7F800001, 0x3F800000, 0x40000000, 0x007FFFFF, 0x00800000};
    TEXTURE2 desc = {1, 8, 1, 1, 41, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    INITIAL data = {SINGLES, 4, 0};
    TARGET into = target(1, 8, FLOATS);
    void *memory = texture(&desc, &data), *view = view_of(memory);
    sampled("column.between", &into, view, linear, 0.03125f, 1.03125f);
    sampled("column.centres", &into, view, linear, 0, 1);
    release(view);
    release(memory);
    lone(linear, 0x007FFFFF);
    lone(linear, 0x7F800000);
    drop(&into);
}

/* 有限でない値と小さい値を並べた 4×4 を、二つの向きの端数が 0 の所と 0 でない所で混ぜる。 */
static void grid(void *linear) {
    static const DWORD WORDS[8] = {0x7F800000, 0xFF800000, 0x7FC00002, 0x7F800003, 0x00000007, 0x3F800000, 0xC0400000, 0x00800000};
    static DWORD texels[16];
    TEXTURE2 desc = {4, 4, 1, 1, 41, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    INITIAL data = {texels, 16, 0};
    TARGET into = target(16, 16, FLOATS);
    void *memory, *view;
    DWORD i;
    for (i = 0; i < 16; i++) {
        texels[i] = WORDS[next() >> 3 & 7];
    }
    memory = texture(&desc, &data);
    view = view_of(memory);
    sampled("grid.centres", &into, view, linear, -0.375f, 1.375f);
    sampled("grid.shifted", &into, view, linear, 0.0f, 1.0f);
    release(view);
    release(memory);
    drop(&into);
}

void entry(void) {
    void *point, *linear;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11texels: start\r\n");
    open_paint();
    sample_pixel = shader(PS_SAMPLE, sizeof PS_SAMPLE);
    point = sampler_of(0);
    linear = sampler_of(0x15);
    formats(point, linear, edged(0), edged(0x15));
    decoded(point);
    special(point, linear);
    grid(linear);
    column(linear);
    put("d3d11texels: end\r\n");
    ExitProcess(42);
}
