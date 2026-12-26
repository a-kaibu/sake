/*
 * Direct3D 11 のインスタンス描画の答え: DrawInstanced・DrawIndexedInstanced と間接の描画、インスタンスごとの頂点の要素
 * (段の進め方・初めのインスタンス・バッファの外)、SV_VertexID と SV_InstanceID の値。
 */
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD more, void **code, void **errors);
typedef void *(WINAPI *BLOB_DATA)(void *blob);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);
typedef void(WINAPI *INSTANCED)(void *context, DWORD vertices, DWORD instances, DWORD vertex, DWORD instance);
typedef void(WINAPI *INDEXED_INSTANCED)(void *context, DWORD indices, DWORD instances, DWORD index, LONG base, DWORD instance);
typedef void(WINAPI *INDIRECT)(void *context, void *arguments, DWORD offset);

static const char SOURCE[] =
    "struct O { float4 pos : SV_Position; nointerpolation float4 c : COLOR; };\n"
    "O vs(float2 p : POSITION, float4 d : DATA, uint v : SV_VertexID, uint i : SV_InstanceID) {\n"
    "    O o; o.pos = float4(p.x + d.x, p.y, 0, 1); o.c = float4(d.y, v, i, d.z); return o; }\n"
    "float4 ps(O o) : SV_Target { return o.c; }\n";

static COMPILE compile;

static void *build(const char *entry, const char *target, DWORD *size) {
    void *code = NULL, *errors = NULL;
    must("compile", compile(SOURCE, sizeof SOURCE - 1, NULL, NULL, NULL, entry, target, 0, 0, &code, &errors));
    *size = SLOT(BLOB_SIZE, code, 4)(code);
    return SLOT(BLOB_DATA, code, 3)(code);
}

static void *filled(DWORD size, DWORD bind, DWORD misc, const void *data) {
    DWORD desc[6] = {size, USAGE_DEFAULT, bind, 0, misc, 0};
    INITIAL initial = {data, 0, 0};
    void *made = NULL;
    must("buffer", DEV(MAKE_DATA, DEVICE3_CREATE_BUFFER)(device, desc, &initial, &made));
    return made;
}

static TARGET into;
static const float NONE[4] = {0, 0, 0, 0};

static void begin(void) { CTX(CLEAR_COLOR, CONTEXT2_CLEAR_RENDER_TARGET_VIEW)(context, into.view, NONE); }

static void end(const char *name) { show(name, &into, 1); }

void entry(void) {
    static float places[12][2];
    static float records[8][4];
    static const DWORD indices[12] = {0, 0, 0, 1, 2, 3, 4, 5, 0, 1, 2, 3};
    static const DWORD plain[4] = {6, 3, 6, 2};
    static const DWORD listed[5] = {6, 3, 2, 3, 1};
    static const float QUAD[6][2] = {{-1, 1}, {-0.75f, 1}, {-1, -1}, {-1, -1}, {-0.75f, 1}, {-0.75f, -1}};
    static const DWORD STEPS[3] = {1, 2, 0};
    static const DWORD strides[2] = {8, 16}, offsets[2] = {0, 0};
    void *both[2], *vs = NULL, *ps = NULL, *layouts[3], *index_buffer, *arguments, *listed_arguments, *code;
    DWORD size, i;
    HANDLE module;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_paint();
    module = LoadLibraryA("d3dcompiler_47.dll");
    compile = (COMPILE)GetProcAddress(module, "D3DCompile");
    code = build("vs", "vs_4_0", &size);
    must("vs", DEV(MAKE_SHADER, DEVICE3_CREATE_VERTEX_SHADER)(device, code, size, NULL, &vs));
    for (i = 0; i < 3; i++) {
        ELEMENT elements[2] = {{"POSITION", 0, 0x10, 0, 0, 0, 0}, {"DATA", 0, FLOATS, 1, 0, 1, 0}};
        elements[1].step = STEPS[i];
        layouts[i] = NULL;
        must("layout", DEV(MAKE_LAYOUT, DEVICE3_CREATE_INPUT_LAYOUT)(device, elements, 2, code, size, &layouts[i]));
    }
    code = build("ps", "ps_4_0", &size);
    must("ps", DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, code, size, NULL, &ps));
    for (i = 0; i < 12; i++) {
        places[i][0] = QUAD[i % 6][0];
        places[i][1] = QUAD[i % 6][1];
    }
    for (i = 0; i < 8; i++) {
        records[i][0] = (float)i * 0.25f;
        records[i][1] = (float)(10 + i);
        records[i][2] = (float)(100 + i);
    }
    both[0] = filled(sizeof places, BIND_VB, 0, places);
    both[1] = filled(sizeof records, BIND_VB, 0, records);
    index_buffer = filled(sizeof indices, BIND_IB, 0, indices);
    arguments = filled(sizeof plain, 0, 0x10, plain);
    listed_arguments = filled(sizeof listed, 0, 0x10, listed);
    CTX(VERTICES_CALL, CONTEXT2_IA_SET_VERTEX_BUFFERS)(context, 0, 2, both, strides, offsets);
    CTX(INDICES_CALL, CONTEXT2_IA_SET_INDEX_BUFFER)(context, index_buffer, 42, 0);
    CTX(SHADER_CALL, CONTEXT2_VS_SET_SHADER)(context, vs, NULL, 0);
    use(ps);
    into = target(8, 1, FLOATS);
    CTX(ONE_CALL, CONTEXT2_IA_SET_INPUT_LAYOUT)(context, layouts[0]);
    begin();
    CTX(INSTANCED, 21)(context, 6, 4, 0, 0);
    end("whole");
    begin();
    CTX(INSTANCED, 21)(context, 6, 3, 6, 2);
    end("start");
    begin();
    CTX(INSTANCED, 21)(context, 6, 4, 0, 6);
    end("past");
    begin();
    CTX(INSTANCED, 21)(context, 6, 0, 0, 0);
    end("none");
    begin();
    CTX(DRAW_CALL, CONTEXT2_DRAW)(context, 6, 6);
    end("plain");
    begin();
    CTX(INDEXED_INSTANCED, 20)(context, 6, 3, 2, 3, 1);
    end("indexed");
    begin();
    CTX(INDEXED_CALL, CONTEXT2_DRAW_INDEXED)(context, 6, 2, 3);
    end("listed");
    begin();
    CTX(INDIRECT, 40)(context, arguments, 0);
    end("indirect");
    begin();
    CTX(INDIRECT, 39)(context, listed_arguments, 0);
    end("indirect indexed");
    CTX(ONE_CALL, CONTEXT2_IA_SET_INPUT_LAYOUT)(context, layouts[1]);
    begin();
    CTX(INSTANCED, 21)(context, 6, 8, 0, 0);
    end("two");
    begin();
    CTX(INSTANCED, 21)(context, 6, 5, 0, 3);
    end("two from 3");
    CTX(ONE_CALL, CONTEXT2_IA_SET_INPUT_LAYOUT)(context, layouts[2]);
    begin();
    CTX(INSTANCED, 21)(context, 6, 3, 0, 2);
    end("zero");
    ExitProcess(0);
}
