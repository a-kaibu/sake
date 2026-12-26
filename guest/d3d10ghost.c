/*
 * D3D10 の装置の ID3D11DeviceContext に描く・写す・消す・問い合わせる命令を出して、中身が変わるかを D3D10 の装置から読んで確かめる。
 */
#include "d3d11.h"

IMPORT DWORD WINAPI D3D10CreateDevice(void *adapter, DWORD type, void *software, DWORD flags, DWORD sdk, void **out_device);

typedef DWORD(WINAPI *F0)(void *self);
typedef DWORD(WINAPI *F1)(void *self, DWORD a);
typedef DWORD(WINAPI *F2)(void *self, DWORD a, DWORD b);
typedef DWORD(WINAPI *F3)(void *self, DWORD a, DWORD b, DWORD c);
typedef DWORD(WINAPI *F4)(void *self, DWORD a, DWORD b, DWORD c, DWORD d);
typedef DWORD(WINAPI *F5)(void *self, DWORD a, DWORD b, DWORD c, DWORD d, DWORD e);
typedef DWORD(WINAPI *F6)(void *self, DWORD a, DWORD b, DWORD c, DWORD d, DWORD e, DWORD f);
typedef DWORD(WINAPI *F8)(void *self, DWORD a, DWORD b, DWORD c, DWORD d, DWORD e, DWORD f, DWORD g, DWORD h);
#define C0(o, s) SLOT(F0, o, s)(o)
#define C1(o, s, a) SLOT(F1, o, s)(o, (DWORD)(a))
#define C2(o, s, a, b) SLOT(F2, o, s)(o, (DWORD)(a), (DWORD)(b))
#define C3(o, s, a, b, c) SLOT(F3, o, s)(o, (DWORD)(a), (DWORD)(b), (DWORD)(c))
#define C4(o, s, a, b, c, d) SLOT(F4, o, s)(o, (DWORD)(a), (DWORD)(b), (DWORD)(c), (DWORD)(d))
#define C5(o, s, a, b, c, d, e) SLOT(F5, o, s)(o, (DWORD)(a), (DWORD)(b), (DWORD)(c), (DWORD)(d), (DWORD)(e))
#define C6(o, s, a, b, c, d, e, f) SLOT(F6, o, s)(o, (DWORD)(a), (DWORD)(b), (DWORD)(c), (DWORD)(d), (DWORD)(e), (DWORD)(f))
#define C8(o, s, a, b, c, d, e, f, g, h) SLOT(F8, o, s)(o, (DWORD)(a), (DWORD)(b), (DWORD)(c), (DWORD)(d), (DWORD)(e), (DWORD)(f), (DWORD)(g), (DWORD)(h))

typedef DWORD(WINAPI *MAKE_TEXTURE)(void *device, const DWORD *desc, const void *data, void **out);
typedef DWORD(WINAPI *MAKE_QUERY)(void *device, const DWORD *desc, void **out);

/* ID3D10Device の番号。 */
enum { D10_SET_TOPOLOGY = 18, D10_COPY_RESOURCE = 33, D10_CLEAR_RTV = 35, D10_CLEAR_DSV = 36, D10_GET_TOPOLOGY = 50 };
/* ID3D10Texture2D・ID3D10Buffer・ID3D10Query の番号。 */
enum { D10_MAP = 10, D10_UNMAP = 11, D10_BEGIN = 7, D10_END = 8, D10_GET_DATA = 9, D10_BUFFER_MAP = 10, D10_BUFFER_UNMAP = 11 };

static const IID DEVICE11 = {0xdb6f6ddb, 0xac77, 0x4e88, {0x82, 0x53, 0x81, 0x9d, 0xf9, 0xbb, 0xf1, 0x40}};
static const IID CONTEXT1 = {0xbb2c6faa, 0xb5fb, 0x4082, {0x8e, 0x6b, 0x38, 0x8b, 0x8c, 0xfa, 0x90, 0xe1}};
static const IID TEXTURE10 = {0x9b7e4c04, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}};
static const IID BUFFER10 = {0x9b7e4c02, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}};
static const IID QUERY10 = {0x9b7e4c0e, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}};

static void *d10, *d11, *ghost;
#define ONE_BITS 0x3f800000

static void *as(void *object, const IID *iid) {
    void *got = NULL;
    SLOT(QUERY, object, QUERY_INTERFACE)(object, iid, &got);
    return got;
}

static void *texture(DWORD width, DWORD mips, DWORD format, DWORD samples, DWORD usage, DWORD bind, DWORD cpu, DWORD misc) {
    DWORD desc[11] = {width, width, mips, 1, format, samples, 0, usage, bind, cpu, misc};
    void *got = NULL;
    put_value("texture", SLOT(MAKE_TEXTURE, d11, DEVICE3_CREATE_TEXTURE_2D)(d11, desc, NULL, &got));
    return got;
}

