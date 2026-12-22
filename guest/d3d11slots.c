/*
 * Direct3D 11 の直ちの文脈の口: 定数のバッファ・標本の取り方・頂点と番号のバッファ・形・塗り方・流し出す先・述語・計算の段。
 *
 * - 口の端までの範囲。
 * - 種類の合わないバッファ、同じ物を二つの口へ、参照の数。
 * - 書く口と読む口の両方へ同じ物を結び付けたときに、どちらが外れるか。
 * - ClearState の後の既定の値。
 */
#include "d3d11.h"

typedef void(WINAPI *SLOTS_CALL)(void *context, DWORD first, DWORD many, void **objects);
typedef void(WINAPI *RANGES_CALL)(void *context, DWORD first, DWORD many, void **objects, DWORD *firsts, DWORD *counts);
typedef void(WINAPI *VERTEX_CALL)(void *context, DWORD first, DWORD many, void **buffers, DWORD *strides, DWORD *offsets);
typedef void(WINAPI *INDEX_CALL)(void *context, void *buffer, DWORD format, DWORD offset);
typedef void(WINAPI *INDEX_TAKE)(void *context, void **buffer, DWORD *format, DWORD *offset);
typedef void(WINAPI *WORD_CALL)(void *context, DWORD word);
typedef void(WINAPI *WORD_TAKE)(void *context, DWORD *word);
typedef void(WINAPI *ONE_CALL)(void *context, void *object);
typedef void(WINAPI *STREAM_CALL)(void *context, DWORD many, void **buffers, const DWORD *offsets);
typedef void(WINAPI *STREAM_TAKE)(void *context, DWORD many, void **buffers);
typedef void(WINAPI *PREDICATE_CALL)(void *context, void *predicate, BOOL value);
typedef void(WINAPI *PREDICATE_TAKE)(void *context, void **predicate, BOOL *value);
typedef void(WINAPI *TARGETS_CALL)(void *context, DWORD many, void **targets, void *depth);
typedef void(WINAPI *TARGETS_TAKE)(void *context, DWORD many, void **targets, void **depth);
typedef void(WINAPI *TARGETS_BOTH)(void *context, DWORD many, void **targets, void *depth, DWORD first, DWORD views, void **unordered, const DWORD *counts);
typedef void(WINAPI *TARGETS_BOTH_TAKE)(void *context, DWORD many, void **targets, void **depth, DWORD first, DWORD views, void **unordered);
typedef void(WINAPI *PLAIN_CALL)(void *context);

#define CTX(type, slot) SLOT(type, context, slot)

enum { NAMED = 6 };
/* 名前を付けた物。口から取った番地を名前の番号で書く。 */
static void *named[16];
static DWORD names;

static void *keep(void *object) {
    named[names++] = object;
    return object;
}

/* 取った物を、名前の字 (a から)、0 (NULL)、. (触らない)、? (知らない) で書いて手放す。 */
static void shown(void *object) {
    DWORD i;
    char name[2] = "?";
    if (object == NULL) {
        name[0] = '0';
    } else if (object == (void *)0x11) {
        name[0] = '.';
    } else {
        for (i = 0; i < names; i++) {
            if (named[i] == object) {
                name[0] = (char)('a' + i);
            }
        }
        if (name[0] != '?') {
            SLOT(COUNT, object, RELEASE)(object);
        }
    }
    put(name);
}

/* 装置が失われた訳。 */
static void removed(const char *name) {
    put(name);
    put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
    done();
}

static void *buffer(DWORD size, DWORD usage, DWORD bind, DWORD cpu, DWORD misc, DWORD stride) {
    DWORD desc[6] = {size, usage, bind, cpu, misc, stride};
    void *made = NULL;
    DWORD answer = SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, desc, NULL, &made);
    put("buffer");
    put_value("bind", bind);
    put_value("hr", answer);
    done();
    return keep(made);
}

/* 口 0 から `many` までを、一つずつ取って書く。 */
static void slots(const char *name, DWORD take, DWORD many) {
    DWORD i;
    put(name);
    put(" ");
    for (i = 0; i < many; i++) {
        void *got = (void *)0x11;
        CTX(SLOTS_CALL, take)(context, i, 1, &got);
        shown(got);
    }
    done();
}

