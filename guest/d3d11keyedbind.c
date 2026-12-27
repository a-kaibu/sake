/* Direct3D 11 の錠付きの資源を、どの口に結べて、錠を返すとどこから外れるか。 */
#include "d3d11paint.h"

static const IID IID_KEYED = {0x9d8e1289, 0xd7b3, 0x465f, {0x81, 0x26, 0x25, 0x0e, 0x34, 0x9a, 0xf8, 0x5d}};

typedef DWORD(WINAPI *ACQUIRE)(void *mutex, DWORD low, DWORD high, DWORD wait);
typedef DWORD(WINAPI *RELEASE_KEY)(void *mutex, DWORD low, DWORD high);
typedef void(WINAPI *SET_UAVS)(void *context, DWORD first, DWORD many, void **views, const DWORD *counts);
typedef void(WINAPI *OM_BOTH)(void *context, DWORD targets, void **rtvs, void *dsv, DWORD first, DWORD many, void **uavs, const DWORD *counts);
typedef void(WINAPI *SO_SET)(void *context, DWORD many, void **buffers, const DWORD *offsets);
typedef void(WINAPI *GET_SLOTS)(void *context, DWORD first, DWORD many, void **objects);
typedef void(WINAPI *GET_VERTICES)(void *context, DWORD first, DWORD many, void **objects, DWORD *strides, DWORD *offsets);
typedef void(WINAPI *GET_INDICES)(void *context, void **object, DWORD *format, DWORD *offset);
typedef void(WINAPI *GET_TARGETS)(void *context, DWORD many, void **targets, void **depth);
typedef void(WINAPI *GET_BOTH)(void *context, DWORD targets, void **rtvs, void **dsv, DWORD first, DWORD many, void **uavs);
typedef void(WINAPI *GET_SO)(void *context, DWORD many, void **buffers);
typedef void(WINAPI *CLEAR_UINT)(void *context, void *view, const DWORD *values);
typedef void(WINAPI *MIPS)(void *context, void *view);
typedef void(WINAPI *RESOLVE)(void *context, void *into, DWORD into_part, void *from, DWORD from_part, DWORD format);

static void *vertex_buffer, *index_buffer, *constant_buffer, *stream_buffer;
static void *uav_buffer, *uav_view, *texture_memory, *srv, *rtv, *om_uav;
static void *depth_memory, *dsv;
static void *mutexes[8];
static DWORD locks;

static void *locked(const char *name, void *object) {
    void *mutex = NULL;
    put(name);
    put_value("hr", SLOT(QUERY, object, QUERY_INTERFACE)(object, &IID_KEYED, &mutex));
    put("\r\n");
    mutexes[locks++] = mutex;
    return object;
}

static void *keyed_buffer(const char *name, DWORD bind, DWORD misc) {
    DWORD desc[6] = {64, USAGE_DEFAULT, bind, 0, misc | 0x100, 0};
    void *made = NULL;
    put(name);
    put_value("create", DEV(MAKE_DATA, DEVICE3_CREATE_BUFFER)(device, desc, NULL, &made));
    put("\r\n");
    return made == NULL ? NULL : locked(name, made);
}

static void all(int take) {
    DWORD i;
    for (i = 0; i < locks; i++) {
        if (mutexes[i] == NULL) {
            continue;
        }
        if (take) {
            line("acquire", SLOT(ACQUIRE, mutexes[i], 8)(mutexes[i], 0, 0, 0));
        } else {
            line("release", SLOT(RELEASE_KEY, mutexes[i], 9)(mutexes[i], 0, 0));
        }
    }
}

