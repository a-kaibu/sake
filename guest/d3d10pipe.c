/*
 * Direct3D 10 の装置の描画の段: 結び付ける・取り出す方法、描く範囲、口の上限、D3D11 の文脈から見える物と、装置の問い合わせの答えを確かめる。
 */
#include "d3d11.h"
#include "d3d11draw_shaders.h"

IMPORT DWORD WINAPI D3D10CreateDevice1(void *adapter, DWORD type, void *software, DWORD flags, DWORD level, DWORD sdk, void **out_device);

typedef DWORD(WINAPI *F0)(void *self);
typedef DWORD(WINAPI *F1)(void *self, DWORD a);
typedef DWORD(WINAPI *F2)(void *self, DWORD a, DWORD b);
typedef DWORD(WINAPI *F3)(void *self, DWORD a, DWORD b, DWORD c);
typedef DWORD(WINAPI *F4)(void *self, DWORD a, DWORD b, DWORD c, DWORD d);
typedef DWORD(WINAPI *F5)(void *self, DWORD a, DWORD b, DWORD c, DWORD d, DWORD e);
typedef DWORD(WINAPI *F6)(void *self, DWORD a, DWORD b, DWORD c, DWORD d, DWORD e, DWORD f);
#define C0(o, s) SLOT(F0, o, s)(o)
#define C1(o, s, a) SLOT(F1, o, s)(o, (DWORD)(a))
#define C2(o, s, a, b) SLOT(F2, o, s)(o, (DWORD)(a), (DWORD)(b))
#define C3(o, s, a, b, c) SLOT(F3, o, s)(o, (DWORD)(a), (DWORD)(b), (DWORD)(c))
#define C4(o, s, a, b, c, d) SLOT(F4, o, s)(o, (DWORD)(a), (DWORD)(b), (DWORD)(c), (DWORD)(d))
#define C5(o, s, a, b, c, d, e) SLOT(F5, o, s)(o, (DWORD)(a), (DWORD)(b), (DWORD)(c), (DWORD)(d), (DWORD)(e))
#define C6(o, s, a, b, c, d, e, f) SLOT(F6, o, s)(o, (DWORD)(a), (DWORD)(b), (DWORD)(c), (DWORD)(d), (DWORD)(e), (DWORD)(f))
typedef DWORD(WINAPI *F8)(void *self, DWORD a, DWORD b, DWORD c, DWORD d, DWORD e, DWORD f, DWORD g, DWORD h);
#define C8(o, s, a, b, c, d, e, f, g, h) SLOT(F8, o, s)(o, (DWORD)(a), (DWORD)(b), (DWORD)(c), (DWORD)(d), (DWORD)(e), (DWORD)(f), (DWORD)(g), (DWORD)(h))

/* ID3D10Device1 の番号。 */
enum {
    VS_SET_CB = 3, PS_SET_SRV, PS_SET_SHADER, PS_SET_SAMPLERS, VS_SET_SHADER,
    PS_SET_CB = 10, IA_SET_LAYOUT, IA_SET_VB, IA_SET_IB,
    GS_SET_CB = 16, GS_SET_SHADER, IA_SET_TOPOLOGY, VS_SET_SRV, VS_SET_SAMPLERS, SET_PREDICATION, GS_SET_SRV, GS_SET_SAMPLERS, OM_SET_TARGETS,
    OM_SET_BLEND, OM_SET_DEPTH, SO_SET_TARGETS,
    RS_SET_STATE = 29, RS_SET_VIEWPORTS, RS_SET_SCISSORS,
    VS_GET_CB = 39, PS_GET_SRV, PS_GET_SHADER, PS_GET_SAMPLERS, VS_GET_SHADER, PS_GET_CB, IA_GET_LAYOUT, IA_GET_VB, IA_GET_IB, GS_GET_CB, GS_GET_SHADER,
    IA_GET_TOPOLOGY, VS_GET_SRV, VS_GET_SAMPLERS, GET_PREDICATION, GS_GET_SRV, GS_GET_SAMPLERS, OM_GET_TARGETS, OM_GET_BLEND, OM_GET_DEPTH,
    SO_GET_TARGETS, RS_GET_STATE, RS_GET_VIEWPORTS, RS_GET_SCISSORS, REMOVED_REASON, SET_EXCEPTION, GET_EXCEPTION, GET_PRIVATE, SET_PRIVATE,
    SET_PRIVATE_INTERFACE, CLEAR_STATE, FLUSH, MAKE_BUFFER, MAKE_LINE, MAKE_PLANE, MAKE_VOLUME, MAKE_SRV, MAKE_RTV, MAKE_DSV, MAKE_LAYOUT,
    MAKE_VS, MAKE_GS, MAKE_GSO, MAKE_PS, MAKE_BLEND, MAKE_DEPTH, MAKE_RASTER, MAKE_SAMPLER, MAKE_QUERY, MAKE_PREDICATE, MAKE_COUNTER,
    FORMAT_SUPPORT, MULTISAMPLE, COUNTER_INFO, CHECK_COUNTER, CREATION_FLAGS, OPEN_SHARED, SET_TEXT_FILTER, GET_TEXT_FILTER,
};