/* 口の範囲の決まり: `limit` は口の数。 */
static void edges(const char *name, DWORD set, DWORD take, DWORD limit, void *a, void *b) {
    const DWORD RANGES[][2] = {{0, 1}, {limit - 1, 1}, {limit, 0}, {2, limit - 2}, {0, limit}};
    static void *list[136], *none[136], *got[136];
    DWORD i, j;
    for (i = 0; i < 136; i++) {
        list[i] = i % 2 == 0 ? a : b;
    }
    put(name);
    done();
    for (i = 0; i < sizeof RANGES / sizeof RANGES[0]; i++) {
        DWORD first = RANGES[i][0], many = RANGES[i][1];
        CTX(SLOTS_CALL, set)(context, first, many, list);
        put_value("set.first", first);
        put_value("many", many);
        slots("", take, limit);
        removed("");
        CTX(SLOTS_CALL, set)(context, 0, limit, none);
    }
    CTX(SLOTS_CALL, set)(context, 0, limit, list);
    for (i = 0; i < sizeof RANGES / sizeof RANGES[0]; i++) {
        DWORD first = RANGES[i][0], many = RANGES[i][1];
        for (j = 0; j < 136; j++) {
            got[j] = (void *)0x11;
        }
        CTX(SLOTS_CALL, take)(context, first, many, got);
        put_value("get.first", first);
        put_value("many", many);
        put(" ");
        for (j = 0; j < limit + 2; j++) {
            shown(got[j]);
        }
        removed("");
        done();
    }
    put_value("count.a", count(a));
    put_value("count.b", count(b));
    done();
    CTX(SLOTS_CALL, set)(context, 0, limit, none);
}

static const struct {
    const char *name;
    DWORD set_buffers, get_buffers, set_samplers, get_samplers, set_resources, get_resources, set_ranges, get_ranges;
} STAGES[] = {
    {"vs", CONTEXT2_VS_SET_CONSTANT_BUFFERS, CONTEXT2_VS_GET_CONSTANT_BUFFERS, CONTEXT2_VS_SET_SAMPLERS, CONTEXT2_VS_GET_SAMPLERS, CONTEXT2_VS_SET_SHADER_RESOURCES, CONTEXT2_VS_GET_SHADER_RESOURCES, CONTEXT2_VS_SET_CONSTANT_BUFFERS1, CONTEXT2_VS_GET_CONSTANT_BUFFERS1},
    {"hs", CONTEXT2_HS_SET_CONSTANT_BUFFERS, CONTEXT2_HS_GET_CONSTANT_BUFFERS, CONTEXT2_HS_SET_SAMPLERS, CONTEXT2_HS_GET_SAMPLERS, CONTEXT2_HS_SET_SHADER_RESOURCES, CONTEXT2_HS_GET_SHADER_RESOURCES, CONTEXT2_HS_SET_CONSTANT_BUFFERS1, CONTEXT2_HS_GET_CONSTANT_BUFFERS1},
    {"ds", CONTEXT2_DS_SET_CONSTANT_BUFFERS, CONTEXT2_DS_GET_CONSTANT_BUFFERS, CONTEXT2_DS_SET_SAMPLERS, CONTEXT2_DS_GET_SAMPLERS, CONTEXT2_DS_SET_SHADER_RESOURCES, CONTEXT2_DS_GET_SHADER_RESOURCES, CONTEXT2_DS_SET_CONSTANT_BUFFERS1, CONTEXT2_DS_GET_CONSTANT_BUFFERS1},
    {"gs", CONTEXT2_GS_SET_CONSTANT_BUFFERS, CONTEXT2_GS_GET_CONSTANT_BUFFERS, CONTEXT2_GS_SET_SAMPLERS, CONTEXT2_GS_GET_SAMPLERS, CONTEXT2_GS_SET_SHADER_RESOURCES, CONTEXT2_GS_GET_SHADER_RESOURCES, CONTEXT2_GS_SET_CONSTANT_BUFFERS1, CONTEXT2_GS_GET_CONSTANT_BUFFERS1},
    {"ps", CONTEXT2_PS_SET_CONSTANT_BUFFERS, CONTEXT2_PS_GET_CONSTANT_BUFFERS, CONTEXT2_PS_SET_SAMPLERS, CONTEXT2_PS_GET_SAMPLERS, CONTEXT2_PS_SET_SHADER_RESOURCES, CONTEXT2_PS_GET_SHADER_RESOURCES, CONTEXT2_PS_SET_CONSTANT_BUFFERS1, CONTEXT2_PS_GET_CONSTANT_BUFFERS1},
    {"cs", CONTEXT2_CS_SET_CONSTANT_BUFFERS, CONTEXT2_CS_GET_CONSTANT_BUFFERS, CONTEXT2_CS_SET_SAMPLERS, CONTEXT2_CS_GET_SAMPLERS, CONTEXT2_CS_SET_SHADER_RESOURCES, CONTEXT2_CS_GET_SHADER_RESOURCES, CONTEXT2_CS_SET_CONSTANT_BUFFERS1, CONTEXT2_CS_GET_CONSTANT_BUFFERS1},
};

