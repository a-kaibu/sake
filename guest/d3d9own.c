/*
 * Direct3D 9 の資源と頂点の宣言の規則 (d3d9): 装置を返すこと・持たせるデータ・優先度・段の限り・ミップの作り方・他のインターフェイス、
 * 据えた頂点の宣言と頂点の形の関係、インデックスのバッファ、作るだけの面と塗ること。
 */
#include "d3d9target.h"

typedef struct {
    DWORD a, b, c, d;
} UUID;

static const UUID IID_UNKNOWN = {0x00000000u, 0x00000000u, 0x000000C0u, 0x46000000u};
static const UUID IID_D3D9 = {0x81BDCBCAu, 0x426D64D4u, 0x01AD8DAEu, 0x5C27F447u};
static const UUID IID_DEVICE = {0xD0223B96u, 0x43FDBF7Au, 0x3BA4BD92u, 0xEBB9820Du};
static const UUID IID_RESOURCE = {0x05EEC05Du, 0x43628F7Du, 0xBAD199B9u, 0x04C757F3u};
static const UUID IID_BASETEXTURE = {0x580CA87Eu, 0x4D541D3Cu, 0xD3B71D99u, 0xCE98C2E3u};
static const UUID IID_TEXTURE = {0x85C31227u, 0x4F003DE5u, 0x1AF13A9Bu, 0xB5188CC3u};
static const UUID IID_SURFACE = {0x0CFBAF3Au, 0x429A9FF6u, 0x79A2B399u, 0x9BB8F86Au};
static const UUID IID_VERTEXBUFFER = {0xB64BB1B5u, 0x4DF6FD70u, 0xD01991BFu, 0xE35524A1u};
static const UUID IID_INDEXBUFFER = {0x7C9DD65Eu, 0x4529D3F7u, 0x5878EEACu, 0x35DEAC30u};
static const UUID IID_DECLARATION = {0xDD13C59Cu, 0x409836FAu, 0xEDC7FBA8u, 0x4685DC39u};
static const UUID NAMES[] = {
    {1, 2, 3, 4},
    {5, 6, 7, 8},
};

/* 前に呼んだ方法の後の最後のエラー。見たら 1234 に戻す。 */
static void last(const char *name) {
    put("last.");
    line(name, GetLastError());
    SetLastError(1234);
}

/* 出力の番地が何か。 */
static DWORD what(void *made) {
    return made == NULL ? 0u : (made == (void *)0xCCCCCCCCu ? 2u : 1u);
}

static void query(const char *name, void *object, const UUID *iid) {
    void *made = (void *)0xCCCCCCCCu;
    DWORD words[2];
    DWORD hr = SLOT(CALL2, object, 0)(object, (DWORD)iid, (DWORD)&made);
    words[0] = what(made);
    words[1] = made == object;
    d3d_words(name, hr, words, 2);
    if (hr == 0) {
        d3d_release(" release", made);
    }
}

static void queries(const char *name, void *object) {
    put(name);
    put("\r\n");
    query(" unknown", object, &IID_UNKNOWN);
    query(" d3d9", object, &IID_D3D9);
    query(" device", object, &IID_DEVICE);
    query(" resource", object, &IID_RESOURCE);
    query(" base", object, &IID_BASETEXTURE);
    query(" texture", object, &IID_TEXTURE);
    query(" surface", object, &IID_SURFACE);
    query(" vertices", object, &IID_VERTEXBUFFER);
    query(" indices", object, &IID_INDEXBUFFER);
    query(" declaration", object, &IID_DECLARATION);
    query(" other", object, &NAMES[0]);
}

static void data_get(void *object, DWORD name, DWORD size) {
    DWORD got[4];
    DWORD hr;
    DWORD room = size;
    d3d_fill(got, 4, 0xCCCCCCCCu);
    hr = SLOT(CALL3, object, SURFACE9_GET_PRIVATE_DATA)(object, (DWORD)&NAMES[name], (DWORD)got, (DWORD)&room);
    put(" data.get.");
    put_hex(size);
    put(" room=");
    put_hex(room);
    d3d_words("", hr, got, 4);
}