static void *view(void *of, DWORD slot) {
    void *got = NULL;
    put_value("view", SLOT(MAKE_VIEW, d11, slot)(d11, of, NULL, &got));
    return got;
}

/* D3D10 の装置で staging へ写してから、番 sub の左上の一画素を読む。 */
static DWORD read_pixel(void *source, DWORD format, DWORD mips, DWORD sub) {
    void *staging = texture(8, mips, format, 1, 3, 0, 0x20000, 0), *ten, *ten_source;
    DWORD mapped[2] = {0, 0}, value = 0xCCCCCCCC, hr;
    ten = as(staging, &TEXTURE10);
    ten_source = as(source, &TEXTURE10);
    C2(d10, D10_COPY_RESOURCE, ten, ten_source);
    hr = C4(ten, D10_MAP, sub, 1, 0, mapped);
    if (hr == 0) {
        value = *(DWORD *)mapped[0];
        C1(ten, D10_UNMAP, sub);
    }
    C0(ten, RELEASE);
    C0(ten_source, RELEASE);
    C0(staging, RELEASE);
    return value;
}

static void d10_clear(void *rtv, DWORD red, DWORD green) {
    DWORD color[4] = {red, green, 0, ONE_BITS};
    void *ten = NULL;
    static const IID RTV10 = {0x9b7e4c08, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}};
    ten = as(rtv, &RTV10);
    C2(d10, D10_CLEAR_RTV, ten, color);
    C0(ten, RELEASE);
}

static void clears(void) {
    static const DWORD blue[4] = {0, 0, ONE_BITS, ONE_BITS};
    void *target = texture(8, 1, 28, 1, 0, 0x28, 0, 0), *rtv = view(target, DEVICE3_CREATE_RENDER_TARGET_VIEW);
    void *source = texture(8, 1, 28, 1, 0, 0x28, 0, 0), *source_rtv = view(source, DEVICE3_CREATE_RENDER_TARGET_VIEW);
    d10_clear(rtv, ONE_BITS, 0);
    C2(ghost, CONTEXT2_CLEAR_RENDER_TARGET_VIEW, rtv, blue);
    put_value("rtv", read_pixel(target, 28, 1, 0));
    d10_clear(source_rtv, 0, ONE_BITS);
    C8(ghost, CONTEXT2_COPY_SUBRESOURCE_REGION, target, 0, 0, 0, 0, source, 0, 0);
    put_value("region", read_pixel(target, 28, 1, 0));
    C2(ghost, CONTEXT2_COPY_RESOURCE, target, source);
    put_value("copy", read_pixel(target, 28, 1, 0));
    done();
}

static void depth(void) {
    void *target = texture(8, 1, 40, 1, 0, 0x40, 0, 0), *dsv = view(target, DEVICE3_CREATE_DEPTH_STENCIL_VIEW), *ten;
    static const IID DSV10 = {0x9b7e4c09, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}};
    DWORD quarter = 0x3e800000, three = 0x3f400000;
    ten = as(dsv, &DSV10);
    C4(d10, D10_CLEAR_DSV, ten, 1, quarter, 0);
    C4(ghost, CONTEXT2_CLEAR_DEPTH_STENCIL_VIEW, dsv, 1, three, 0);
    put_value("depth", read_pixel(target, 40, 1, 0));
    done();
}

static void resolve(void) {
    void *many = texture(8, 1, 28, 4, 0, 0x20, 0, 0), *rtv = view(many, DEVICE3_CREATE_RENDER_TARGET_VIEW);
    void *one = texture(8, 1, 28, 1, 0, 0x28, 0, 0), *one_rtv = view(one, DEVICE3_CREATE_RENDER_TARGET_VIEW);
    d10_clear(one_rtv, ONE_BITS, 0);
    d10_clear(rtv, 0, ONE_BITS);
    C5(ghost, CONTEXT2_RESOLVE_SUBRESOURCE, one, 0, many, 0, 28);
    put_value("resolve", read_pixel(one, 28, 1, 0));
    done();
}

static void mips(void) {
    void *chain = texture(8, 4, 28, 1, 0, 0x28, 0, 1), *top, *next, *shown, *ten_shown;
    DWORD desc[5] = {28, 4, 1, 0, 0};
    top = view(chain, DEVICE3_CREATE_RENDER_TARGET_VIEW);
    next = NULL;
    put_value("view", SLOT(MAKE_VIEW, d11, DEVICE3_CREATE_RENDER_TARGET_VIEW)(d11, chain, desc, &next));
    d10_clear(top, 0, ONE_BITS);
    d10_clear(next, ONE_BITS, 0);
    shown = view(chain, DEVICE3_CREATE_SHADER_RESOURCE_VIEW);
    ten_shown = shown;
    C1(ghost, CONTEXT2_GENERATE_MIPS, ten_shown);
    put_value("mips", read_pixel(chain, 28, 4, 1));
    done();
}