/* 口 0 と 1 の、バッファと見せる範囲。 */
static void ranged(const char *name, DWORD stage) {
    void *got[2] = {(void *)0x11, (void *)0x11};
    DWORD first[2] = {0xCCCCCCCC, 0xCCCCCCCC}, many[2] = {0xCCCCCCCC, 0xCCCCCCCC};
    CTX(RANGES_CALL, STAGES[stage].get_ranges)(context, 0, 2, got, first, NULL);
    shown(got[0]);
    shown(got[1]);
    CTX(RANGES_CALL, STAGES[stage].get_ranges)(context, 0, 2, got, NULL, many);
    put(" ");
    put(name);
    put(" ");
    shown(got[0]);
    shown(got[1]);
    put_words(first, 2);
    put_words(many, 2);
    done();
}

/* 定数のバッファの、一部だけを見せる範囲。 */
static void ranges(DWORD stage, void *a, void *b) {
    const DWORD PAIRS[][2] = {{0, 16}, {16, 16}, {16, 32}, {0, 8}, {8, 16}, {16, 8}, {0, 0}, {16, 0}, {0, 4096}, {16, 4096}, {0, 4112}, {4096, 16}, {0x10000, 16}, {0, 0x10000}, {0xFFFFFFF0, 32}, {1, 1}};
    DWORD i, first[2], many[2];
    void *pair[2] = {a, b}, *got[2];
    for (i = 0; i < sizeof PAIRS / sizeof PAIRS[0]; i++) {
        void *none[2] = {NULL, NULL};
        CTX(SLOTS_CALL, STAGES[stage].set_buffers)(context, 0, 2, none);
        first[0] = PAIRS[i][0];
        many[0] = PAIRS[i][1];
        first[1] = 32;
        many[1] = 16;
        CTX(RANGES_CALL, STAGES[stage].set_ranges)(context, 0, 2, pair, first, many);
        first[0] = first[1] = many[0] = many[1] = 0xCCCCCCCC;
        got[0] = got[1] = (void *)0x11;
        CTX(RANGES_CALL, STAGES[stage].get_ranges)(context, 0, 2, got, first, many);
        put(STAGES[stage].name);
        put_value("range.first", PAIRS[i][0]);
        put_value("many", PAIRS[i][1]);
        put(" ");
        shown(got[0]);
        shown(got[1]);
        put_words(first, 2);
        put_words(many, 2);
        removed("");
    }
    CTX(RANGES_CALL, STAGES[stage].set_ranges)(context, 0, 2, pair, NULL, NULL);
    ranged("range.null", stage);
    first[0] = first[1] = many[0] = many[1] = 16;
    pair[1] = NULL;
    CTX(RANGES_CALL, STAGES[stage].set_ranges)(context, 0, 2, pair, first, many);
    ranged("range.none", stage);
    CTX(SLOTS_CALL, STAGES[stage].set_buffers)(context, 0, 1, pair);
    ranged("range.whole", stage);
    pair[0] = NULL;
    CTX(SLOTS_CALL, STAGES[stage].set_buffers)(context, 0, 2, pair);
}