/* 資源に共通の方法。番号は面・テクスチャ・頂点バッファで同じ。 */
static void resource(const char *name, void *object) {
    static const DWORD values[] = {0x11111111u, 0x22222222u, 0x33333333u};
    void *made = NULL;
    DWORD room = 4;
    put(name);
    put("\r\n");
    line(" device", SLOT(CALL1, object, SURFACE9_GET_DEVICE)(object, (DWORD)&made));
    line(" device.same", made == dev);
    line(" device.refs", count_of(dev));
    d3d_release(" device.release", made);
    line(" priority", SLOT(CALL0, object, SURFACE9_GET_PRIORITY)(object));
    line(" priority.set", SLOT(CALL1, object, SURFACE9_SET_PRIORITY)(object, 7));
    line(" priority.set", SLOT(CALL1, object, SURFACE9_SET_PRIORITY)(object, 9));
    line(" priority", SLOT(CALL0, object, SURFACE9_GET_PRIORITY)(object));
    data_get(object, 0, 16);
    line(" data.free.none", SLOT(CALL1, object, SURFACE9_FREE_PRIVATE_DATA)(object, (DWORD)&NAMES[0]));
    line(" data.set", SLOT(CALL4, object, SURFACE9_SET_PRIVATE_DATA)(object, (DWORD)&NAMES[0], (DWORD)values, 12, 0));
    data_get(object, 0, 16);
    data_get(object, 0, 12);
    data_get(object, 0, 8);
    data_get(object, 0, 0);
    data_get(object, 1, 16);
    line(" data.size", SLOT(CALL3, object, SURFACE9_GET_PRIVATE_DATA)(object, (DWORD)&NAMES[0], 0, (DWORD)&room));
    line(" data.size.room", room);
    line(" data.set.short", SLOT(CALL4, object, SURFACE9_SET_PRIVATE_DATA)(object, (DWORD)&NAMES[0], (DWORD)&values[1], 4, 0));
    data_get(object, 0, 16);
    line(" data.set.zero", SLOT(CALL4, object, SURFACE9_SET_PRIVATE_DATA)(object, (DWORD)&NAMES[1], (DWORD)values, 0, 0));
    data_get(object, 1, 16);
    line(" data.free", SLOT(CALL1, object, SURFACE9_FREE_PRIVATE_DATA)(object, (DWORD)&NAMES[0]));
    data_get(object, 0, 16);
    /* 持たせたオブジェクトの参照 (D3DSPD_IUNKNOWN)。 */
    line(" unknown.refs", count_of(d3d));
    line(" unknown.size", SLOT(CALL4, object, SURFACE9_SET_PRIVATE_DATA)(object, (DWORD)&NAMES[0], (DWORD)d3d, 8, 1));
    line(" unknown.set", SLOT(CALL4, object, SURFACE9_SET_PRIVATE_DATA)(object, (DWORD)&NAMES[0], (DWORD)d3d, 4, 1));
    line(" unknown.refs", count_of(d3d));
    made = NULL;
    room = 4;
    line(" unknown.get", SLOT(CALL3, object, SURFACE9_GET_PRIVATE_DATA)(object, (DWORD)&NAMES[0], (DWORD)&made, (DWORD)&room));
    line(" unknown.same", made == d3d);
    line(" unknown.refs", count_of(d3d));
    if (made == d3d) {
        d3d_release(" unknown.release", made);
    }
    line(" unknown.free", SLOT(CALL1, object, SURFACE9_FREE_PRIVATE_DATA)(object, (DWORD)&NAMES[0]));
    line(" unknown.refs", count_of(d3d));
    /* 持たせたまま消える。 */
    line(" unknown.set", SLOT(CALL4, object, SURFACE9_SET_PRIVATE_DATA)(object, (DWORD)&NAMES[0], (DWORD)d3d, 4, 1));
    SLOT(CALL0, object, SURFACE9_PRE_LOAD)(object);
}

