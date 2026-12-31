/*
 * Direct3D 11 の比べる標本の取り方 (SampleCmp と SampleCmpLevelZero) と、小さい値か大きい値を選ぶ取り方の答え:
 * 比べ方、点と線、端の扱い、深さに使う形、段の選び方。装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD more, void **code, void **errors);
typedef void *(WINAPI *BLOB_DATA)(void *blob);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);

static const char SOURCE[] =
    "struct O { float4 pos : SV_Position; float4 a : A; float4 b : B; };\n"
    "O vs(float4 p : POSITION, float4 a : TEXCOORD0, float4 b : TEXCOORD1) {\n"
    "    O o; o.pos = p; o.a = a; o.b = b; return o; }\n"
    "Texture2D<float> depth; Texture2D<float4> colors; SamplerComparisonState compare; SamplerState plain;\n"
    "float4 zero_(O o) : SV_Target { return depth.SampleCmpLevelZero(compare, o.a.xy, o.a.z); }\n"
    "float4 level_(O o) : SV_Target { return depth.SampleCmp(compare, o.a.xy, o.a.z); }\n"
    "float4 ramp_(O o) : SV_Target { return depth.SampleCmpLevelZero(compare, o.a.xy, o.b.x + o.a.x * o.b.y); }\n"
    "float4 take_(O o) : SV_Target { return colors.Sample(plain, o.a.xy); }\n";

static const char *const ENTRIES[] = {"zero_", "level_", "ramp_", "take_"};
enum { ZERO_, LEVEL_, RAMP_, TAKE_, SHADERS };

static COMPILE compile;
static void *shaders[SHADERS];
static TARGET into;

static void *build(const char *entry, const char *target, DWORD *size) {
    void *code = NULL, *errors = NULL;
    must("compile", compile(SOURCE, sizeof SOURCE - 1, NULL, NULL, NULL, entry, target, 0, 0, &code, &errors));
    *size = SLOT(BLOB_SIZE, code, 4)(code);
    return SLOT(BLOB_DATA, code, 3)(code);
}

static void *srv(void *memory) {
    void *view = NULL;
    must("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, memory, NULL, &view));
    return view;
}

/* 8×8 から 1×1 までの段に、段ごとに別の 0 から 1 の値を置く。形は R32_FLOAT、R16_UNORM、R8G8B8A8_UNORM。 */
static void *mipped(DWORD format) {
    static union {
        float single[8 * 8];
        unsigned short half[8 * 8];
        unsigned char byte[8 * 8 * 4];
    } levels[4];
    TEXTURE2 desc = {8, 8, 4, 1, format, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    INITIAL data[4];
    DWORD level, i;
    seed = 7;
    for (level = 0; level < 4; level++) {
        DWORD side = 8 >> level;
        for (i = 0; i < side * side; i++) {
            DWORD drawn = next();
            if (format == SMALL_REAL) {
                levels[level].single[i] = (float)(drawn % 17) / 16.0f;
            } else if (format == 56) {
                levels[level].half[i] = (unsigned short)(drawn % 17 * 4095);
            } else {
                levels[level].byte[i * 4] = (unsigned char)drawn;
                levels[level].byte[i * 4 + 1] = (unsigned char)(drawn >> 8);
                levels[level].byte[i * 4 + 2] = (unsigned char)(drawn >> 3);
                levels[level].byte[i * 4 + 3] = (unsigned char)(drawn >> 5);
            }
        }
        data[level].memory = &levels[level];
        data[level].pitch = side * (format == 56 ? 2 : 4);
        data[level].slice = 0;
    }
    return srv(texture(&desc, data));
}

static void *sampler_of(DWORD filter, DWORD address, DWORD anisotropy, DWORD func, DWORD *answer) {
    DWORD desc[13] = {filter, address, address, address, 0, anisotropy, func, 0x3F000000, 0x3E800000, 0x3F400000, 0x3F800000, 0, 0x7F7FFFFF};
    void *made = NULL;
    DWORD got = DEV(MAKE, DEVICE3_CREATE_SAMPLER_STATE)(device, desc, &made);
    if (answer != NULL) {
        *answer = got;
    } else {
        must("sampler", got);
    }
    return made;
}

/* (`low`, `low`) から横に `wide`、縦に `high` の座標を描き、赤の値の 64 語を書く。比べる値は `reference`。 */
static void stretched(const char *name, DWORD shader_at, float low, float wide, float high, float reference, float more) {
    DWORD at;
    static const float PLACES[6][2] = {{-1, 1}, {1, 1}, {-1, -1}, {-1, -1}, {1, 1}, {1, -1}};
    use(shaders[shader_at]);
    clear(&into, 9, 9, 9, 9);
    for (at = 0; at < 6; at++) {
        float u = PLACES[at][0] < 0 ? low : low + wide, v = PLACES[at][1] > 0 ? low : low + high;
        corner(at, PLACES[at][0], PLACES[at][1], 0.5f, 1, u, v, reference, 0);
        corners[at].second[0] = more;
        corners[at].second[1] = 1.0f - more;
    }
    draw(6);
    show(name, &into, 1);
}

static void sampled(const char *name, DWORD shader_at, float low, float wide, float reference, float more) { stretched(name, shader_at, low, wide, wide, reference, more); }

/* 引き伸ばした向きのある座標で、段を差から選ぶ比べ方と、大きい値を選ぶ取り方。 */
static void slanted(const char *name, DWORD filter, DWORD anisotropy, DWORD shader_at, float reference) {
    DWORD answer = 0;
    void *made = sampler_of(filter, 1, anisotropy, 4, &answer);
    put(name);
    put_value("filter", filter);
    put_value("anisotropy", anisotropy);
    line("made", answer);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SAMPLERS)(context, 0, 1, &made);
    stretched("wide", shader_at, 0.0625f, 2.75f, 0.5f, reference, 0);
    stretched("tall", shader_at, 0.0625f, 0.5f, 3.5f, reference, 0);
    stretched("thin", shader_at, 0.125f, 4.0f, 0.25f, reference, 0);
}