static void stage(DWORD at, void *constants, void *other, void *vertex, void *sampler, void *second, void *srv, void *srv2) {
    edges("constants", STAGES[at].set_buffers, STAGES[at].get_buffers, 14, constants, other);
    edges("samplers", STAGES[at].set_samplers, STAGES[at].get_samplers, 16, sampler, second);
    CTX(SLOTS_CALL, STAGES[at].set_buffers)(context, 2, 1, &vertex);
    slots("constants.vertex", STAGES[at].get_buffers, 4);
    removed("");
    ranges(at, constants, other);
    if (at == 5) {
        edges("resources", STAGES[at].set_resources, STAGES[at].get_resources, 128, srv, srv2);
    }
}

static void vertices(const char *name, DWORD many) {
    DWORD i, stride, offset;
    put(name);
    for (i = 0; i < many; i++) {
        void *got = (void *)0x11;
        stride = offset = 0xCCCCCCCC;
        CTX(VERTEX_CALL, CONTEXT2_IA_GET_VERTEX_BUFFERS)(context, i, 1, &got, &stride, &offset);
        put(" ");
        shown(got);
        put(":");
        put_hex(stride);
        put(":");
        put_hex(offset);
    }
    done();
}

static void input(void *constants, void *vertex, void *index) {
    const DWORD RANGES[][2] = {{0, 2}, {31, 1}, {32, 0}, {3, 29}, {0, 32}};
    const DWORD FORMATS[] = {0, 57, 42, 56, 62, 28, 3, 0xFFFF};
    const DWORD PLACES[] = {0, 1, 2, 3, 4, 64, 65, 0x1000, 0xFFFFFFFF};
    static void *list[40], *none[40];
    static DWORD strides[40], offsets[40];
    DWORD i, word, place;
    void *got;
    for (i = 0; i < 40; i++) {
        list[i] = i % 2 == 0 ? vertex : index;
        strides[i] = i * 4;
        offsets[i] = i;
    }
    vertices("vertices.none", 2);
    for (i = 0; i < sizeof RANGES / sizeof RANGES[0]; i++) {
        put_value("vertices.first", RANGES[i][0]);
        put_value("many", RANGES[i][1]);
        CTX(VERTEX_CALL, CONTEXT2_IA_SET_VERTEX_BUFFERS)(context, RANGES[i][0], RANGES[i][1], list, strides, offsets);
        vertices("", 32);
        CTX(VERTEX_CALL, CONTEXT2_IA_SET_VERTEX_BUFFERS)(context, 0, 32, none, offsets, offsets);
    }
    vertices("vertices.cleared", 32);
    strides[0] = 2048;
    strides[1] = 2049;
    strides[2] = 0xFFFFFFFF;
    offsets[0] = 0x10000;
    offsets[1] = 0xFFFFFFFF;
    list[3] = constants;
    CTX(VERTEX_CALL, CONTEXT2_IA_SET_VERTEX_BUFFERS)(context, 0, 4, list, strides, offsets);
    vertices("vertices.odd", 4);
    removed("vertices");
    strides[0] = 16;
    offsets[0] = 32;
    CTX(VERTEX_CALL, CONTEXT2_IA_SET_VERTEX_BUFFERS)(context, 0, 1, list, strides, offsets);
    word = place = 0xCCCCCCCC;
    got = (void *)0x11;
    CTX(VERTEX_CALL, CONTEXT2_IA_GET_VERTEX_BUFFERS)(context, 0, 1, &got, NULL, NULL);
    CTX(VERTEX_CALL, CONTEXT2_IA_GET_VERTEX_BUFFERS)(context, 0, 1, NULL, &word, NULL);
    CTX(VERTEX_CALL, CONTEXT2_IA_GET_VERTEX_BUFFERS)(context, 0, 1, NULL, NULL, &place);
    put("vertices.single ");
    shown(got);
    put_value("stride", word);
    put_value("offset", place);
    put_value("count", count(vertex));
    done();
    CTX(VERTEX_CALL, CONTEXT2_IA_SET_VERTEX_BUFFERS)(context, 0, 32, none, strides, offsets);
    for (i = 0; i < sizeof FORMATS / sizeof FORMATS[0] + sizeof PLACES / sizeof PLACES[0] + 3; i++) {
        DWORD format = i < 8 ? FORMATS[i] : 57, at = i < 8 ? 0 : i < 17 ? PLACES[i - 8] : 2;
        void *from = i < 17 ? index : i == 17 ? NULL : i == 18 ? vertex : constants;
        CTX(INDEX_CALL, CONTEXT2_IA_SET_INDEX_BUFFER)(context, from, format, at);
        word = place = 0xCCCCCCCC;
        got = (void *)0x11;
        CTX(INDEX_TAKE, CONTEXT2_IA_GET_INDEX_BUFFER)(context, &got, &word, &place);
        put("index");
        put_value("format", format);
        put_value("offset", at);
        put(" ");
        shown(got);
        put_value("format", word);
        put_value("offset", place);
        removed("");
    }
    CTX(INDEX_CALL, CONTEXT2_IA_SET_INDEX_BUFFER)(context, NULL, 0, 0);
    CTX(WORD_TAKE, CONTEXT2_IA_GET_PRIMITIVE_TOPOLOGY)(context, &word);
    put_value("topology.none", word);
    done();
    for (i = 0; i < 70; i++) {
        CTX(WORD_CALL, CONTEXT2_IA_SET_PRIMITIVE_TOPOLOGY)(context, i);
        word = 0xCCCCCCCC;
        CTX(WORD_TAKE, CONTEXT2_IA_GET_PRIMITIVE_TOPOLOGY)(context, &word);
        put_value("topology", i);
        put_value("got", word);
        done();
    }
    CTX(WORD_CALL, CONTEXT2_IA_SET_PRIMITIVE_TOPOLOGY)(context, 0xFFFFFFFF);
    CTX(WORD_TAKE, CONTEXT2_IA_GET_PRIMITIVE_TOPOLOGY)(context, &word);
    put_value("topology.huge", word);
    done();
}

