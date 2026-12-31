/*
 * Direct3D 11 の影の作り方の答え: 型の無いテクスチャを深さの面として描き (描く先も画素の段も無し)、後でシェーダーの資源として読む。
 * 深さの形は D32_FLOAT・D24_UNORM_S8・D16_UNORM・D32_FLOAT_S8X24。装置は「Microsoft Basic Render Driver」。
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
    "Texture2D<float> depth; SamplerComparisonState compare; SamplerState plain;\n"
    "float4 take_(O o) : SV_Target { return depth.Sample(plain, o.a.xy); }\n"
    "float4 cmp_(O o) : SV_Target { return depth.SampleCmpLevelZero(compare, o.a.xy, o.a.z); }\n";

typedef struct {
    const char *name;
    DWORD typeless, depth, view;
} FORMATS;

static const FORMATS FORMATS_OF[] = {{"d32", 39, 40, 41}, {"d24", 44, 45, 46}, {"d16", 53, 55, 56}, {"d32s8", 19, 20, 21}};

static COMPILE compile;
static void *take, *compared, *point, *linear;
static TARGET into;

static void *build(const char *entry, const char *target, DWORD *size) {
    void *code = NULL, *errors = NULL;
    must("compile", compile(SOURCE, sizeof SOURCE - 1, NULL, NULL, NULL, entry, target, 0, 0, &code, &errors));
    *size = SLOT(BLOB_SIZE, code, 4)(code);
    return SLOT(BLOB_DATA, code, 3)(code);
}

static void *sampler_of(DWORD filter, DWORD func) {
    DWORD desc[13] = {filter, 3, 3, 3, 0, 1, func, 0, 0, 0, 0, 0, 0x7F7FFFFF};
    void *made = NULL;
    must("sampler", DEV(MAKE, DEVICE3_CREATE_SAMPLER_STATE)(device, desc, &made));
    return made;
}

/* 8×8 の全面を覆い、左上・右上・左下・右下の深さが a・b・c・d の二つの三角形。 */
static void ramp(float a, float b, float c, float d) {
    corner(0, -1, 1, a, 1, 0, 0, 0, 0);
    corner(1, 1, 1, b, 1, 1, 0, 0, 0);
    corner(2, -1, -1, c, 1, 0, 1, 0, 0);
    corner(3, -1, -1, c, 1, 0, 1, 0, 0);
    corner(4, 1, 1, b, 1, 1, 0, 0, 0);
    corner(5, 1, -1, d, 1, 1, 1, 0, 0);
    draw(6);
}

static void read_back(const char *name, void *memory, DWORD typeless) {
    TEXTURE2 desc = {8, 8, 1, 1, typeless, 1, 0, USAGE_DEFAULT, 0, 0, 0};
    TEXTURE2 copy = desc;
    MAPPED mapped;
    DWORD x, y, words = typeless == 19 ? 16 : typeless == 53 ? 4 : 8;
    void *read;
    copy.usage = USAGE_STAGING;
    copy.cpu = CPU_READ;
    read = texture(&copy, NULL);
    CTX(PAIR_CALL, CONTEXT2_COPY_RESOURCE)(context, read, memory);
    must("map", CTX(MAP_CALL, CONTEXT2_MAP)(context, read, 0, 1, 0, &mapped));
    put(name);
    put_value("row", mapped.row);
    for (y = 0; y < 8; y += 3) {
        const DWORD *row = (const DWORD *)((const unsigned char *)mapped.data + y * mapped.row);
        put("\r\n ");
        for (x = 0; x < words; x++) {
            put(" ");
            put_hex(row[x]);
        }
    }
    done();
    CTX(UNMAP_CALL, CONTEXT2_UNMAP)(context, read, 0);
    release(read);
}

/* 影の面を `sampled` にして、色の面に `shader` を描く。 */
static void looked(const char *name, void *shader, void *srv, void *sampler, float reference) {
    float view[6] = {0, 0, 8, 8, 0, 1};
    CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 1, &into.view, NULL);
    CTX(RECTS_CALL, CONTEXT2_RS_SET_VIEWPORTS)(context, 1, view);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &srv);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SAMPLERS)(context, 0, 1, &sampler);
    use(shader);
    {
        float color[4] = {9, 9, 9, 9};
        CTX(CLEAR_COLOR, CONTEXT2_CLEAR_RENDER_TARGET_VIEW)(context, into.view, color);
    }
    whole(0.5f, 0, 0, 1, 1, reference, 0);
    show(name, &into, 1);
    {
        void *none = NULL;
        CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &none);
    }
}

