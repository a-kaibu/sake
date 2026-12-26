/*
 * Direct3D 11 の nointerpolation の画素の入力の答え: 三角形の並び・帯・手前で切れる三角形・裏向き・遠近のある
 * 三角形で、どの頂点の値がそのままの語で画素に届くか。
 */
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD more, void **code, void **errors);
typedef void *(WINAPI *BLOB_DATA)(void *blob);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);

static const char SOURCE[] =
    "struct O { float4 pos : SV_Position; nointerpolation float4 c : COLOR; nointerpolation uint n : NUMBER; float s : SMOOTH; };\n"
    "O vs(float4 p : POSITION, float4 d : DATA, uint v : SV_VertexID) {\n"
    "    O o; o.pos = p; o.c = d; o.n = (v << 30) | (v + 1); o.s = d.x; return o; }\n"
    "float4 ps(O o) : SV_Target { return float4(o.c.y, asfloat(o.n), o.s, o.c.w); }\n";

static COMPILE compile;

static void *build(const char *entry, const char *target, DWORD *size) {
    void *code = NULL, *errors = NULL;
    must("compile", compile(SOURCE, sizeof SOURCE - 1, NULL, NULL, NULL, entry, target, 0, 0, &code, &errors));
    *size = SLOT(BLOB_SIZE, code, 4)(code);
    return SLOT(BLOB_DATA, code, 3)(code);
}

static TARGET into;

static void put_at(DWORD at, float x, float y, float z, float w) {
    float base = (float)(at + 1);
    corner(at, x * w, y * w, z * w, w, base, base * 10.0f, base * 100.0f, base * 1000.0f);
}

static void paint(const char *name, DWORD many) {
    clear(&into, 0, 0, 0, 0);
    draw(many);
    show(name, &into, 1);
}

void entry(void) {
    static const ELEMENT ELEMENTS[2] = {{"POSITION", 0, FLOATS, 0, 0, 0, 0}, {"DATA", 0, FLOATS, 0, 16, 0, 0}};
    static const DWORD RASTER[10] = {3, 1, 0, 0, 0, 0, 1, 0, 0, 0};
    void *vs = NULL, *ps = NULL, *own = NULL, *code;
    DWORD size;
    HANDLE module;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_paint();
    module = LoadLibraryA("d3dcompiler_47.dll");
    compile = (COMPILE)GetProcAddress(module, "D3DCompile");
    code = build("vs", "vs_4_0", &size);
    must("vs", DEV(MAKE_SHADER, DEVICE3_CREATE_VERTEX_SHADER)(device, code, size, NULL, &vs));
    must("layout", DEV(MAKE_LAYOUT, DEVICE3_CREATE_INPUT_LAYOUT)(device, ELEMENTS, 2, code, size, &own));
    code = build("ps", "ps_4_0", &size);
    must("ps", DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, code, size, NULL, &ps));
    CTX(ONE_CALL, CONTEXT2_IA_SET_INPUT_LAYOUT)(context, own);
    CTX(SHADER_CALL, CONTEXT2_VS_SET_SHADER)(context, vs, NULL, 0);
    CTX(ONE_CALL, CONTEXT2_RS_SET_STATE)(context, state(DEVICE3_CREATE_RASTERIZER_STATE, RASTER));
    use(ps);
    into = target(4, 4, FLOATS);
    put_at(0, -1, 1, 0.5f, 1);
    put_at(1, 1, 1, 0.5f, 1);
    put_at(2, -1, -1, 0.5f, 1);
    put_at(3, -1, -1, 0.5f, 1);
    put_at(4, 1, 1, 0.5f, 1);
    put_at(5, 1, -1, 0.5f, 1);
    paint("list", 6);
    /* 裏向き (反時計回り)。 */
    put_at(1, -1, -1, 0.5f, 1);
    put_at(2, 1, 1, 0.5f, 1);
    paint("counter", 6);
    /* 一つ目の三角形の初めの頂点が手前の外。 */
    put_at(0, -1, 1, -0.5f, 1);
    put_at(1, 1, 1, 0.5f, 1);
    put_at(2, -1, -1, 0.5f, 1);
    paint("clipped", 6);
    /* w の違う頂点。 */
    put_at(0, -1, 1, 0.5f, 1);
    put_at(1, 1, 1, 0.5f, 2);
    put_at(2, -1, -1, 0.5f, 4);
    paint("perspective", 6);
    CTX(NUMBER_CALL, CONTEXT2_IA_SET_PRIMITIVE_TOPOLOGY)(context, 5);
    put_at(0, -1, 1, 0.5f, 1);
    put_at(1, -0.5f, -1, 0.5f, 1);
    put_at(2, 0, 1, 0.5f, 1);
    put_at(3, 0.5f, -1, 0.5f, 1);
    put_at(4, 1, 1, 0.5f, 1);
    paint("strip", 5);
    ExitProcess(42);
}