static void streams(const char *name) {
    void *got[4] = {(void *)0x11, (void *)0x11, (void *)0x11, (void *)0x11};
    DWORD i;
    CTX(STREAM_TAKE, CONTEXT2_SO_GET_TARGETS)(context, 4, got);
    put(name);
    put(" ");
    for (i = 0; i < 4; i++) {
        shown(got[i]);
    }
    done();
}

/* 流し出す先と、同じバッファを読む口。 */
static void output(void *stream, void *second, void *vertex) {
    void *pair[5] = {stream, second, NULL, NULL, stream}, *one = stream, *none[4] = {NULL, NULL, NULL, NULL};
    DWORD offsets[5] = {0, 4, 0, 0, 0}, i;
    streams("streams.none");
    CTX(STREAM_CALL, CONTEXT2_SO_SET_TARGETS)(context, 2, pair, offsets);
    streams("streams.two");
    CTX(STREAM_CALL, CONTEXT2_SO_SET_TARGETS)(context, 1, pair, NULL);
    streams("streams.one");
    CTX(STREAM_CALL, CONTEXT2_SO_SET_TARGETS)(context, 4, pair, offsets);
    streams("streams.four");
    pair[1] = stream;
    CTX(STREAM_CALL, CONTEXT2_SO_SET_TARGETS)(context, 2, pair, offsets);
    streams("streams.twice");
    pair[1] = vertex;
    CTX(STREAM_CALL, CONTEXT2_SO_SET_TARGETS)(context, 2, pair, offsets);
    streams("streams.vertex");
    CTX(STREAM_CALL, CONTEXT2_SO_SET_TARGETS)(context, 0, NULL, NULL);
    streams("streams.zero");
    CTX(STREAM_CALL, CONTEXT2_SO_SET_TARGETS)(context, 4, none, offsets);
    /* 流し出す先に結び付けた後で、頂点・番号・定数の口へ。 */
    offsets[0] = 0;
    CTX(STREAM_CALL, CONTEXT2_SO_SET_TARGETS)(context, 1, &one, offsets);
    CTX(VERTEX_CALL, CONTEXT2_IA_SET_VERTEX_BUFFERS)(context, 0, 1, &one, offsets, offsets);
    vertices("stream.then.vertex", 1);
    streams("stream.after.vertex");
    CTX(INDEX_CALL, CONTEXT2_IA_SET_INDEX_BUFFER)(context, one, 57, 0);
    {
        void *got = (void *)0x11;
        CTX(INDEX_TAKE, CONTEXT2_IA_GET_INDEX_BUFFER)(context, &got, &i, &i);
        put("stream.then.index ");
        shown(got);
        done();
    }
    CTX(SLOTS_CALL, CONTEXT2_VS_SET_CONSTANT_BUFFERS)(context, 0, 1, &one);
    slots("stream.then.constants", CONTEXT2_VS_GET_CONSTANT_BUFFERS, 1);
    CTX(STREAM_CALL, CONTEXT2_SO_SET_TARGETS)(context, 0, NULL, NULL);
    CTX(VERTEX_CALL, CONTEXT2_IA_SET_VERTEX_BUFFERS)(context, 0, 1, &one, offsets, offsets);
    CTX(INDEX_CALL, CONTEXT2_IA_SET_INDEX_BUFFER)(context, one, 57, 0);
    CTX(SLOTS_CALL, CONTEXT2_VS_SET_CONSTANT_BUFFERS)(context, 0, 1, &one);
    CTX(STREAM_CALL, CONTEXT2_SO_SET_TARGETS)(context, 1, &one, offsets);
    vertices("vertex.then.stream", 1);
    {
        void *got = (void *)0x11;
        CTX(INDEX_TAKE, CONTEXT2_IA_GET_INDEX_BUFFER)(context, &got, &i, &i);
        put("index.then.stream ");
        shown(got);
        done();
    }
    slots("constants.then.stream", CONTEXT2_VS_GET_CONSTANT_BUFFERS, 1);
    streams("stream.last");
}