static void *d10;

typedef struct {
    const char *name;
    DWORD index, format, slot, offset, class, step;
} ELEMENT;
static const ELEMENT ELEMENTS[] = {
    {"POSITION", 0, 6, 0, 0, 0, 0},
    {"COLOR", 0, 2, 0, 12, 0, 0},
    {"TEXCOORD", 0, 16, 0, 28, 0, 0},
};

static const DWORD VERTEX[] = {
    0x43425844, 0x10669b8a, 0x71b0d1a6, 0x7478dd1b, 0xd6aeae85, 0x00000001, 0x000003b4, 0x00000005, 0x00000034, 0x00000118, 0x00000188, 0x000001fc,
    0x00000338, 0x46454452, 0x000000dc, 0x00000001, 0x00000040, 0x00000001, 0x0000001c, 0xfffe0400, 0x00000100, 0x000000b4, 0x0000003c, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000001, 0x00000001, 0xabab0043, 0x0000003c, 0x00000002, 0x00000058, 0x00000050, 0x00000000,
    0x00000000, 0x00000088, 0x00000000, 0x00000040, 0x00000002, 0x0000008c, 0x00000000, 0x0000009c, 0x00000040, 0x00000010, 0x00000002, 0x000000a4,
    0x00000000, 0xabab006d, 0x00030003, 0x00040004, 0x00000000, 0x00000000, 0x746e6974, 0xababab00, 0x00030001, 0x00040001, 0x00000000, 0x00000000,
    0x7263694d, 0x666f736f, 0x52282074, 0x4c482029, 0x53204c53, 0x65646168, 0x6f432072, 0x6c69706d, 0x31207265, 0x00312e30, 0x4e475349, 0x00000068,
    0x00000003, 0x00000008, 0x00000050, 0x00000000, 0x00000000, 0x00000003, 0x00000000, 0x00000707, 0x00000059, 0x00000000, 0x00000000, 0x00000003,
    0x00000001, 0x00000f0f, 0x0000005f, 0x00000000, 0x00000000, 0x00000003, 0x00000002, 0x00000303, 0x49534f50, 0x4e4f4954, 0x4c4f4300, 0x5400524f,
    0x4f435845, 0x0044524f, 0x4e47534f, 0x0000006c, 0x00000003, 0x00000008, 0x00000050, 0x00000000, 0x00000001, 0x00000003, 0x00000000, 0x0000000f,
    0x0000005c, 0x00000000, 0x00000000, 0x00000003, 0x00000001, 0x0000000f, 0x00000062, 0x00000000, 0x00000000, 0x00000003, 0x00000002, 0x00000c03,
    0x505f5653, 0x7469736f, 0x006e6f69, 0x4f4c4f43, 0x45540052, 0x4f4f4358, 0xab004452, 0x52444853, 0x00000134, 0x00010040, 0x0000004d, 0x04000059,
    0x00208e46, 0x00000000, 0x00000005, 0x0300005f, 0x00101072, 0x00000000, 0x0300005f, 0x001010f2, 0x00000001, 0x0300005f, 0x00101032, 0x00000002,
    0x04000067, 0x001020f2, 0x00000000, 0x00000001, 0x03000065, 0x001020f2, 0x00000001, 0x03000065, 0x00102032, 0x00000002, 0x02000068, 0x00000001,
    0x08000038, 0x001000f2, 0x00000000, 0x00101556, 0x00000000, 0x00208e46, 0x00000000, 0x00000001, 0x0a000032, 0x001000f2, 0x00000000, 0x00208e46,
    0x00000000, 0x00000000, 0x00101006, 0x00000000, 0x00100e46, 0x00000000, 0x0a000032, 0x001000f2, 0x00000000, 0x00208e46, 0x00000000, 0x00000002,
    0x00101aa6, 0x00000000, 0x00100e46, 0x00000000, 0x08000000, 0x001020f2, 0x00000000, 0x00100e46, 0x00000000, 0x00208e46, 0x00000000, 0x00000003,
    0x08000038, 0x001020f2, 0x00000001, 0x00101e46, 0x00000001, 0x00208e46, 0x00000000, 0x00000004, 0x05000036, 0x00102032, 0x00000002, 0x00101046,
    0x00000002, 0x0100003e, 0x54415453, 0x00000074, 0x00000007, 0x00000001, 0x00000000, 0x00000006, 0x00000005, 0x00000000, 0x00000000, 0x00000001,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000001,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
};
static const DWORD SOLID_PIXEL[] = {
    0x43425844, 0x58520009, 0x0e53be8d, 0x815d7959, 0x794e365d, 0x00000001, 0x00000180, 0x00000005, 0x00000034, 0x00000080, 0x00000090, 0x000000c4,
    0x00000104, 0x46454452, 0x00000044, 0x00000000, 0x00000000, 0x00000000, 0x0000001c, 0xffff0400, 0x00000100, 0x0000001c, 0x7263694d, 0x666f736f,
    0x52282074, 0x4c482029, 0x53204c53, 0x65646168, 0x6f432072, 0x6c69706d, 0x31207265, 0x00312e30, 0x4e475349, 0x00000008, 0x00000000, 0x00000008,
    0x4e47534f, 0x0000002c, 0x00000001, 0x00000008, 0x00000020, 0x00000000, 0x00000000, 0x00000003, 0x00000000, 0x0000000f, 0x545f5653, 0x65677261,
    0xabab0074, 0x52444853, 0x00000038, 0x00000040, 0x0000000e, 0x03000065, 0x001020f2, 0x00000000, 0x08000036, 0x001020f2, 0x00000000, 0x00004002,
    0x3f800000, 0x3f000000, 0x3e800000, 0x3f800000, 0x0100003e, 0x54415453, 0x00000074, 0x00000002, 0x00000000, 0x00000000, 0x00000001, 0x00000000,
    0x00000000, 0x00000000, 0x00000001, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000001, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
};

