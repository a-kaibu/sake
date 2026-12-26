/*
 * Direct3D 11.1 の論理の演算の混ぜ方の答え: 使えるかの報告、CreateBlendState1 が受ける説明と GetDesc の返す値、
 * R8G8B8A8_UINT の描く先の消去と書き込み、十六の演算の結果、書く色との組み合わせ。
 */
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD more, void **code, void **errors);
typedef void *(WINAPI *BLOB_DATA)(void *blob);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);
typedef DWORD(WINAPI *SUPPORT)(void *device, DWORD feature, void *data, DWORD size);
typedef DWORD(WINAPI *FORMAT_SUPPORT)(void *device, DWORD format, DWORD *answer);

enum { UINTS = 0x1E };

static const char SOURCE[] =
    "uint4 whole() : SV_Target { return uint4(0x53, 0x66, 0x0F, 0xC3); }\n"
    "uint4 wide() : SV_Target { return uint4(0x1FF, 0x100, 0xFFFFFFFF, 0x80000001); }\n"
    "float4 real() : SV_Target { return float4(2.5, 1.0, -1.0, 200.7); }\n";

static COMPILE compile;
static DWORD desc[96];

static void *build(const char *entry) {
    void *code = NULL, *errors = NULL;
    must("compile", compile(SOURCE, sizeof SOURCE - 1, NULL, NULL, NULL, entry, "ps_4_0", 0, 0, &code, &errors));
    return shader(SLOT(BLOB_DATA, code, 3)(code), SLOT(BLOB_SIZE, code, 4)(code));
}

static void base(DWORD *words) {
    DWORD i;
    words[0] = words[1] = 0;
    for (i = 0; i < 8; i++) {
        DWORD *one = words + 2 + i * 10;
        one[0] = 0;
        one[1] = 0;
        one[2] = 2;
        one[3] = 1;
        one[4] = 1;
        one[5] = 2;
        one[6] = 1;
        one[7] = 1;
        one[8] = 2;
        one[9] = 15;
    }
}

static void *try_blend(const char *name, const DWORD *words, DWORD show_back) {
    void *made = NULL;
    DWORD i;
    DWORD answer = SLOT(MAKE, device, DEVICE3_CREATE_BLEND_STATE1)(device, words, &made);
    put(name);
    put_value("hr", answer);
    done();
    if (answer == 0 && show_back) {
        fill(desc, sizeof desc, 0xCC);
        SLOT(DESC, made, BLEND_STATE1_GET_DESC1)(made, desc);
        for (i = 0; i < 8; i++) {
            desc[1 + (i + 1) * 10] &= 0xFF;
        }
        put(" desc1");
        put_words(desc, 22);
        done();
        fill(desc, sizeof desc, 0xCC);
        SLOT(DESC, made, BLEND_STATE1_GET_DESC)(made, desc);
        for (i = 0; i < 8; i++) {
            desc[1 + (i + 1) * 8] &= 0xFF;
        }
        put(" desc");
        put_words(desc, 18);
        done();
    }
    return made;
}

static void *logic(DWORD op, DWORD mask) {
    DWORD words[82];
    void *made = NULL;
    base(words);
    words[2 + 1] = 1;
    words[2 + 8] = op;
    words[2 + 9] = mask;
    must("logic", SLOT(MAKE, device, DEVICE3_CREATE_BLEND_STATE1)(device, words, &made));
    return made;
}

static void bind(void *blend) {
    static const float FACTOR[4] = {1, 1, 1, 1};
    CTX(BLEND_CALL, CONTEXT2_OM_SET_BLEND_STATE)(context, blend, FACTOR, 0xFFFFFFFF);
}

static TARGET into;

static void paint(const char *name) {
    clear(&into, 0x35, 0x5A, 0xF0, 0x0F);
    whole(0.5f, 0, 0, 1, 1, 0, 0);
    show(name, &into, 1);
}