static void levels(const char *name, DWORD usage, DWORD pool, DWORD count) {
    static const DWORD lods[] = {1, 2, 3, 100, 0};
    static const DWORD filters[] = {0, 1, 2, 3, 4, 9};
    void *made = NULL;
    DWORD i;
    line(name, SLOT(CALL8, dev, DEVICE9_CREATE_TEXTURE)(dev, 8, 8, count, usage, D3DFMT_A8R8G8B8, pool, (DWORD)&made, 0));
    if (made == NULL) {
        return;
    }
    line(" count", SLOT(CALL0, made, TEXTURE9_GET_LEVEL_COUNT)(made));
    line(" lod", SLOT(CALL0, made, TEXTURE9_GET_LOD)(made));
    for (i = 0; i < 5; i++) {
        line(" lod.set", SLOT(CALL1, made, TEXTURE9_SET_LOD)(made, lods[i]));
        line(" lod", SLOT(CALL0, made, TEXTURE9_GET_LOD)(made));
    }
    line(" filter", SLOT(CALL0, made, TEXTURE9_GET_AUTO_GEN_FILTER_TYPE)(made));
    for (i = 0; i < 6; i++) {
        line(" filter.set", SLOT(CALL1, made, TEXTURE9_SET_AUTO_GEN_FILTER_TYPE)(made, filters[i]));
        line(" filter", SLOT(CALL0, made, TEXTURE9_GET_AUTO_GEN_FILTER_TYPE)(made));
    }
    SLOT(CALL0, made, TEXTURE9_GENERATE_MIP_SUB_LEVELS)(made);
    d3d_release(" release", made);
}

static void containers(void) {
    static const UUID *const iids[] = {&IID_UNKNOWN, &IID_TEXTURE, &IID_BASETEXTURE, &IID_RESOURCE, &IID_DEVICE, &IID_D3D9, &NAMES[0]};
    void *texture = texture_of(16, 16, 0, D3DFMT_X8R8G8B8, MANAGED);
    void *level = NULL;
    void *of[2];
    DWORD i, k;
    SLOT(CALL2, texture, TEXTURE9_GET_SURFACE_LEVEL)(texture, 0, (DWORD)&level);
    of[0] = level;
    of[1] = memory;
    for (k = 0; k < 2; k++) {
        line("container", k);
        for (i = 0; i < 7; i++) {
            void *made = (void *)0xCCCCCCCCu;
            DWORD words[3];
            DWORD hr = SLOT(CALL2, of[k], SURFACE9_GET_CONTAINER)(of[k], (DWORD)iids[i], (DWORD)&made);
            words[0] = what(made);
            words[1] = made == texture;
            words[2] = made == dev;
            d3d_words(" of", hr, words, 3);
            if (hr == 0) {
                d3d_release(" release", made);
            }
        }
    }
    d3d_release("container.level", level);
    d3d_release("container.texture", texture);
}

/* 宣言の要素を書く。 */
static void elements(const char *name, void *declaration) {
    DWORD words[2 * 65];
    DWORD count = 0xCCCCCCCCu;
    DWORD hr = SLOT(CALL2, declaration, DECLARATION9_GET_DECLARATION)(declaration, 0, (DWORD)&count);
    d3d_words(name, hr, &count, 1);
    if (count > 65) {
        return;
    }
    d3d_fill(words, 2 * 65, 0xCCCCCCCCu);
    hr = SLOT(CALL2, declaration, DECLARATION9_GET_DECLARATION)(declaration, (DWORD)words, (DWORD)&count);
    d3d_words(" elements", hr, words, 2 * count);
}

/* 今据えた宣言と頂点の形。 */
static void vertex_form(const char *name) {
    void *made = (void *)0xCCCCCCCCu;
    DWORD fvf = 0xCCCCCCCCu;
    DWORD words[2];
    DWORD hr = SLOT(CALL1, dev, DEVICE9_GET_VERTEX_DECLARATION)(dev, (DWORD)&made);
    words[0] = what(made);
    words[1] = words[0] == 1 ? count_of(made) : 0;
    d3d_words(name, hr, words, 2);
    d3d_words(" fvf", SLOT(CALL1, dev, DEVICE9_GET_FVF)(dev, (DWORD)&fvf), &fvf, 1);
    if (words[0] == 1) {
        elements(" get", made);
        d3d_release(" release", made);
    }
}