/* 作った物。取り出したポインタはこの番号で書く。 */
enum { NONE, VB0, VB1, IB, CB0, CB1, SOB, SRV0, SRV1, RTV0, RTV1, DSV, BLEND, DEPTH, RASTER, SAMPLER0, SAMPLER1, VS, PS, LAYOUT, PREDICATE, MADE };
static void *made[MADE];

static void *buffer(DWORD bind, DWORD bytes) {
    DWORD desc[5] = {0, 0, 0, 0, 0};
    void *o = NULL;
    desc[0] = bytes;
    desc[2] = bind;
    C3(d10, MAKE_BUFFER, desc, 0, &o);
    return o;
}

static void *texture(DWORD format, DWORD bind) {
    DWORD desc[11] = {8, 8, 1, 1, 0, 1, 0, 0, 0, 0, 0};
    void *o = NULL;
    desc[4] = format;
    desc[8] = bind;
    C3(d10, MAKE_PLANE, desc, 0, &o);
    return o;
}

static void *view(DWORD slot, DWORD format, DWORD bind) {
    void *resource = texture(format, bind), *o = NULL;
    C3(d10, slot, resource, 0, &o);
    C0(resource, RELEASE);
    return o;
}

static void build(void) {
    static const DWORD blend[17] = {0, 1, 0, 0, 0, 0, 0, 0, 0, 5, 6, 1, 2, 1, 1, 0x0F0F0F0F, 0x0F0F0F0F};
    static const DWORD depth[13] = {1, 1, 2, 0, 0xFFFF, 1, 1, 1, 8, 1, 1, 1, 8};
    static const DWORD raster[10] = {3, 1, 0, 0, 0, 0, 1, 1, 0, 0};
    static const DWORD sampler0[13] = {0x15, 1, 1, 1, 0, 1, 1, 0, 0, 0, 0, 0, 0x7F7FFFFF};
    static const DWORD sampler1[13] = {0, 3, 3, 3, 0, 1, 1, 0, 0, 0, 0, 0, 0x7F7FFFFF};
    static const DWORD predicate[2] = {5, 0};
    made[VB0] = buffer(1, 64);
    made[VB1] = buffer(1, 64);
    made[IB] = buffer(2, 64);
    made[CB0] = buffer(4, 64);
    made[CB1] = buffer(4, 64);
    made[SOB] = buffer(0x10 | 1, 64);
    made[SRV0] = view(MAKE_SRV, 28, 8);
    made[SRV1] = view(MAKE_SRV, 28, 8);
    made[RTV0] = view(MAKE_RTV, 28, 0x20);
    made[RTV1] = view(MAKE_RTV, 28, 0x20);
    made[DSV] = view(MAKE_DSV, 45, 0x40);
    C2(d10, MAKE_BLEND, blend, &made[BLEND]);
    C2(d10, MAKE_DEPTH, depth, &made[DEPTH]);
    C2(d10, MAKE_RASTER, raster, &made[RASTER]);
    C2(d10, MAKE_SAMPLER, sampler0, &made[SAMPLER0]);
    C2(d10, MAKE_SAMPLER, sampler1, &made[SAMPLER1]);
    C3(d10, MAKE_VS, VERTEX, sizeof VERTEX, &made[VS]);
    C3(d10, MAKE_PS, SOLID_PIXEL, sizeof SOLID_PIXEL, &made[PS]);
    C5(d10, MAKE_LAYOUT, ELEMENTS, 3, VERTEX, sizeof VERTEX, &made[LAYOUT]);
    C2(d10, MAKE_PREDICATE, predicate, &made[PREDICATE]);
}