/* 持たない書く口を結ぶ呼び出しは WARP が返らないので、`writes` は持っているときだけ真にする。 */
static void bind(int writes) {
    static const DWORD STRIDE = 16, START = 0;
    static void *none_targets[1];
    put("set.ia_set_vertex_buffers");
    done();
    CTX(VERTICES_CALL, CONTEXT2_IA_SET_VERTEX_BUFFERS)(context, 0, 1, &vertex_buffer, &STRIDE, &START);
    put("set.ia_set_index_buffer");
    done();
    CTX(INDICES_CALL, CONTEXT2_IA_SET_INDEX_BUFFER)(context, index_buffer, 42, 0);
    put("set.vs_set_constant_buffers");
    done();
    CTX(SLOTS_CALL, CONTEXT2_VS_SET_CONSTANT_BUFFERS)(context, 0, 1, &constant_buffer);
    put("set.ps_set_shader_resources");
    done();
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &srv);
    put("set.cs_set_shader_resources");
    done();
    CTX(SLOTS_CALL, CONTEXT2_CS_SET_SHADER_RESOURCES)(context, 0, 1, &srv);
    if (writes) {
        put("set.cs_set_unordered_access_views");
        done();
        CTX(SET_UAVS, CONTEXT2_CS_SET_UNORDERED_ACCESS_VIEWS)(context, 0, 1, &uav_view, NULL);
        put("set.om_set_render_targets_and_unordered_access_views");
        done();
        CTX(OM_BOTH, CONTEXT2_OM_SET_RENDER_TARGETS_AND_UNORDERED_ACCESS_VIEWS)(context, 1, &rtv, dsv, 1, 1, &om_uav, NULL);
    } else {
        CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 1, &rtv, dsv);
    }
    put("set.so_set_targets");
    done();
    CTX(SO_SET, CONTEXT2_SO_SET_TARGETS)(context, 1, &stream_buffer, &START);
    (void)none_targets;
}

static void seen(const char *name, void *object) {
    put_value(name, object != NULL);
    if (object != NULL) {
        release(object);
    }
}

static void look_bound(const char *name) {
    void *vb = NULL, *ib = NULL, *cb = NULL, *ps = NULL, *cs = NULL, *uav = NULL, *target_view = NULL, *depth = NULL, *merged = NULL, *so = NULL;
    DWORD stride = 0, offset = 0, format = 0;
    CTX(GET_VERTICES, CONTEXT2_IA_GET_VERTEX_BUFFERS)(context, 0, 1, &vb, &stride, &offset);
    CTX(GET_INDICES, CONTEXT2_IA_GET_INDEX_BUFFER)(context, &ib, &format, &offset);
    CTX(GET_SLOTS, CONTEXT2_VS_GET_CONSTANT_BUFFERS)(context, 0, 1, &cb);
    CTX(GET_SLOTS, CONTEXT2_PS_GET_SHADER_RESOURCES)(context, 0, 1, &ps);
    CTX(GET_SLOTS, CONTEXT2_CS_GET_SHADER_RESOURCES)(context, 0, 1, &cs);
    CTX(GET_SLOTS, CONTEXT2_CS_GET_UNORDERED_ACCESS_VIEWS)(context, 0, 1, &uav);
    CTX(GET_BOTH, CONTEXT2_OM_GET_RENDER_TARGETS_AND_UNORDERED_ACCESS_VIEWS)(context, 1, &target_view, &depth, 1, 1, &merged);
    CTX(GET_SO, CONTEXT2_SO_GET_TARGETS)(context, 1, &so);
    put(name);
    seen("vb", vb);
    seen("stride", stride == 0 ? NULL : (void *)0);
    put_value("strideis", stride);
    seen("ib", ib);
    put_value("format", format);
    seen("cb", cb);
    seen("ps", ps);
    seen("cs", cs);
    seen("uav", uav);
    seen("rtv", target_view);
    seen("dsv", depth);
    seen("omuav", merged);
    seen("so", so);
    put("\r\n");
}

typedef void(WINAPI *CLEAR_DEPTH_CALL)(void *context, void *view, DWORD flags, float depth, DWORD stencil);

/* `from` を `into` (段の資源) へ写し、段 `level` の初めの 4 語を書く。 */
static void words(const char *name, void *into, void *from, DWORD level) {
    MAPPED mapped = {NULL, 0, 0};
    CTX(PAIR_CALL, CONTEXT2_COPY_RESOURCE)(context, into, from);
    line("map", CTX(MAP_CALL, CONTEXT2_MAP)(context, into, level, 1, 0, &mapped));
    put(name);
    put_words((const DWORD *)mapped.data, 4);
    put("\r\n");
    CTX(UNMAP_CALL, CONTEXT2_UNMAP)(context, into, level);
}