static void makes(void) {
    DWORD words[82], support = 0xCCCCCCCC, i;
    DWORD options[14];
    base(words);
    fill(options, sizeof options, 0xCC);
    put_value("options.hr", DEV(SUPPORT, DEVICE3_CHECK_FEATURE_SUPPORT)(device, 5, options, sizeof options));
    put_value("logic", options[0]);
    done();
    put_value("format.hr", DEV(FORMAT_SUPPORT, DEVICE3_CHECK_FORMAT_SUPPORT)(device, UINTS, &support));
    put_value("support", support);
    done();
    words[3] = 1;
    words[10] = 6;
    try_blend("logic", words, 1);
    words[4] = 5;
    words[5] = 6;
    words[6] = 2;
    words[7] = 7;
    words[8] = 8;
    words[9] = 3;
    try_blend("logic.factors", words, 1);
    for (i = 4; i < 10; i++) {
        words[i] = 99;
    }
    try_blend("logic.junk", words, 1);
    base(words);
    words[3] = 1;
    words[11] = 16;
    try_blend("logic.mask16", words, 0);
    base(words);
    words[2] = 1;
    words[3] = 1;
    try_blend("both", words, 0);
    base(words);
    words[1] = 1;
    words[13] = 1;
    try_blend("independent.only.second", words, 0);
    base(words);
    words[1] = 1;
    words[3] = 1;
    try_blend("independent", words, 1);
    words[3] = 0;
    words[13] = 1;
    try_blend("independent.second", words, 0);
    base(words);
    words[3] = 1;
    words[13] = 1;
    words[20] = 9;
    try_blend("shared.second", words, 1);
    base(words);
    words[3] = 1;
    words[10] = 16;
    try_blend("op16", words, 0);
    words[3] = 0;
    try_blend("op16.off", words, 1);
    base(words);
    words[3] = 2;
    try_blend("enable2", words, 1);
}

void entry(void) {
    static const DWORD RASTER[10] = {3, 1, 0, 0, 0, 0, 1, 0, 0, 0};
    HANDLE module;
    void *plain, *wide, *real, *blend;
    DWORD words[82], i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_paint();
    module = LoadLibraryA("d3dcompiler_47.dll");
    compile = (COMPILE)GetProcAddress(module, "D3DCompile");
    plain = build("whole");
    wide = build("wide");
    real = build("real");
    CTX(ONE_CALL, CONTEXT2_RS_SET_STATE)(context, state(DEVICE3_CREATE_RASTERIZER_STATE, RASTER));
    makes();
    into = target(2, 2, UINTS);
    clear(&into, 1.6f, 300.0f, -1.0f, 200.5f);
    show("clear", &into, 1);
    clear(&into, 0.5f, 254.999f, 1e10f, 255.0f);
    show("clear.more", &into, 1);
    {
        union {
            DWORD words[4];
            float reals[4];
        } odd = {{0x7FC00000, 0xFF800000, 0x7F800000, 0x437FE666}};
        clear(&into, odd.reals[0], odd.reals[1], odd.reals[2], odd.reals[3]);
        show("clear.odd", &into, 1);
    }
    use(plain);
    paint("write");
    use(wide);
    paint("write.wide");
    use(plain);
    for (i = 0; i < 16; i++) {
        blend = logic(i, 15);
        bind(blend);
        put_value("op", i);
        paint("");
        release(blend);
    }
    bind(logic(10, 5));
    paint("mask");
    use(wide);
    bind(logic(2, 15));
    paint("copy.wide");
    bind(logic(3, 15));
    paint("inverted.wide");
    use(plain);
    base(words);
    words[2] = 1;
    words[4] = 5;
    words[5] = 6;
    blend = try_blend("blend.on", words, 0);
    bind(blend);
    paint("blend.uint");
    use(real);
    bind(NULL);
    paint("real.on.uint");
    bind(logic(6, 15));
    paint("real.and");
    use(plain);
    into = target(2, 2, BYTES);
    paint("unorm.and");
    ExitProcess(0);
}