static void shadow(const FORMATS *of) {
    TEXTURE2 desc = {8, 8, 1, 1, of->typeless, 1, 0, USAGE_DEFAULT, BIND_DSV | BIND_SRV, 0, 0};
    DWORD dsv_desc[6] = {of->depth, 3, 0, 0, 0, 0};
    DWORD srv_desc[6] = {of->view, 4, 0, 1, 0, 0};
    void *memory, *dsv = NULL, *srv = NULL, *none = NULL;
    float view[6] = {0, 0, 8, 8, 0, 1};
    memory = texture(&desc, NULL);
    must("dsv", DEV(MAKE_VIEW, DEVICE3_CREATE_DEPTH_STENCIL_VIEW)(device, memory, dsv_desc, &dsv));
    must("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, memory, srv_desc, &srv));
    put(of->name);
    done();
    CTX(CLEAR_DEPTH, CONTEXT2_CLEAR_DEPTH_STENCIL_VIEW)(context, dsv, 3, 0.75f, 0);
    CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 0, NULL, dsv);
    CTX(RECTS_CALL, CONTEXT2_RS_SET_VIEWPORTS)(context, 1, view);
    use(none);
    read_back("cleared", memory, of->typeless);
    ramp(0.25f, 0.5f, 0.6f, 1.0f);
    read_back("drawn", memory, of->typeless);
    /* 奥の面は深さの試験で隠れる。手前の面は書く。 */
    ramp(0.9f, 0.9f, 0.1f, 0.1f);
    read_back("tested", memory, of->typeless);
    looked("take", take, srv, point, 0);
    looked("linear", take, srv, linear, 0);
    looked("cmp_point", compared, srv, sampler_of(0x80, 2), 0.4f);
    looked("cmp_linear", compared, srv, sampler_of(0x94, 4), 0.6f);
    looked("cmp_equal", compared, srv, sampler_of(0x80, 3), 0.75f);
    release(dsv);
    release(srv);
    release(memory);
}

void entry(void) {
    static const ELEMENT ELEMENTS[] = {{"POSITION", 0, FLOATS, 0, 0, 0, 0}, {"TEXCOORD", 0, FLOATS, 0, 16, 0, 0}, {"TEXCOORD", 1, FLOATS, 0, 32, 0, 0}};
    void *vs = NULL, *own = NULL, *code;
    DWORD size, at;
    HANDLE module;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11shadow: start\r\n");
    open_paint();
    module = LoadLibraryA("d3dcompiler_47.dll");
    compile = (COMPILE)GetProcAddress(module, "D3DCompile");
    code = build("vs", "vs_4_0", &size);
    must("vs", DEV(MAKE_SHADER, DEVICE3_CREATE_VERTEX_SHADER)(device, code, size, NULL, &vs));
    must("layout", DEV(MAKE_LAYOUT, DEVICE3_CREATE_INPUT_LAYOUT)(device, ELEMENTS, 3, code, size, &own));
    CTX(ONE_CALL, CONTEXT2_IA_SET_INPUT_LAYOUT)(context, own);
    CTX(SHADER_CALL, CONTEXT2_VS_SET_SHADER)(context, vs, NULL, 0);
    code = build("take_", "ps_4_0", &size);
    must("take", DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, code, size, NULL, &take));
    code = build("cmp_", "ps_4_0", &size);
    must("cmp", DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, code, size, NULL, &compared));
    into = target(8, 8, SMALL_REAL);
    point = sampler_of(0, 1);
    linear = sampler_of(0x15, 1);
    for (at = 0; at < sizeof FORMATS_OF / sizeof FORMATS_OF[0]; at++) {
        shadow(&FORMATS_OF[at]);
    }
    put("d3d11shadow: end\r\n");
    ExitProcess(42);
}