/* 持たない資源への消す命令・段を作る命令・解く命令。 */
static void commands(void) {
    static const DWORD SEVEN[4] = {7, 7, 7, 7};
    static const DWORD READ[6] = {64, USAGE_STAGING, 0, CPU_READ, 0, 0};
    TEXTURE2 stage = {4, 4, 0, 1, FLOATS, 1, 0, USAGE_STAGING, 0, CPU_READ, 0};
    TEXTURE2 deep = {4, 4, 1, 1, DEEP, 1, 0, USAGE_STAGING, 0, CPU_READ, 0};
    TEXTURE2 many = {4, 4, 1, 1, BYTES, 4, 0, USAGE_DEFAULT, BIND_RTV, 0, 0x100};
    void *buffer_read = NULL, *stage_read, *deep_read, *multi = NULL;
    static float level[4 * 4 * 4];
    DWORD i;
    must("staging", DEV(MAKE_DATA, DEVICE3_CREATE_BUFFER)(device, READ, NULL, &buffer_read));
    stage_read = texture(&stage, NULL);
    deep_read = texture(&deep, NULL);
    put("multi");
    put_value("create", DEV(MAKE_DATA, DEVICE3_CREATE_TEXTURE_2D)(device, &many, NULL, &multi));
    put("\r\n");

    for (i = 0; i < 64; i++) {
        level[i] = 8.0f;
    }
    all(1);
    CTX(UPDATE_CALL, CONTEXT2_UPDATE_SUBRESOURCE)(context, texture_memory, 0, NULL, level, 64, 0);
    CTX(CLEAR_DEPTH_CALL, CONTEXT2_CLEAR_DEPTH_STENCIL_VIEW)(context, dsv, 3, 0.5f, 3);
    all(0);
    CTX(CLEAR_UINT, CONTEXT2_CLEAR_UNORDERED_ACCESS_VIEW_UINT)(context, uav_view, SEVEN);
    CTX(CLEAR_DEPTH_CALL, CONTEXT2_CLEAR_DEPTH_STENCIL_VIEW)(context, dsv, 3, 1.0f, 9);
    CTX(MIPS, CONTEXT2_GENERATE_MIPS)(context, srv);
    all(1);
    words("uav.cleared", buffer_read, uav_buffer, 0);
    words("depth.cleared", deep_read, depth_memory, 0);
    words("mips.level1", stage_read, texture_memory, 1);
    CTX(MIPS, CONTEXT2_GENERATE_MIPS)(context, srv);
    words("mips.held", stage_read, texture_memory, 1);
}

void entry(void) {
    TEXTURE2 desc = {4, 4, 0, 1, FLOATS, 1, 0, USAGE_DEFAULT, BIND_RTV | BIND_SRV, 0, 0x101};
    TEXTURE2 depth = {4, 4, 1, 1, DEEP, 1, 0, USAGE_DEFAULT, BIND_DSV, 0, 0x100};
    DWORD uav_desc[5] = {0x2A, 1, 0, 16, 0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_device();
    vertex_buffer = keyed_buffer("vb", BIND_VB, 0);
    index_buffer = keyed_buffer("ib", BIND_IB, 0);
    constant_buffer = keyed_buffer("cb", BIND_CB, 0);
    stream_buffer = keyed_buffer("so", BIND_SO, 0);
    uav_buffer = keyed_buffer("uav", BIND_UAV, 0);
    if (uav_buffer != NULL) {
        line("uav.view", DEV(MAKE_VIEW, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW)(device, uav_buffer, uav_desc, &uav_view));
        om_uav = keyed_buffer("omuav", BIND_UAV, 0);
        if (om_uav != NULL) {
            void *made = NULL;
            line("omuav.view", DEV(MAKE_VIEW, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW)(device, om_uav, uav_desc, &made));
            om_uav = made;
        }
    }
    put("texture");
    put_value("create", DEV(MAKE_DATA, DEVICE3_CREATE_TEXTURE_2D)(device, &desc, NULL, &texture_memory));
    put("\r\n");
    if (texture_memory != NULL) {
        locked("texture", texture_memory);
        line("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, texture_memory, NULL, &srv));
        line("rtv", DEV(MAKE_VIEW, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, texture_memory, NULL, &rtv));
    }
    put("depth");
    put_value("create", DEV(MAKE_DATA, DEVICE3_CREATE_TEXTURE_2D)(device, &depth, NULL, &depth_memory));
    put("\r\n");
    if (depth_memory != NULL) {
        locked("depth", depth_memory);
        line("dsv", DEV(MAKE_VIEW, DEVICE3_CREATE_DEPTH_STENCIL_VIEW)(device, depth_memory, NULL, &dsv));
    }
    bind(0);
    look_bound("unheld");
    all(1);
    look_bound("acquired");
    bind(1);
    look_bound("held");
    all(0);
    look_bound("released");
    commands();
    put("d3d11keyedbind: end\r\n");
    ExitProcess(42);
}