/* 取り出した一つを、作った物の番号で書き、参照を返して残りの数を書く。書かれなければ x、知らない物は ?。 */
static void got(void *o) {
    DWORD i;
    put(" ");
    if (o == NULL) {
        put("-");
        return;
    }
    if (o == (void *)0x11) {
        put("x");
        return;
    }
    for (i = 1; i < MADE; i++) {
        if (made[i] == o) {
            put_hex(i);
            put_value("n", C0(o, RELEASE));
            return;
        }
    }
    put("?");
    put_value("n", C0(o, RELEASE));
}

static void *out4[4];
static void poison(void) {
    out4[0] = out4[1] = out4[2] = out4[3] = (void *)0x11;
}

static void list(const char *name, DWORD slot, DWORD start, DWORD count) {
    DWORD i;
    poison();
    C3(d10, slot, start, count, out4);
    put(name);
    for (i = 0; i < 4; i++) {
        got(out4[i]);
    }
    done();
}

static void one(const char *name, DWORD slot) {
    poison();
    C1(d10, slot, &out4[0]);
    put(name);
    got(out4[0]);
    done();
}

static void vertex_buffers(DWORD start) {
    DWORD strides[4] = {7, 7, 7, 7}, offsets[4] = {7, 7, 7, 7}, i;
    poison();
    C5(d10, IA_GET_VB, start, 3, out4, strides, offsets);
    put("vb");
    put_value("start", start);
    for (i = 0; i < 3; i++) {
        got(out4[i]);
        put_value("stride", strides[i]);
        put_value("offset", offsets[i]);
    }
    done();
}

static void viewports(const char *name) {
    DWORD words[24], count = 77, i;
    put(name);
    C2(d10, RS_GET_VIEWPORTS, &count, 0);
    put_value("count", count);
    fill(words, sizeof words, 0xCC);
    count = 3;
    C2(d10, RS_GET_VIEWPORTS, &count, words);
    put_value("asked", count);
    put_words(words, 19);
    done();
    put(name);
    fill(words, sizeof words, 0xCC);
    count = 1;
    C2(d10, RS_GET_VIEWPORTS, &count, words);
    put_value("one", count);
    put_words(words, 7);
    count = 0;
    fill(words, sizeof words, 0xCC);
    C2(d10, RS_GET_VIEWPORTS, &count, words);
    put_value("zero", count);
    put_value("first", words[0]);
    for (i = 0; i < 1; i++) {
        done();
    }
}