/* 計算の段の順番の無い見え方と、読む口。 */
static void unordered(void *uav, void *uav2, void *srv, void *vertex) {
    void *pair[2] = {uav, uav2}, *none[8] = {NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL}, *target[1] = {NULL};
    void *got[2] = {(void *)0x11, (void *)0x11};
    DWORD counts[2] = {0xFFFFFFFF, 0xFFFFFFFF}, zero[2] = {0, 0};
    typedef void(WINAPI * UAV_CALL)(void *context, DWORD first, DWORD many, void **views, const DWORD *counts);
    slots("unordered.none", CONTEXT2_CS_GET_UNORDERED_ACCESS_VIEWS, 8);
    CTX(UAV_CALL, CONTEXT2_CS_SET_UNORDERED_ACCESS_VIEWS)(context, 0, 2, pair, counts);
    slots("unordered.two", CONTEXT2_CS_GET_UNORDERED_ACCESS_VIEWS, 8);
    CTX(UAV_CALL, CONTEXT2_CS_SET_UNORDERED_ACCESS_VIEWS)(context, 4, 1, pair, NULL);
    slots("unordered.again", CONTEXT2_CS_GET_UNORDERED_ACCESS_VIEWS, 8);
    CTX(UAV_CALL, CONTEXT2_CS_SET_UNORDERED_ACCESS_VIEWS)(context, 7, 2, pair, NULL);
    slots("unordered.edge", CONTEXT2_CS_GET_UNORDERED_ACCESS_VIEWS, 64);
    CTX(UAV_CALL, CONTEXT2_CS_SET_UNORDERED_ACCESS_VIEWS)(context, 63, 1, pair, NULL);
    slots("unordered.last", CONTEXT2_CS_GET_UNORDERED_ACCESS_VIEWS, 64);
    pair[1] = uav;
    CTX(UAV_CALL, CONTEXT2_CS_SET_UNORDERED_ACCESS_VIEWS)(context, 0, 2, pair, NULL);
    slots("unordered.twice", CONTEXT2_CS_GET_UNORDERED_ACCESS_VIEWS, 8);
    pair[1] = uav2;
    CTX(SLOTS_CALL, CONTEXT2_CS_SET_SHADER_RESOURCES)(context, 0, 1, &srv);
    slots("unordered.then.resource", CONTEXT2_CS_GET_SHADER_RESOURCES, 1);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &srv);
    slots("unordered.then.pixel", CONTEXT2_PS_GET_SHADER_RESOURCES, 1);
    CTX(UAV_CALL, CONTEXT2_CS_SET_UNORDERED_ACCESS_VIEWS)(context, 0, 8, none, NULL);
    CTX(UAV_CALL, CONTEXT2_CS_SET_UNORDERED_ACCESS_VIEWS)(context, 63, 1, none, NULL);
    CTX(SLOTS_CALL, CONTEXT2_CS_SET_SHADER_RESOURCES)(context, 0, 1, &srv);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &srv);
    CTX(UAV_CALL, CONTEXT2_CS_SET_UNORDERED_ACCESS_VIEWS)(context, 0, 1, pair, zero);
    slots("resource.then.unordered", CONTEXT2_CS_GET_SHADER_RESOURCES, 1);
    slots("pixel.then.unordered", CONTEXT2_PS_GET_SHADER_RESOURCES, 1);
    slots("unordered.last", CONTEXT2_CS_GET_UNORDERED_ACCESS_VIEWS, 2);
    CTX(TARGETS_BOTH, CONTEXT2_OM_SET_RENDER_TARGETS_AND_UNORDERED_ACCESS_VIEWS)(context, 0, target, NULL, 0, 2, pair, zero);
    CTX(TARGETS_BOTH_TAKE, CONTEXT2_OM_GET_RENDER_TARGETS_AND_UNORDERED_ACCESS_VIEWS)(context, 0, NULL, NULL, 0, 2, got);
    put("output.unordered ");
    shown(got[0]);
    shown(got[1]);
    done();
    slots("compute.after.output", CONTEXT2_CS_GET_UNORDERED_ACCESS_VIEWS, 2);
    CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 0, NULL, NULL);
    got[0] = got[1] = (void *)0x11;
    CTX(TARGETS_BOTH_TAKE, CONTEXT2_OM_GET_RENDER_TARGETS_AND_UNORDERED_ACCESS_VIEWS)(context, 0, NULL, NULL, 0, 2, got);
    put("output.unordered.after ");
    shown(got[0]);
    shown(got[1]);
    put_value("count", count(uav));
    put_value("vertex", count(vertex));
    done();
}