static void declarations(void) {
    /* 位置と色とテクスチャの座標、FVF に無い接線、FVF に直せる並びの三つ。 */
    static const DWORD lists[3][10] = {
        {0x00000000u, 0x00000002u, 0x000C0000u, 0x000A0004u, 0x00100000u, 0x00050001u, 0xFFu, 0x11u, 0, 0},
        {0x00000000u, 0x00000002u, 0x000C0000u, 0x00060002u, 0x00180000u, 0x00030002u, 0xFFu, 0x11u, 0, 0},
        {0x00000000u, 0x00090003u, 0x00100000u, 0x000A0004u, 0xFFu, 0x11u, 0, 0, 0, 0},
    };
    static const DWORD forms[] = {
        0x002, 0x042, 0x142, 0x112, 0x152, 0x212, 0x1C4, 0x144, 0x004, 0x044, 0x006, 0x116, 0x118A, 0x008, 0x00E, 0x100E, 0x800E,
        0x4002, 0x10142, 0x20142, 0x30142, 0x50242, 0x802, 0x062, 0x1E2,
    };
    void *made[3];
    DWORD i;
    vertex_form("form.first");
    line("fvf.set.zero", SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, 0));
    vertex_form("form.first.zero");
    for (i = 0; i < 3; i++) {
        line("declaration", SLOT(CALL2, dev, DEVICE9_CREATE_VERTEX_DECLARATION)(dev, (DWORD)lists[i], (DWORD)&made[i]));
        elements("declaration.made", made[i]);
    }
    line("declaration.set", SLOT(CALL1, dev, DEVICE9_SET_VERTEX_DECLARATION)(dev, (DWORD)made[0]));
    line("declaration.refs", count_of(made[0]));
    vertex_form("form.declared");
    line("declaration.set", SLOT(CALL1, dev, DEVICE9_SET_VERTEX_DECLARATION)(dev, (DWORD)made[1]));
    vertex_form("form.tangent");
    line("declaration.set", SLOT(CALL1, dev, DEVICE9_SET_VERTEX_DECLARATION)(dev, (DWORD)made[2]));
    vertex_form("form.transformed");
    line("fvf.set.zero", SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, 0));
    vertex_form("form.zero");
    for (i = 0; i < sizeof(forms) / sizeof(forms[0]); i++) {
        put("fvf.set.");
        put_hex(forms[i]);
        line("", SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, forms[i]));
        vertex_form("form");
    }
    line("declaration.set.null", SLOT(CALL1, dev, DEVICE9_SET_VERTEX_DECLARATION)(dev, 0));
    vertex_form("form.null");
    line("fvf.set.zero", SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, 0));
    vertex_form("form.null.zero");
    line("declaration.set", SLOT(CALL1, dev, DEVICE9_SET_VERTEX_DECLARATION)(dev, (DWORD)made[0]));
    for (i = 0; i < 3; i++) {
        d3d_release("declaration.release", made[i]);
    }
    vertex_form("form.released");
    line("fvf.set", SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, 0x144));
    line("fvf.set.zero", SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, 0));
    vertex_form("form.cleared");
    line("fvf.set", SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, 0x144));
    line("device.refs", count_of(dev));
}