static void all(const char *title) {
    DWORD index_format = 77, offset = 77, topology = 77, factor[4], mask = 77, reference = 77, predicate_value = 77, count, rects[16];
    put(title);
    done();
    list("vscb", VS_GET_CB, 0, 4);
    list("pscb", PS_GET_CB, 0, 4);
    list("gscb", GS_GET_CB, 0, 4);
    list("vssrv", VS_GET_SRV, 0, 4);
    list("pssrv", PS_GET_SRV, 0, 4);
    list("gssrv", GS_GET_SRV, 0, 4);
    list("vssampler", VS_GET_SAMPLERS, 0, 4);
    list("pssampler", PS_GET_SAMPLERS, 0, 4);
    list("gssampler", GS_GET_SAMPLERS, 0, 4);
    one("vs", VS_GET_SHADER);
    one("ps", PS_GET_SHADER);
    one("gs", GS_GET_SHADER);
    one("layout", IA_GET_LAYOUT);
    vertex_buffers(0);
    poison();
    C3(d10, IA_GET_IB, &out4[0], &index_format, &offset);
    put("ib");
    got(out4[0]);
    put_value("format", index_format);
    put_value("offset", offset);
    done();
    C1(d10, IA_GET_TOPOLOGY, &topology);
    put("topology");
    put_value("is", topology);
    done();
    put("so");
    {
        DWORD offsets[2] = {7, 7};
        poison();
        C3(d10, SO_GET_TARGETS, 2, out4, offsets);
        got(out4[0]);
        got(out4[1]);
        put_words(offsets, 2);
    }
    done();
    poison();
    C3(d10, OM_GET_TARGETS, 3, out4, &out4[3]);
    put("targets");
    got(out4[0]);
    got(out4[1]);
    got(out4[2]);
    got(out4[3]);
    done();
    poison();
    fill(factor, sizeof factor, 0xCC);
    C3(d10, OM_GET_BLEND, &out4[0], factor, &mask);
    put("blend");
    got(out4[0]);
    put_words(factor, 4);
    put_value("mask", mask);
    done();
    poison();
    C2(d10, OM_GET_DEPTH, &out4[0], &reference);
    put("depth");
    got(out4[0]);
    put_value("reference", reference);
    done();
    one("raster", RS_GET_STATE);
    viewports("viewports");
    count = 77;
    C2(d10, RS_GET_SCISSORS, &count, 0);
    put("scissors");
    put_value("count", count);
    fill(rects, sizeof rects, 0xCC);
    count = 3;
    C2(d10, RS_GET_SCISSORS, &count, rects);
    put_value("asked", count);
    put_words(rects, 13);
    done();
    poison();
    C2(d10, GET_PREDICATION, &out4[0], &predicate_value);
    put("predication");
    got(out4[0]);
    put_value("value", predicate_value);
    done();
}

static const float FACTOR[4] = {0.25f, 0.5f, 0.75f, 1.0f};
static const DWORD VIEWPORTS[12] = {0xFFFFFFFD, 2, 640, 480, 0x3E800000, 0x3F400000, 1, 0xFFFFFFFF, 16, 8, 0, 0x3F800000};
static const DWORD SCISSORS[8] = {1, 2, 3, 4, 0xFFFFFFFF, 0, 5, 6};

static void set(void) {
    void *cbs[2], *srvs[2], *samplers[2], *vbs[2], *rtvs[2];
    DWORD strides[2] = {12, 16}, offsets[2] = {4, 8}, so_offsets[1] = {16};
    cbs[0] = made[CB0];
    cbs[1] = made[CB1];
    srvs[0] = made[SRV0];
    srvs[1] = made[SRV1];
    samplers[0] = made[SAMPLER0];
    samplers[1] = made[SAMPLER1];
    vbs[0] = made[VB0];
    vbs[1] = made[VB1];
    rtvs[0] = made[RTV0];
    rtvs[1] = made[RTV1];
    C3(d10, VS_SET_CB, 0, 2, cbs);
    C3(d10, PS_SET_CB, 1, 2, cbs);
    C3(d10, GS_SET_CB, 2, 2, cbs);
    C3(d10, VS_SET_SRV, 0, 2, srvs);
    C3(d10, PS_SET_SRV, 1, 2, srvs);
    C3(d10, GS_SET_SRV, 2, 2, srvs);
    C3(d10, VS_SET_SAMPLERS, 0, 2, samplers);
    C3(d10, PS_SET_SAMPLERS, 1, 2, samplers);
    C3(d10, GS_SET_SAMPLERS, 2, 2, samplers);
    C1(d10, VS_SET_SHADER, made[VS]);
    C1(d10, PS_SET_SHADER, made[PS]);
    C1(d10, GS_SET_SHADER, 0);
    C1(d10, IA_SET_LAYOUT, made[LAYOUT]);
    C5(d10, IA_SET_VB, 0, 2, vbs, strides, offsets);
    C3(d10, IA_SET_IB, made[IB], 57, 6);
    C1(d10, IA_SET_TOPOLOGY, 4);
    C3(d10, SO_SET_TARGETS, 1, &made[SOB], so_offsets);
    C3(d10, OM_SET_TARGETS, 2, rtvs, made[DSV]);
    C3(d10, OM_SET_BLEND, made[BLEND], FACTOR, 0x12345678);
    C2(d10, OM_SET_DEPTH, made[DEPTH], 0x1FF);
    C1(d10, RS_SET_STATE, made[RASTER]);
    C2(d10, RS_SET_VIEWPORTS, 2, VIEWPORTS);
    C2(d10, RS_SET_SCISSORS, 2, SCISSORS);
    C2(d10, SET_PREDICATION, made[PREDICATE], 1);
}