static void state(void *cull) {
    void *got = (void *)0x11;
    BOOL value = 5;
    DWORD desc[2] = {5, 0};
    void *predicate = NULL, *other = NULL;
    CTX(TAKE, CONTEXT2_RS_GET_STATE)(context, &got);
    put("raster.none ");
    shown(got);
    CTX(ONE_CALL, CONTEXT2_RS_SET_STATE)(context, cull);
    got = (void *)0x11;
    CTX(TAKE, CONTEXT2_RS_GET_STATE)(context, &got);
    shown(got);
    put_value("count", count(cull));
    CTX(ONE_CALL, CONTEXT2_RS_SET_STATE)(context, NULL);
    got = (void *)0x11;
    CTX(TAKE, CONTEXT2_RS_GET_STATE)(context, &got);
    shown(got);
    done();
    got = (void *)0x11;
    CTX(PREDICATE_TAKE, CONTEXT2_GET_PREDICATION)(context, &got, &value);
    put("predicate.none ");
    shown(got);
    put_value("value", (DWORD)value);
    put_value("make", SLOT(MAKE, device, DEVICE3_CREATE_PREDICATE)(device, desc, &predicate));
    keep(predicate);
    put_value("null", SLOT(MAKE, device, DEVICE3_CREATE_PREDICATE)(device, desc, NULL));
    done();
    for (desc[0] = 0; desc[0] < 18; desc[0]++) {
        for (desc[1] = 0; desc[1] < 3; desc[1]++) {
            other = (void *)0x11;
            put_value("predicate.type", desc[0]);
            put_value("flags", desc[1]);
            put_value("hr", SLOT(MAKE, device, DEVICE3_CREATE_PREDICATE)(device, desc, &other));
            put_value("null", other == NULL);
            if (other != NULL && other != (void *)0x11) {
                put_value("release", SLOT(COUNT, other, RELEASE)(other));
            }
            done();
        }
    }
    CTX(PREDICATE_CALL, CONTEXT2_SET_PREDICATION)(context, predicate, 7);
    got = (void *)0x11;
    CTX(PREDICATE_TAKE, CONTEXT2_GET_PREDICATION)(context, &got, &value);
    put("predicate.set ");
    shown(got);
    put_value("value", (DWORD)value);
    put_value("count", count(predicate));
    CTX(PREDICATE_CALL, CONTEXT2_SET_PREDICATION)(context, NULL, 1);
    got = (void *)0x11;
    CTX(PREDICATE_TAKE, CONTEXT2_GET_PREDICATION)(context, &got, &value);
    shown(got);
    put_value("value", (DWORD)value);
    done();
}

