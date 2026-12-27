/*
 * Direct3D 11 の標本の取り方 (点と線の組み合わせ、小さい値と大きい値、異方性) の答え。
 * 装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

static void *sample_pixel;

static void *sampler_of(DWORD filter, DWORD anisotropy) {
    DWORD desc[13] = {filter, 1, 1, 1, 0, anisotropy, 1, 0, 0, 0, 0, 0, 0x7F7FFFFF};
    return state(DEVICE3_CREATE_SAMPLER_STATE, desc);
}

/* 16×16 から 1×1 までの段に、段ごとに別の乱数を置く。 */
static void *mipped(void) {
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

static void sampled(const char *name, TARGET *into, void *sampler, float wide, float high) {
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SAMPLERS)(context, 0, 1, &sampler);
    clear(into, 9, 9, 9, 9);
    whole(0.5f, 0.03125f, 0.0625f, 0.03125f + wide, 0.0625f + high, 0, 0);
    show(name, into, 1);
}

static void filtered(const char *name, DWORD filter, DWORD anisotropy, TARGET *into) {
    void *sampler = sampler_of(filter, anisotropy);
    put(name);
    done();
    sampled("larger", into, sampler, 0.25f, 0.25f);
    sampled("same", into, sampler, 0.5f, 0.5f);
    sampled("between", into, sampler, 0.8125f, 0.8125f);
    sampled("twice", into, sampler, 1.0f, 1.0f);
    sampled("far", into, sampler, 2.75f, 2.75f);
    sampled("stretched", into, sampler, 3.0f, 0.5f);
}

void entry(void) {
    TARGET into;
    void *view;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11filters: start\r\n");
    open_paint();
    sample_pixel = shader(PS_SAMPLE, sizeof PS_SAMPLE);
    into = target(8, 8, FLOATS);
    view = mipped();
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &view);
    use(sample_pixel);
    filtered("mag_linear", 0x04, 1, &into);
    filtered("mag_mip_linear", 0x05, 1, &into);
    filtered("min_mip_linear", 0x11, 1, &into);
    filtered("minimum_point", 0x100, 1, &into);
    filtered("minimum_linear", 0x115, 1, &into);
    filtered("maximum_linear", 0x195, 1, &into);
    filtered("anisotropic_1", 0x55, 1, &into);
    filtered("anisotropic_4", 0x55, 4, &into);
    put("d3d11filters: end\r\n");
    ExitProcess(42);
}