static void counts(const char *name) {
    DWORD i;
    put(name);
    for (i = 1; i < MADE; i++) {
        C0(made[i], ADD_REF);
        put_value("n", C0(made[i], RELEASE));
    }
    done();
}

static const DWORD CASES[][6] = {
    {0, 0, 0, 0, 0, 0},
    {0, 0, 1, 1, 0x3F800000, 0},
    {0, 0, 1, 1, 0, 0x40000000},
    {0, 0, 1, 1, 0xBF800000, 0x3F800000},
    {0, 0, 1, 1, 0x7FC00000, 0x3F800000},
    {0, 0, 1, 1, 0, 0x7FC00000},
    {0xFFFFC000, 0x3FFF, 8, 8, 0, 0x3F800000},
    {0, 0, 8192, 8192, 0, 0x3F800000},
    {0, 0, 16385, 1, 0, 0x3F800000},
    {0, 0, 32769, 1, 0, 0x3F800000},
    {0x8000, 0, 1, 1, 0, 0x3F800000},
};

static void ranges(void) {
    DWORD i, words[24], count;
    for (i = 0; i < sizeof CASES / sizeof CASES[0]; i++) {
        C2(d10, RS_SET_VIEWPORTS, 1, VIEWPORTS);
        C2(d10, RS_SET_VIEWPORTS, 1, CASES[i]);
        fill(words, sizeof words, 0xCC);
        count = 1;
        C2(d10, RS_GET_VIEWPORTS, &count, words);
        put("case");
        put_value("n", i);
        put_words(words, 6);
        done();
    }
    C2(d10, RS_SET_VIEWPORTS, 1, VIEWPORTS);
    C2(d10, RS_SET_VIEWPORTS, 0, 0);
    viewports("emptied");
    C2(d10, RS_SET_VIEWPORTS, 2, VIEWPORTS);
    C2(d10, RS_SET_VIEWPORTS, 0, VIEWPORTS);
    viewports("none");
}

static void stream_offsets(DWORD offset) {
    DWORD offsets[2] = {7, 7}, set_to[1];
    set_to[0] = offset;
    C3(d10, SO_SET_TARGETS, 1, &made[SOB], set_to);
    poison();
    C3(d10, SO_GET_TARGETS, 2, out4, offsets);
    put("offsets");
    got(out4[0]);
    got(out4[1]);
    put_words(offsets, 2);
    done();
    C3(d10, SO_SET_TARGETS, 0, 0, 0);
}

static void slots(const char *name) {
    DWORD strides[2] = {12, 16}, offsets[2] = {4, 8};
    void *vbs[2];
    vbs[0] = made[VB0];
    vbs[1] = made[VB1];
    C0(d10, CLEAR_STATE);
    C5(d10, IA_SET_VB, 15, 1, vbs, strides, offsets);
    put(name);
    done();
    vertex_buffers(15);
    C0(d10, CLEAR_STATE);
}

static const IID TAG = {0x12345678, 0x1234, 0x5678, {1, 2, 3, 4, 5, 6, 7, 8}};

/* 全ての形の使い道の旗と、4 倍の標本の段の数。8 個ずつ一行に書く。 */
static void formats(void) {
    DWORD i, value, levels;
    for (i = 0; i <= 133; i++) {
        value = 77;
        levels = 77;
        if (i % 8 == 0) {
            put("formats");
            put_value("from", i);
        }
        put_value("hr", C2(d10, FORMAT_SUPPORT, i, &value));
        put_value("bits", value);
        put_value("four", C3(d10, MULTISAMPLE, i, 4, &levels));
        put_value("levels", levels);
        if (i % 8 == 7 || i == 133) {
            done();
        }
    }
}