static void compared(const char *name, DWORD filter, DWORD address, DWORD anisotropy, DWORD func) {
    void *made = sampler_of(filter, address, anisotropy, func, NULL);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SAMPLERS)(context, 0, 1, &made);
    put(name);
    put_value("filter", filter);
    put_value("address", address);
    put_value("func", func);
    done();
    sampled("larger", ZERO_, 0.0625f, 0.375f, 0.5f, 0);
    sampled("same", ZERO_, 0.0f, 1.0f, 0.5f, 0);
    sampled("edges", ZERO_, -0.375f, 1.75f, 0.25f, 0);
    sampled("far", ZERO_, 0.0625f, 2.75f, 0.5625f, 0);
    sampled("ramp", RAMP_, 0.0f, 1.0f, 0, -0.25f);
    sampled("level_near", LEVEL_, 0.0f, 0.5f, 0.5f, 0);
    sampled("level_far", LEVEL_, 0.0f, 2.75f, 0.5f, 0);
}

static void chosen(const char *name, DWORD filter, DWORD address) {
    DWORD answer = 0;
    void *made = sampler_of(filter, address, 1, 1, &answer);
    line(name, answer);
    if (made == NULL) {
        return;
    }
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SAMPLERS)(context, 0, 1, &made);
    sampled("larger", TAKE_, 0.0625f, 0.375f, 0, 0);
    sampled("edges", TAKE_, -0.375f, 1.75f, 0, 0);
    sampled("far", TAKE_, 0.0625f, 2.75f, 0, 0);
}

void entry(void) {
    static const ELEMENT ELEMENTS[] = {{"POSITION", 0, FLOATS, 0, 0, 0, 0}, {"TEXCOORD", 0, FLOATS, 0, 16, 0, 0}, {"TEXCOORD", 1, FLOATS, 0, 32, 0, 0}};
    void *vs = NULL, *own = NULL, *code, *singles, *halves, *bytes;
    DWORD size, at, func;
    HANDLE module;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11compare: start\r\n");
    open_paint();
    module = LoadLibraryA("d3dcompiler_47.dll");
    compile = (COMPILE)GetProcAddress(module, "D3DCompile");
    code = build("vs", "vs_4_0", &size);
    must("vs", DEV(MAKE_SHADER, DEVICE3_CREATE_VERTEX_SHADER)(device, code, size, NULL, &vs));
    must("layout", DEV(MAKE_LAYOUT, DEVICE3_CREATE_INPUT_LAYOUT)(device, ELEMENTS, 3, code, size, &own));
    CTX(ONE_CALL, CONTEXT2_IA_SET_INPUT_LAYOUT)(context, own);
    CTX(SHADER_CALL, CONTEXT2_VS_SET_SHADER)(context, vs, NULL, 0);
    for (at = 0; at < SHADERS; at++) {
        code = build(ENTRIES[at], "ps_4_0", &size);
        must("ps", DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, code, size, NULL, &shaders[at]));
    }
    into = target(8, 8, SMALL_REAL);
    singles = mipped(SMALL_REAL);
    halves = mipped(56);
    bytes = mipped(BYTES);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &singles);
    for (func = 1; func <= 8; func++) {
        compared("point", 0x80, 3, 1, func);
    }
    compared("linear", 0x94, 3, 1, 4);
    compared("linear", 0x94, 3, 1, 2);
    compared("linear_wrap", 0x94, 1, 1, 4);
    compared("linear_mirror", 0x94, 2, 1, 4);
    compared("linear_border", 0x94, 4, 1, 4);
    compared("mag_only", 0x84, 3, 1, 4);
    compared("min_only", 0x90, 3, 1, 4);
    compared("mip_linear", 0x95, 3, 1, 4);
    compared("point_mip_linear", 0x81, 3, 1, 4);
    compared("anisotropic", 0xD5, 3, 4, 4);
    slanted("compare_aniso", 0xD5, 2, LEVEL_, 0.5f);
    slanted("compare_aniso", 0xD5, 4, LEVEL_, 0.5f);
    slanted("compare_aniso", 0xD5, 16, LEVEL_, 0.5f);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &halves);
    compared("unorm16_point", 0x80, 3, 1, 4);
    compared("unorm16_linear", 0x94, 3, 1, 4);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &bytes);
    chosen("minimum_point", 0x100, 3);
    chosen("minimum_linear", 0x115, 3);
    chosen("maximum_linear", 0x195, 3);
    chosen("minimum_linear_border", 0x115, 4);
    chosen("maximum_anisotropic", 0x1D5, 3);
    slanted("minimum_aniso", 0x155, 4, TAKE_, 0);
    slanted("maximum_aniso", 0x1D5, 16, TAKE_, 0);
    put("d3d11compare: end\r\n");
    ExitProcess(42);
}