void entry(void) {
    DWORD sampler[13] = {0x15, 1, 1, 1, 0, 1, 1, 0, 0, 0, 0, 0, 0x7F7FFFFF}, raster[10] = {3, 1, 0, 0, 0, 0, 1, 0, 0, 0}, i;
    DWORD view[6] = {29, 1, 0, 16, 0, 0}, srv_desc[6] = {29, 1, 0, 16, 0, 0};
    void *a = NULL, *b = NULL, *cull = NULL, *constants, *other, *vertex, *index, *stream, *second, *raw, *raw2, *srv = NULL, *srv2 = NULL, *uav = NULL, *uav2 = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11slots: start\r\n");
    open_device();
    constants = buffer(256, USAGE_DEFAULT, BIND_CB, 0, 0, 0);
    other = buffer(1024, USAGE_DYNAMIC, BIND_CB, CPU_WRITE, 0, 0);
    vertex = buffer(64, USAGE_DEFAULT, BIND_VB, 0, 0, 0);
    index = buffer(64, USAGE_DEFAULT, BIND_IB, 0, 0, 0);
    stream = buffer(64, USAGE_DEFAULT, BIND_SO | BIND_VB | BIND_IB, 0, 0, 0);
    second = buffer(64, USAGE_DEFAULT, BIND_SO | BIND_VB, 0, 0, 0);
    raw = buffer(64, USAGE_DEFAULT, BIND_SRV | BIND_UAV, 0, 0, 0);
    raw2 = buffer(64, USAGE_DEFAULT, BIND_SRV | BIND_UAV, 0, 0, 0);
    view[0] = srv_desc[0] = 42;
    put_value("sampler", SLOT(MAKE, device, DEVICE3_CREATE_SAMPLER_STATE)(device, sampler, &a));
    sampler[0] = 0;
    put_value("sampler", SLOT(MAKE, device, DEVICE3_CREATE_SAMPLER_STATE)(device, sampler, &b));
    put_value("raster", SLOT(MAKE, device, DEVICE3_CREATE_RASTERIZER_STATE)(device, raster, &cull));
    put_value("srv", SLOT(MAKE_VIEW, device, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, raw, srv_desc, &srv));
    put_value("srv", SLOT(MAKE_VIEW, device, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, raw2, srv_desc, &srv2));
    put_value("uav", SLOT(MAKE_VIEW, device, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW)(device, raw, view, &uav));
    put_value("uav", SLOT(MAKE_VIEW, device, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW)(device, raw2, view, &uav2));
    done();
    keep(a);
    keep(b);
    keep(cull);
    keep(srv);
    keep(srv2);
    keep(uav);
    keep(uav2);
    for (i = 0; i < NAMED; i++) {
        put(STAGES[i].name);
        done();
        stage(i, constants, other, vertex, a, b, srv, srv2);
        removed("stage");
    }
    input(constants, vertex, index);
    removed("input");
    output(stream, second, vertex);
    removed("output");
    unordered(uav, uav2, srv, vertex);
    removed("unordered");
    state(cull);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SAMPLERS)(context, 0, 1, &a);
    CTX(ONE_CALL, CONTEXT2_RS_SET_STATE)(context, cull);
    CTX(PLAIN_CALL, CONTEXT2_CLEAR_STATE)(context);
    slots("cleared.samplers", CONTEXT2_PS_GET_SAMPLERS, 1);
    streams("cleared.streams");
    vertices("cleared.vertices", 1);
    CTX(WORD_TAKE, CONTEXT2_IA_GET_PRIMITIVE_TOPOLOGY)(context, &i);
    put_value("cleared.topology", i);
    done();
    for (i = 0; i < names; i++) {
        put_value("release", SLOT(COUNT, named[i], RELEASE)(named[i]));
    }
    done();
    put_value("context.release", SLOT(COUNT, context, RELEASE)(context));
    put_value("device.release", SLOT(COUNT, device, RELEASE)(device));
    put("\r\nd3d11slots: end\r\n");
    ExitProcess(42);
}