static void asked(void) {
    static const DWORD SAMPLES[] = {0, 1, 2, 3, 4, 8, 16, 32, 33};
    DWORD i, answer, value, data[4], size;
    put("removed");
    put_value("hr", C0(d10, REMOVED_REASON));
    put("exception");
    put_value("set", C1(d10, SET_EXCEPTION, 1));
    put_value("get", C0(d10, GET_EXCEPTION));
    put_value("bad", C1(d10, SET_EXCEPTION, 2));
    put_value("get", C0(d10, GET_EXCEPTION));
    C1(d10, SET_EXCEPTION, 0);
    put_value("flags", C0(d10, CREATION_FLAGS));
    C2(d10, SET_TEXT_FILTER, 4, 5);
    data[0] = data[1] = 77;
    C2(d10, GET_TEXT_FILTER, &data[0], &data[1]);
    put_words(data, 2);
    done();
    formats();
    for (i = 0; i < sizeof SAMPLES / sizeof SAMPLES[0]; i++) {
        value = 77;
        answer = C3(d10, MULTISAMPLE, 28, SAMPLES[i], &value);
        put("samples");
        put_value("n", SAMPLES[i]);
        put_value("hr", answer);
        put_value("levels", value);
        done();
    }
    fill(data, sizeof data, 0xCC);
    C1(d10, COUNTER_INFO, data);
    put("counters");
    put_words(data, 3);
    done();
    put("private");
    size = 16;
    put_value("missing", C3(d10, GET_PRIVATE, &TAG, &size, data));
    put_value("size", size);
    put_value("set", C3(d10, SET_PRIVATE, &TAG, 8, FACTOR));
    size = 16;
    fill(data, sizeof data, 0xCC);
    put_value("got", C3(d10, GET_PRIVATE, &TAG, &size, data));
    put_value("size", size);
    put_words(data, 3);
    put_value("interface", C2(d10, SET_PRIVATE_INTERFACE, &TAG, made[VB0]));
    size = 4;
    out4[0] = NULL;
    put_value("got", C3(d10, GET_PRIVATE, &TAG, &size, out4));
    put_value("same", out4[0] == made[VB0]);
    if (out4[0] != NULL) {
        C0(out4[0], RELEASE);
    }
    put_value("unset", C2(d10, SET_PRIVATE_INTERFACE, &TAG, 0));
    done();
}

typedef DWORD(WINAPI *F9)(void *self, void *a, void *b, void *c, void *d, void *e, void *f, void *g, void *h, void *i);

/* 装置の方法で消す・写す・描く。描いた先は staging へ写して画素を読む。 */
static void print_target(const char *name, void *staging, void *target) {
    DWORD mapped[2] = {0, 0}, i;
    C2(d10, 33, staging, target);
    put(name);
    put_value("map", C4(staging, 10, 0, 1, 0, mapped));
    if (mapped[0] != 0) {
        for (i = 0; i < 8; i += 3) {
            const DWORD *row = (const DWORD *)(mapped[0] + i * mapped[1]);
            put_words(row, 8);
        }
        C1(staging, 11, 0);
    }
    done();
}