static void maps(void) {
    void *staging = texture(8, 1, 28, 1, 3, 0, 0x30000, 0), *ten = as(staging, &TEXTURE10);
    DWORD mapped[2] = {0, 0}, hr;
    hr = C5(ghost, CONTEXT2_MAP, staging, 0, 2, 0, mapped);
    put_value("map.write", hr);
    if (hr == 0) {
        *(DWORD *)mapped[0] = 0x11223344;
        C2(ghost, CONTEXT2_UNMAP, staging, 0);
    }
    hr = C4(ten, D10_MAP, 0, 1, 0, mapped);
    put_value("map.read", hr == 0 ? *(DWORD *)mapped[0] : hr);
    if (hr == 0) {
        C1(ten, D10_UNMAP, 0);
    }
    hr = C5(ghost, CONTEXT2_MAP, staging, 0, 1, 0, mapped);
    put_value("map.ghost.read", hr == 0 ? *(DWORD *)mapped[0] : hr);
    if (hr == 0) {
        C2(ghost, CONTEXT2_UNMAP, staging, 0);
    }
    done();
}

static void *event(void **ten) {
    DWORD desc[2] = {0, 0};
    void *query = NULL;
    put_value("query", SLOT(MAKE_QUERY, d11, DEVICE3_CREATE_QUERY)(d11, desc, &query));
    *ten = as(query, &QUERY10);
    return query;
}

static void asked(const char *name, void *query, void *ten) {
    DWORD value = 0xCCCCCCCC;
    put(name);
    put_value("ghost", C4(ghost, CONTEXT2_GET_DATA, query, &value, 4, 0));
    put_value("value", value);
    value = 0xCCCCCCCC;
    put_value("ten", C3(ten, D10_GET_DATA, &value, 4, 0));
    put_value("value", value);
    done();
}

static void queries(void) {
    void *ten, *query = event(&ten);
    asked("never", query, ten);
    query = event(&ten);
    C1(ghost, CONTEXT2_END, query);
    asked("ghost.ended", query, ten);
    query = event(&ten);
    C0(ten, D10_END);
    asked("ten.ended", query, ten);
    C0(ghost, CONTEXT2_FLUSH);
    asked("ghost.flushed", query, ten);
}

static void flushed(void) {
    static const DWORD blue[4] = {0, 0, ONE_BITS, ONE_BITS};
    void *target = texture(8, 1, 28, 1, 0, 0x28, 0, 0), *rtv = view(target, DEVICE3_CREATE_RENDER_TARGET_VIEW);
    void *source = texture(8, 1, 28, 1, 0, 0x28, 0, 0), *source_rtv = view(source, DEVICE3_CREATE_RENDER_TARGET_VIEW);
    d10_clear(rtv, ONE_BITS, 0);
    C2(ghost, CONTEXT2_CLEAR_RENDER_TARGET_VIEW, rtv, blue);
    C0(ghost, CONTEXT2_FLUSH);
    put_value("rtv.flushed", read_pixel(target, 28, 1, 0));
    d10_clear(source_rtv, 0, ONE_BITS);
    C2(ghost, CONTEXT2_COPY_RESOURCE, target, source);
    C0(ghost, CONTEXT2_FLUSH);
    put_value("copy.flushed", read_pixel(target, 28, 1, 0));
    put_value("removed", C0(d11, DEVICE3_GET_DEVICE_REMOVED_REASON));
    done();
}

static void states(void) {
    DWORD topology = 0xCCCCCCCC;
    void *context1 = (void *)0x11;
    C1(d10, D10_SET_TOPOLOGY, 4);
    C0(ghost, CONTEXT2_CLEAR_STATE);
    C0(ghost, CONTEXT2_FLUSH);
    C1(d10, D10_GET_TOPOLOGY, &topology);
    put_value("topology", topology);
    put_value("type", C0(ghost, CONTEXT2_GET_TYPE));
    put_value("context1", SLOT(QUERY, ghost, QUERY_INTERFACE)(ghost, &CONTEXT1, &context1));
    done();
}

void entry(void) {
    DWORD level = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d10ghost: start\r\n");
    D3D10CreateDevice(NULL, 5, NULL, 0, 29, &d10);
    d11 = as(d10, &DEVICE11);
    SLOT(GET, d11, DEVICE3_GET_IMMEDIATE_CONTEXT)(d11, &ghost);
    clears();
    depth();
    resolve();
    mips();
    maps();
    queries();
    states();
    flushed();
    (void)level;
    (void)BUFFER10;
    put("d3d10ghost: end\r\n");
    ExitProcess(42);
}