/* 頂点の形 fvf を据えたときの答えと、返る宣言の要素と形を一つの数にまとめる (FNV-1a を 32 ビットごとに)。 */
static DWORD form_of(DWORD fvf) {
    DWORD words[2 * 65];
    DWORD count = 65;
    DWORD back = 0;
    DWORD sum = 0x811C9DC5u;
    DWORD i;
    void *made = NULL;
    sum = (sum ^ SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, fvf)) * 0x01000193u;
    SLOT(CALL1, dev, DEVICE9_GET_FVF)(dev, (DWORD)&back);
    sum = (sum ^ back) * 0x01000193u;
    SLOT(CALL1, dev, DEVICE9_GET_VERTEX_DECLARATION)(dev, (DWORD)&made);
    if (made == NULL) {
        return sum;
    }
    SLOT(CALL2, made, DECLARATION9_GET_DECLARATION)(made, (DWORD)words, (DWORD)&count);
    for (i = 0; i < 2 * count; i++) {
        sum = (sum ^ words[i]) * 0x01000193u;
    }
    SLOT(CALL0, made, 2)(made);
    return sum;
}

/* 位置の形・最後の重み・法線と点の大きさと色・テクスチャの座標の数の、全ての組。 */
static void all_forms(void) {
    static const DWORD places[] = {0x002, 0x004, 0x006, 0x008, 0x00A, 0x00C, 0x00E, 0x4002};
    static const DWORD weights[] = {0, 0x1000, 0x8000};
    static const DWORD odd[] = {0x001, 0x003, 0x010, 0x140, 0x4004, 0x9002, 0x902, 0xF02, 0x2002, 0x10002, 0xFFFF0802, 0x55550802, 0xAAAA0802, 0x1B1B0402};
    DWORD row[8];
    DWORD p, w, t, flags;
    for (p = 0; p < 8; p++) {
        for (w = 0; w < 3; w++) {
            for (t = 0; t < 3; t++) {
                put("forms.");
                put_hex(places[p] | weights[w] | (t << 8));
                for (flags = 0; flags < 16; flags++) {
                    row[flags & 7] = form_of(places[p] | weights[w] | (t << 8) | (flags << 4));
                    if ((flags & 7) == 7) {
                        d3d_words("", flags, row, 8);
                    }
                }
            }
        }
    }
    for (p = 0; p < sizeof(odd) / sizeof(odd[0]); p++) {
        row[0] = SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, 0x142);
        row[1] = SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, odd[p]);
        row[2] = form_of(odd[p]);
        put("forms.odd.");
        put_hex(odd[p]);
        d3d_words("", 0, row, 3);
    }
    last("forms");
}

static void index_buffer(const char *name, DWORD length, DWORD usage, DWORD format, DWORD pool) {
    void *made = (void *)0xCCCCCCCCu;
    void *got = (void *)0xCCCCCCCCu;
    DWORD words[5];
    WORD *data = NULL;
    DWORD hr = SLOT(CALL6, dev, DEVICE9_CREATE_INDEX_BUFFER)(dev, length, usage, format, pool, (DWORD)&made, 0);
    words[0] = what(made);
    d3d_words(name, hr, words, 1);
    if (hr != 0) {
        return;
    }
    d3d_fill(words, 5, 0xCCCCCCCCu);
    hr = SLOT(CALL1, made, VERTEXBUFFER9_GET_DESC)(made, (DWORD)words);
    d3d_words(" desc", hr, words, 5);
    line(" type", SLOT(CALL0, made, VERTEXBUFFER9_GET_TYPE)(made));
    line(" lock", SLOT(CALL4, made, VERTEXBUFFER9_LOCK)(made, 0, 0, (DWORD)&data, 0));
    if (data != NULL) {
        data[1] = 0x1234;
    }
    line(" unlock", SLOT(CALL0, made, VERTEXBUFFER9_UNLOCK)(made));
    data = NULL;
    line(" lock", SLOT(CALL4, made, VERTEXBUFFER9_LOCK)(made, 2, 2, (DWORD)&data, 0));
    line(" kept", data != NULL ? data[0] : 0);
    line(" unlock", SLOT(CALL0, made, VERTEXBUFFER9_UNLOCK)(made));
    line(" get.none", SLOT(CALL1, dev, DEVICE9_GET_INDICES)(dev, (DWORD)&got));
    line(" get.none.what", what(got));
    line(" set", SLOT(CALL1, dev, DEVICE9_SET_INDICES)(dev, (DWORD)made));
    line(" refs", count_of(made));
    line(" get", SLOT(CALL1, dev, DEVICE9_GET_INDICES)(dev, (DWORD)&got));
    line(" same", got == made);
    d3d_release(" release", made);
    line(" device.refs", count_of(dev));
    d3d_release(" last", made);
    line(" device.refs", count_of(dev));
    line(" unset", SLOT(CALL1, dev, DEVICE9_SET_INDICES)(dev, 0));
}