static void drawn(void) {
    static const float QUAD[48] = {
        -1.0f, 1.0f,  0.5f, 1.0f, 0.25f, 0.5f, 0.75f, 1.0f, 0, 0, 0, 0, 0.5f, 1.0f,  0.5f, 1.0f, 0.25f, 0.5f, 0.75f, 1.0f, 0, 0, 0, 0,
        -1.0f, -1.0f, 0.5f, 1.0f, 1.0f,  0.0f, 0.0f,  1.0f, 0, 0, 0, 0, 0.5f, -1.0f, 0.5f, 1.0f, 1.0f,  0.0f, 0.0f,  1.0f, 0, 0, 0, 0,
    };
    static const unsigned short INDICES[8] = {0, 1, 2, 2, 1, 3, 0, 0};
    static const ELEMENT PASSED[] = {
        {"POSITION", 0, 2, 0, 0, 0, 0},
        {"TEXCOORD", 0, 2, 0, 16, 0, 0},
        {"TEXCOORD", 1, 2, 0, 32, 0, 0},
    };
    static const float BLUE[4] = {0.0f, 0.0f, 1.0f, 1.0f};
    static const DWORD PORT[6] = {0, 0, 8, 8, 0, 0x3F800000};
    static const DWORD PATCH[4] = {0x11111111, 0x22222222, 0x33333333, 0x44444444};
    static const DWORD BOX[6] = {2, 2, 0, 4, 4, 1};
    DWORD staging_desc[11] = {8, 8, 1, 1, 28, 1, 0, 3, 0, 0x20000, 0};
    DWORD vertex_desc[5] = {sizeof QUAD, 0, 1, 0, 0}, index_desc[5] = {sizeof INDICES, 0, 2, 0, 0};
    INITIAL vertex_data = {QUAD, 0, 0}, index_data = {INDICES, 0, 0};
    void *staging = NULL, *target = texture(28, 0x20), *rtv = NULL, *vertices = NULL, *indices = NULL, *vs = NULL, *ps = NULL, *layout = NULL;
    DWORD stride = 48, offset = 0;
    C0(d10, CLEAR_STATE);
    C3(d10, MAKE_PLANE, staging_desc, 0, &staging);
    C3(d10, MAKE_RTV, target, 0, &rtv);
    C3(d10, MAKE_BUFFER, vertex_desc, &vertex_data, &vertices);
    C3(d10, MAKE_BUFFER, index_desc, &index_data, &indices);
    C3(d10, MAKE_VS, VS_PASS, sizeof VS_PASS, &vs);
    C3(d10, MAKE_PS, PS_PASS, sizeof PS_PASS, &ps);
    C5(d10, MAKE_LAYOUT, PASSED, 3, VS_PASS, sizeof VS_PASS, &layout);
    C2(d10, 35, rtv, BLUE);
    print_target("clear", staging, target);
    C6(d10, 34, target, 0, BOX, PATCH, 8, 0);
    print_target("update", staging, target);
    C3(d10, OM_SET_TARGETS, 1, &rtv, 0);
    C2(d10, RS_SET_VIEWPORTS, 1, PORT);
    C1(d10, IA_SET_LAYOUT, layout);
    C5(d10, IA_SET_VB, 0, 1, &vertices, &stride, &offset);
    C3(d10, IA_SET_IB, indices, 57, 0);
    C1(d10, IA_SET_TOPOLOGY, 5);
    C1(d10, VS_SET_SHADER, vs);
    C1(d10, PS_SET_SHADER, ps);
    C2(d10, 9, 4, 0);
    print_target("draw", staging, target);
    C2(d10, 35, rtv, BLUE);
    C1(d10, IA_SET_TOPOLOGY, 4);
    C3(d10, 8, 6, 0, 0);
    print_target("indexed", staging, target);
    {
        void *copy = texture(28, 8);
        C8(d10, 32, copy, 0, 1, 0, 0, target, 0, BOX);
        print_target("copied", staging, copy);
        C0(copy, RELEASE);
    }
    C0(d10, CLEAR_STATE);
    C0(layout, RELEASE);
    C0(ps, RELEASE);
    C0(vs, RELEASE);
    C0(indices, RELEASE);
    C0(vertices, RELEASE);
    C0(rtv, RELEASE);
    C0(staging, RELEASE);
    C0(target, RELEASE);
}

static void counters(void) {
    DWORD desc[2] = {0x40000000, 0}, type = 77, active = 77, length = 77;
    put("counter");
    put_value("hr", SLOT(F9, d10, CHECK_COUNTER)(d10, desc, &type, &active, NULL, &length, NULL, &length, NULL, &length));
    put_value("type", type);
    put_value("active", active);
    put_value("length", length);
    done();
}

static void run(const char *name, DWORD level) {
    DWORD answer = D3D10CreateDevice1(NULL, 5, NULL, 0, level, 32, &d10);
    put(name);
    put_value("create", answer);
    done();
    if (answer != 0) {
        ExitProcess(1);
    }
    build();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d10pipe: start\r\n");
    run("ten", 0xA000);
    all("fresh");
    set();
    counts("held");
    all("set");
    C0(d10, CLEAR_STATE);
    C0(d10, FLUSH);
    all("cleared");
    counts("let");
    ranges();
    slots("slot15");
    stream_offsets(0);
    stream_offsets(0xFFFFFFFF);
    asked();
    counters();
    drawn();
    C0(d10, CLEAR_STATE);
    run("tenone", 0xA100);
    formats();
    slots("slot15");
    {
        DWORD strides[1] = {12}, offsets[1] = {0};
        C5(d10, IA_SET_VB, 31, 1, &made[VB0], strides, offsets);
        vertex_buffers(29);
    }
    run("tenagain", 0xA000);
    {
        DWORD strides[2] = {12, 16}, offsets[2] = {0, 4};
        void *vbs[2];
        vbs[0] = made[VB0];
        vbs[1] = made[VB1];
        C5(d10, IA_SET_VB, 14, 1, vbs, strides, offsets);
        C5(d10, IA_SET_VB, 16, 1, vbs, strides, offsets);
        put("beyond");
        put_value("removed", C0(d10, REMOVED_REASON));
        done();
        vertex_buffers(14);
        C5(d10, IA_SET_VB, 15, 2, vbs, strides, offsets);
        put("across");
        put_value("removed", C0(d10, REMOVED_REASON));
        done();
        vertex_buffers(14);
    }
    put("d3d10pipe: end\r\n");
    ExitProcess(42);
}
