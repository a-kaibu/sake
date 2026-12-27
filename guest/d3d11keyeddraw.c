/* Direct3D 11 の錠付きのテクスチャを、錠を持たないまま描画で読み書きしたときの答え。 */
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD more, void **code, void **errors);
typedef void *(WINAPI *BLOB_DATA)(void *blob);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);

static const char SOURCE[] =
    "Texture2D from : register(t0);\n"
    "float4 ps(float4 p : SV_Position) : SV_Target { return from.Load(int3(p.xy, 0)) + float4(0.25, 0.25, 0.25, 0.25); }\n"
    "float4 flat_ps() : SV_Target { return float4(1, 2, 3, 4); }\n";

static COMPILE compile;

static void *build(const char *entry, const char *target, DWORD *size) {
    void *code = NULL, *errors = NULL;
    must("compile", compile(SOURCE, sizeof SOURCE - 1, NULL, NULL, NULL, entry, target, 0, 0, &code, &errors));
    *size = SLOT(BLOB_SIZE, code, 4)(code);
    return SLOT(BLOB_DATA, code, 3)(code);
}

static const IID IID_KEYED = {0x9d8e1289, 0xd7b3, 0x465f, {0x81, 0x26, 0x25, 0x0e, 0x34, 0x9a, 0xf8, 0x5d}};

typedef DWORD(WINAPI *ACQUIRE)(void *mutex, DWORD low, DWORD high, DWORD wait);
typedef DWORD(WINAPI *RELEASE_KEY)(void *mutex, DWORD low, DWORD high);

typedef void(WINAPI *GET_VIEWS)(void *context, DWORD first, DWORD many, void **views);
typedef void(WINAPI *GET_TARGETS)(void *context, DWORD many, void **targets, void **depth);

/* 結ばれている画素の段の読む口と、描く先があるか。 */
static void bound(const char *name) {
    void *view = NULL, *target_view = NULL;
    CTX(GET_VIEWS, CONTEXT2_PS_GET_SHADER_RESOURCES)(context, 0, 1, &view);
    CTX(GET_TARGETS, CONTEXT2_OM_GET_RENDER_TARGETS)(context, 1, &target_view, NULL);
    put(name);
    put_value("srv", view != NULL);
    put_value("rtv", target_view != NULL);
    put("\r\n");
    if (view != NULL) {
        release(view);
    }
    if (target_view != NULL) {
        release(target_view);
    }
}

typedef void(WINAPI *CLEAR_DEPTH_CALL)(void *context, void *view, DWORD flags, float depth, DWORD stencil);
typedef void(WINAPI *RESOLVE)(void *context, void *into, DWORD into_part, void *from, DWORD from_part, DWORD format);

/* 錠を持たない深度の板を結んだ描画と、持たない多標本の面からの解き。 */
static void deep_and_resolve(void *flat) {
    TEXTURE2 keyed_depth = {4, 4, 1, 1, DEEP, 1, 0, USAGE_DEFAULT, BIND_DSV, 0, 0x100};
    TEXTURE2 depth_read = {4, 4, 1, 1, DEEP, 1, 0, USAGE_DEFAULT, 0, 0, 0};
    TEXTURE2 samples = {4, 4, 1, 1, BYTES, 4, 0, USAGE_DEFAULT, BIND_RTV, 0, 0x100};
    TEXTURE2 resolved = {4, 4, 1, 1, BYTES, 1, 0, USAGE_DEFAULT, BIND_RTV, 0, 0};
    float view[6] = {0, 0, 4, 4, 0, 1}, color[4] = {1, 1, 1, 1}, other[4] = {0, 0, 0, 0};
    void *memory, *mutex = NULL, *deep = NULL, *many, *many_mutex = NULL, *many_view = NULL, *one, *one_view = NULL;
    TARGET into = target(4, 4, FLOATS);
    memory = texture(&keyed_depth, NULL);
    must("depth.mutex", SLOT(QUERY, memory, QUERY_INTERFACE)(memory, &IID_KEYED, &mutex));
    must("depth.view", DEV(MAKE_VIEW, DEVICE3_CREATE_DEPTH_STENCIL_VIEW)(device, memory, NULL, &deep));
    must("acquire", SLOT(ACQUIRE, mutex, 8)(mutex, 0, 0, 0));
    CTX(CLEAR_DEPTH_CALL, CONTEXT2_CLEAR_DEPTH_STENCIL_VIEW)(context, deep, 3, 0.25f, 2);
    must("release", SLOT(RELEASE_KEY, mutex, 9)(mutex, 0, 0));
    CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 1, &into.view, deep);
    CTX(RECTS_CALL, CONTEXT2_RS_SET_VIEWPORTS)(context, 1, view);
    CTX(CLEAR_COLOR, CONTEXT2_CLEAR_RENDER_TARGET_VIEW)(context, into.view, other);
    use(flat);
    whole(0.5f, 0, 0, 1, 1, 0, 0);
    show("depth.unheld.color", &into, 1);
    must("acquire", SLOT(ACQUIRE, mutex, 8)(mutex, 0, 0, 0));
    show_memory("depth.unheld.kept", memory, &depth_read, 1);
    must("release", SLOT(RELEASE_KEY, mutex, 9)(mutex, 0, 0));

    many = texture(&samples, NULL);
    must("many.mutex", SLOT(QUERY, many, QUERY_INTERFACE)(many, &IID_KEYED, &many_mutex));
    must("many.view", DEV(MAKE_VIEW, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, many, NULL, &many_view));
    one = texture(&resolved, NULL);
    must("one.view", DEV(MAKE_VIEW, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, one, NULL, &one_view));
    must("acquire", SLOT(ACQUIRE, many_mutex, 8)(many_mutex, 0, 0, 0));
    CTX(CLEAR_COLOR, CONTEXT2_CLEAR_RENDER_TARGET_VIEW)(context, many_view, color);
    must("release", SLOT(RELEASE_KEY, many_mutex, 9)(many_mutex, 0, 0));
    CTX(CLEAR_COLOR, CONTEXT2_CLEAR_RENDER_TARGET_VIEW)(context, one_view, other);
    CTX(RESOLVE, CONTEXT2_RESOLVE_SUBRESOURCE)(context, one, 0, many, 0, BYTES);
    show_memory("resolve.unheld", one, &resolved, 1);
    must("acquire", SLOT(ACQUIRE, many_mutex, 8)(many_mutex, 0, 0, 0));
    CTX(RESOLVE, CONTEXT2_RESOLVE_SUBRESOURCE)(context, one, 0, many, 0, BYTES);
    show_memory("resolve.held", one, &resolved, 1);
}