void entry(void) {
    void *texture;
    void *buffer = NULL;
    void *indices = NULL;
    void *declaration = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9own: start\r\n");
    open_device(64, 48);
    SetLastError(1234);
    texture = texture_of(16, 16, 0, D3DFMT_X8R8G8B8, MANAGED);
    SLOT(CALL6, dev, DEVICE9_CREATE_VERTEX_BUFFER)(dev, 112, 0, 0, MANAGED, (DWORD)&buffer, 0);
    SLOT(CALL6, dev, DEVICE9_CREATE_INDEX_BUFFER)(dev, 112, 0, 101, MANAGED, (DWORD)&indices, 0);
    last("made");
    queries("query.d3d", d3d);
    last("query.d3d");
    queries("query.device", dev);
    last("query.device");
    queries("query.surface", memory);
    last("query.surface");
    queries("query.texture", texture);
    last("query.texture");
    queries("query.buffer", buffer);
    last("query.buffer");
    queries("query.indices", indices);
    last("query.indices");
    SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, 0x144);
    SLOT(CALL1, dev, DEVICE9_GET_VERTEX_DECLARATION)(dev, (DWORD)&declaration);
    if (declaration != NULL) {
        queries("query.declaration", declaration);
        last("query.declaration");
        d3d_release("query.declaration.release", declaration);
    }
    resource("resource.surface", memory);
    last("resource.surface");
    resource("resource.target", target);
    last("resource.target");
    resource("resource.texture", texture);
    last("resource.texture");
    resource("resource.buffer", buffer);
    last("resource.buffer");
    resource("resource.indices", indices);
    last("resource.indices");
    line("d3d.refs", count_of(d3d));
    d3d_release("texture.release", texture);
    d3d_release("buffer.release", buffer);
    d3d_release("indices.release", indices);
    line("d3d.refs", count_of(d3d));
    levels("levels.managed", 0, MANAGED, 0);
    /* 段の多いテクスチャの後の最後のエラーは、置き場所が同じでも 0 になる組とならない組がある (docs/measured/d3d9.md)。 */
    SetLastError(1234);
    levels("levels.default", 0, DEFAULT, 0);
    last("levels.default");
    levels("levels.system", 0, SYSTEMMEM, 0);
    last("levels.system");
    levels("levels.auto", 0x400, MANAGED, 0);
    last("levels.auto");
    levels("levels.auto.default", 0x401, DEFAULT, 0);
    last("levels.auto.default");
    levels("levels.auto.one", 0x400, MANAGED, 1);
    SetLastError(1234);
    levels("levels.auto.two", 0x400, MANAGED, 2);
    last("levels.auto.two");
    containers();
    last("containers");
    declarations();
    last("declarations");
    index_buffer("indices.16", 12, 0, 101, DEFAULT);
    index_buffer("indices.32", 12, 0, 102, MANAGED);
    index_buffer("indices.write", 12, 8, 101, DEFAULT);
    index_buffer("indices.dynamic", 12, 0x208, 101, DEFAULT);
    index_buffer("indices.system", 12, 0, 101, SYSTEMMEM);
    index_buffer("indices.odd", 11, 0, 101, MANAGED);
    index_buffer("indices.zero", 0, 0, 101, MANAGED);
    index_buffer("indices.format", 12, 0, 21, MANAGED);
    index_buffer("indices.dynamic.managed", 12, 0x200, 101, MANAGED);
    last("indices");
    all_forms();
    line("error", GetLastError());
    close_device();
    put("d3d9own: end\r\n");
    ExitProcess(42);
}