void entry(void) {
    static const float SEED[4 * 4 * 4] = {5, 5, 5, 5, 6, 6, 6, 6};
    INITIAL initial = {SEED, 64, 0};
    TEXTURE2 keyed = {4, 4, 1, 1, FLOATS, 1, 0, USAGE_DEFAULT, BIND_RTV | BIND_SRV, 0, 0x100};
    void *memory, *mutex = NULL, *read = NULL, *write = NULL, *sampling, *flat, *code, *none = NULL;
    TARGET into;
    TEXTURE2 open_desc;
    float view[6] = {0, 0, 4, 4, 0, 1};
    DWORD size;
    HANDLE module;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_paint();
    module = LoadLibraryA("d3dcompiler_47.dll");
    compile = (COMPILE)GetProcAddress(module, "D3DCompile");
    code = build("ps", "ps_4_0", &size);
    must("ps", DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, code, size, NULL, &sampling));
    code = build("flat_ps", "ps_4_0", &size);
    must("flat", DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, code, size, NULL, &flat));
    open_desc = keyed;
    open_desc.misc = 0;
    memory = texture(&keyed, &initial);
    must("mutex", SLOT(QUERY, memory, QUERY_INTERFACE)(memory, &IID_KEYED, &mutex));
    must("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, memory, NULL, &read));
    must("rtv", DEV(MAKE_VIEW, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, memory, NULL, &write));

    into = target(4, 4, FLOATS);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &read);
    bound("srv.unheld.first");
    use(sampling);
    clear(&into, 9, 9, 9, 9);
    whole(0.5f, 0, 0, 1, 1, 0, 0);
    show("sample.unheld", &into, 1);
    must("acquire", SLOT(ACQUIRE, mutex, 8)(mutex, 0, 0, 0));
    clear(&into, 9, 9, 9, 9);
    whole(0.5f, 0, 0, 1, 1, 0, 0);
    show("sample.held", &into, 1);
    must("release", SLOT(RELEASE_KEY, mutex, 9)(mutex, 0, 0));

    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &none);
    CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 1, &write, NULL);
    bound("rtv.unheld");
    CTX(RECTS_CALL, CONTEXT2_RS_SET_VIEWPORTS)(context, 1, view);
    use(flat);
    put("target.unheld.draw");
    done();
    whole(0.5f, 0, 0, 1, 1, 0, 0);
    put("target.unheld.drawn");
    done();
    must("acquire", SLOT(ACQUIRE, mutex, 8)(mutex, 0, 0, 0));
    show_memory("target.kept", memory, &open_desc, 1);
    whole(0.5f, 0, 0, 1, 1, 0, 0);
    show_memory("target.held", memory, &open_desc, 1);
    CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 1, &write, NULL);
    bound("rtv.held");
    whole(0.5f, 0, 0, 1, 1, 0, 0);
    show_memory("target.rebound", memory, &open_desc, 1);
    must("release", SLOT(RELEASE_KEY, mutex, 9)(mutex, 0, 0));
    bound("rtv.released");
    use(sampling);
    whole(0.5f, 0, 0, 1, 1, 0, 0);
    must("acquire", SLOT(ACQUIRE, mutex, 8)(mutex, 0, 0, 0));
    show_memory("target.released.draw", memory, &open_desc, 1);

    /* 持ったまま結び、返してから読む。 */
    CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 0, NULL, NULL);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &read);
    into = target(4, 4, FLOATS);
    clear(&into, 9, 9, 9, 9);
    whole(0.5f, 0, 0, 1, 1, 0, 0);
    show("sample.bound.held", &into, 1);
    must("release", SLOT(RELEASE_KEY, mutex, 9)(mutex, 0, 0));
    bound("srv.released");
    clear(&into, 9, 9, 9, 9);
    whole(0.5f, 0, 0, 1, 1, 0, 0);
    show("sample.released", &into, 1);
    must("acquire", SLOT(ACQUIRE, mutex, 8)(mutex, 0, 0, 0));
    bound("srv.again");
    clear(&into, 9, 9, 9, 9);
    whole(0.5f, 0, 0, 1, 1, 0, 0);
    show("sample.again", &into, 1);
    must("release", SLOT(RELEASE_KEY, mutex, 9)(mutex, 0, 0));
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &none);
    bound("srv.unbound");
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &read);
    bound("srv.unheld");
    must("acquire", SLOT(ACQUIRE, mutex, 8)(mutex, 0, 0, 0));
    bound("srv.acquired");
    deep_and_resolve(flat);
    put("d3d11keyeddraw: end\r\n");
    ExitProcess(42);
}
