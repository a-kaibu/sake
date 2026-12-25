/*
 * Direct3D 11.3 の後の版で足された装置の方法を確かめるゲスト: GetImmediateContext3・CheckMultisampleQualityLevels1・
 * CreateQuery1・CreateRasterizerState2 と、その物の GetDesc1・GetDesc2・QueryInterface。
 */
#include "d3d11.h"

enum { RASTER_DESC1 = STATE_DESC + 1, RASTER_DESC2, QUERY_DESC1 = QUERY_DESC + 1 };

typedef void(WINAPI *CONTEXT_GET)(void *object, void **out);
typedef DWORD(WINAPI *LEVELS1)(void *object, DWORD format, DWORD count, DWORD flags, DWORD *levels);

static DWORD device_before;

static const IID QUERY1 = {0x631b4766, 0x36dc, 0x461d, {0x8d, 0xb6, 0xc4, 0x7e, 0x13, 0xe6, 0x09, 0x16}};
static const IID QUERY0 = {0xd6c00747, 0x87b7, 0x425e, {0xb8, 0x4d, 0x44, 0xd1, 0x08, 0x56, 0x0a, 0xfd}};
static const IID PREDICATE = {0x9eb576dd, 0x9f77, 0x4d86, {0x81, 0xaa, 0x8b, 0xab, 0x5f, 0xe4, 0x90, 0xe2}};
static const IID RASTER0 = {0x9bb4ab81, 0xab1a, 0x4d8f, {0xb5, 0x06, 0xfc, 0x04, 0x20, 0x0b, 0x6e, 0xe7}};
static const IID RASTER1 = {0x1217d7a6, 0x5039, 0x418c, {0xb0, 0x42, 0x9c, 0xbe, 0x25, 0x6a, 0xfd, 0x6e}};
static const IID RASTER2 = {0x6fbd02fb, 0x209f, 0x46c4, {0xb0, 0x59, 0x2e, 0xd1, 0x55, 0x86, 0xa6, 0xac}};

/* 物の数と、装置の数の増えた分。 */
static void counts(void *made) {
    put_value("count", count(made));
    put_value("device", count(device) - device_before);
}

static void drop(void *made) {
    put_value("release", SLOT(COUNT, made, RELEASE)(made));
    put_value("device", count(device) - device_before);
}

static void describe(void *made, DWORD slot, DWORD words) {
    DWORD desc[16];
    fill(desc, sizeof desc, 0xCC);
    SLOT(DESC, made, slot)(made, desc);
    put_words(desc, words + 1);
}

static void queried(const char *name, void *made, const IID *iid) {
    void *got = (void *)0x11;
    DWORD answer = SLOT(QUERY, made, QUERY_INTERFACE)(made, iid, &got);
    put(" ");
    put(name);
    put_value("hr", answer);
    if (answer == 0) {
        put_value("same", got == made);
        SLOT(COUNT, got, RELEASE)(got);
    } else {
        put_value("null", got == NULL);
    }
}

static void immediate(void) {
    DWORD i, slots[4] = {DEVICE3_GET_IMMEDIATE_CONTEXT, DEVICE3_GET_IMMEDIATE_CONTEXT1, DEVICE3_GET_IMMEDIATE_CONTEXT2, DEVICE3_GET_IMMEDIATE_CONTEXT3};
    for (i = 0; i < 4; i++) {
        void *got = (void *)0x11;
        SetLastError(1234u);
        SLOT(CONTEXT_GET, device, slots[i])(device, &got);
        put("immediate");
        put_value("version", i);
        put_value("same", got == context);
        put_value("error", GetLastError());
        counts(got);
        drop(got);
        done();
    }
}

static void multisample(void) {
    static const DWORD FORMATS[] = {0x1C, 0x57, 0x14, 0x29, 0x3D, 0, 2, 200}, COUNTS[] = {0, 1, 2, 3, 4, 8, 16, 32, 33}, FLAGS[] = {0, 1, 2, 3};
    DWORD f, c, g, levels, answer;
    for (f = 0; f < sizeof FORMATS / 4; f++) {
        for (c = 0; c < sizeof COUNTS / 4; c++) {
            put("levels");
            put_value("format", FORMATS[f]);
            put_value("samples", COUNTS[c]);
            for (g = 0; g < sizeof FLAGS / 4; g++) {
                levels = 0xCCCCCCCC;
                SetLastError(1234u);
                answer = SLOT(LEVELS1, device, DEVICE3_CHECK_MULTISAMPLE_QUALITY_LEVELS1)(device, FORMATS[f], COUNTS[c], FLAGS[g], &levels);
                put_value("hr", answer);
                put_value("n", levels);
                put_value("error", GetLastError());
            }
            done();
        }
    }
    put("levels.null");
    put_value("hr", SLOT(LEVELS1, device, DEVICE3_CHECK_MULTISAMPLE_QUALITY_LEVELS1)(device, 0x1C, 4, 0, NULL));
    put_value("flags2", SLOT(LEVELS1, device, DEVICE3_CHECK_MULTISAMPLE_QUALITY_LEVELS1)(device, 0x1C, 4, 2, NULL));
    done();
}

/* 全ての形の、旗ごとの段の数。 */
static void sweep(void) {
    static const DWORD COUNTS[] = {1, 2, 4, 8, 16};
    DWORD f, c, g, levels, answer;
    for (f = 0; f < 134; f++) {
        put("sweep");
        put_value("format", f);
        for (g = 0; g < 4; g++) {
            DWORD bits = 0, answers = 0;
            for (c = 0; c < 5; c++) {
                levels = 0xCCCCCCCC;
                answer = SLOT(LEVELS1, device, DEVICE3_CHECK_MULTISAMPLE_QUALITY_LEVELS1)(device, f, COUNTS[c], g, &levels);
                bits |= (levels == 0xCCCCCCCC ? 0xF : levels & 0xF) << (c * 4);
                answers |= (answer == 0 ? 0 : answer == 0x80070057 ? 1 : 2) << (c * 4);
            }
            put_value("n", bits);
            put_value("hr", answers);
        }
        done();
    }
}

static void query(DWORD kind, DWORD misc, DWORD type) {
    DWORD desc[3] = {kind, misc, type};
    void *made = (void *)0x11;
    DWORD answer;
    SetLastError(1234u);
    answer = SLOT(MAKE, device, DEVICE3_CREATE_QUERY1)(device, desc, &made);
    put("query1");
    put_value("kind", kind);
    put_value("misc", misc);
    put_value("type", type);
    put_value("hr", answer);
    put_value("error", GetLastError());
    if (answer != 0) {
        put_value("out", (DWORD)made);
        done();
        return;
    }
    counts(made);
    describe(made, QUERY_DESC, 2);
    describe(made, QUERY_DESC1, 3);
    put_value("size", SLOT(COUNT, made, ASYNC_SIZE)(made));
    queried("query", made, &QUERY0);
    queried("query1", made, &QUERY1);
    queried("predicate", made, &PREDICATE);
    drop(made);
    done();
}

/* `made` に `iid` を尋ね、返った物を手放さずに返す。 */
static void *got_as(const char *name, void *made, const IID *iid) {
    void *got = NULL;
    DWORD answer = SLOT(QUERY, made, QUERY_INTERFACE)(made, iid, &got);
    put(" ");
    put(name);
    put_value("hr", answer);
    if (answer != 0) {
        return NULL;
    }
    put_value("same", got == made);
    put_value("count", count(made));
    return got;
}

static const IID UNKNOWN_IID = {0x00000000, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const IID ASYNC = {0x4b35d0cd, 0x1e15, 0x4258, {0x9c, 0x98, 0x1b, 0x13, 0x33, 0xf6, 0xdd, 0x3b}};
static const IID CHILD = {0x1841e5c8, 0x16b0, 0x489b, {0xbc, 0xc8, 0x44, 0xcf, 0xb0, 0xd5, 0xde, 0xae}};

/* 条件の物の面どうしが同じ番地か。`maker` は 0 が CreatePredicate、1 が CreateQuery、2 が CreateQuery1。 */
static void faces(DWORD maker, DWORD kind) {
    DWORD desc[3] = {kind, 0, 0}, i, j;
    static const char *names[] = {"unknown", "child", "async", "query", "query1", "predicate"};
    const IID *iids[] = {&UNKNOWN_IID, &CHILD, &ASYNC, &QUERY0, &QUERY1, &PREDICATE};
    void *made = NULL, *got[6], *again;
    SLOT(MAKE, device, maker == 0 ? DEVICE3_CREATE_PREDICATE : maker == 1 ? DEVICE3_CREATE_QUERY : DEVICE3_CREATE_QUERY1)(device, desc, &made);
    put("faces");
    put_value("maker", maker);
    put_value("kind", kind);
    for (i = 0; i < 6; i++) {
        got[i] = got_as(names[i], made, iids[i]);
    }
    done();
    for (i = 0; i < 6; i++) {
        put("face");
        put(" ");
        put(names[i]);
        for (j = 0; j < 6; j++) {
            put_value(names[j], got[i] == got[j]);
        }
        if (got[i] != NULL) {
            again = got_as("back", got[i], &QUERY1);
            put_value("isQuery1", again == got[4]);
            if (again != NULL) {
                SLOT(COUNT, again, RELEASE)(again);
            }
            if (i >= 2) {
                describe(got[i], QUERY_DESC, 2);
            }
        }
        done();
    }
    for (i = 0; i < 6; i++) {
        if (got[i] != NULL) {
            SLOT(COUNT, got[i], RELEASE)(got[i]);
        }
    }
    drop(made);
    done();
}

static void queries(void) {
    static const DWORD EVENT[2] = {0, 0};
    DWORD i;
    void *made = NULL;
    for (i = 0; i < 18; i++) {
        query(i, 0, 0);
    }
    for (i = 1; i < 7; i++) {
        query(0, 0, i);
        query(1, 0, i);
    }
    query(0, 1, 0);
    for (i = 5; i < 16; i += 2) {
        query(i, 1, 0);
    }
    query(6, 1, 0);
    query(1, 1, 0);
    query(0, 2, 0);
    put("query1.null");
    put_value("out", SLOT(MAKE, device, DEVICE3_CREATE_QUERY1)(device, EVENT, NULL));
    made = (void *)0x11;
    put_value("desc", SLOT(MAKE, device, DEVICE3_CREATE_QUERY1)(device, NULL, &made));
    put_value("made", (DWORD)made);
    done();
    /* 版 0 で作った問い合わせを版 1 として尋ねる。 */
    SLOT(MAKE, device, DEVICE3_CREATE_QUERY)(device, EVENT, &made);
    put("query0");
    queried("query1", made, &QUERY1);
    describe(made, QUERY_DESC1, 3);
    drop(made);
    done();
}

static void raster(const char *name, const DWORD *desc) {
    void *made = (void *)0x11, *again = (void *)0x11, *older = NULL;
    DWORD answer;
    SetLastError(1234u);
    answer = SLOT(MAKE, device, DEVICE3_CREATE_RASTERIZER_STATE2)(device, desc, &made);
    put(name);
    put_value("hr", answer);
    put_value("error", GetLastError());
    if (answer != 0) {
        put_value("out", (DWORD)made);
        done();
        return;
    }
    counts(made);
    describe(made, STATE_DESC, 10);
    describe(made, RASTER_DESC1, 11);
    describe(made, RASTER_DESC2, 12);
    SLOT(MAKE, device, DEVICE3_CREATE_RASTERIZER_STATE2)(device, desc, &again);
    put_value("twice", again == made);
    SLOT(COUNT, again, RELEASE)(again);
    if (SLOT(MAKE, device, DEVICE3_CREATE_RASTERIZER_STATE1)(device, desc, &older) == 0) {
        put_value("as1", older == made);
        SLOT(COUNT, older, RELEASE)(older);
    }
    queried("raster0", made, &RASTER0);
    queried("raster1", made, &RASTER1);
    queried("raster2", made, &RASTER2);
    drop(made);
    done();
}

static void rasters(void) {
    /* 塗り方・捨てる面・前・偏り・上限・傾き・奥行きで切る・切り抜き・多標本・線の平滑化・強いる標本・保守的。 */
    static const DWORD PLAIN[12] = {3, 3, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0};
    DWORD desc[12], i;
    void *made = NULL;
    raster("raster.plain", PLAIN);
    for (i = 0; i < 4; i++) {
        put("conservative");
        put_value("value", i);
        for (desc[11] = 0; desc[11] < 11; desc[11]++) {
            desc[desc[11]] = PLAIN[desc[11]];
        }
        desc[11] = i;
        put(" ");
        raster("raster", desc);
    }
    for (i = 0; i < 12; i++) {
        DWORD j;
        for (j = 0; j < 12; j++) {
            desc[j] = PLAIN[j];
        }
        desc[i] = i < 2 ? 7 : 5;
        put("field");
        put_value("index", i);
        put(" ");
        raster("raster", desc);
    }
    /* 強いる標本の数。 */
    for (i = 0; i < 34; i++) {
        DWORD j;
        for (j = 0; j < 12; j++) {
            desc[j] = PLAIN[j];
        }
        desc[10] = i;
        put("forced");
        put_value("value", i);
        put(" ");
        raster("raster", desc);
    }
    put("raster.null");
    put_value("out", SLOT(MAKE, device, DEVICE3_CREATE_RASTERIZER_STATE2)(device, PLAIN, NULL));
    for (i = 0; i < 12; i++) {
        desc[i] = PLAIN[i];
    }
    desc[0] = 9;
    put_value("bad", SLOT(MAKE, device, DEVICE3_CREATE_RASTERIZER_STATE2)(device, desc, NULL));
    made = (void *)0x11;
    put_value("desc", SLOT(MAKE, device, DEVICE3_CREATE_RASTERIZER_STATE2)(device, NULL, &made));
    put_value("made", (DWORD)made);
    done();
    /* 版 0 と版 1 で作った物を版 2 として尋ねる。 */
    for (i = 0; i < 2; i++) {
        SLOT(MAKE, device, i == 0 ? DEVICE3_CREATE_RASTERIZER_STATE : DEVICE3_CREATE_RASTERIZER_STATE1)(device, PLAIN, &made);
        put("raster.older");
        queried("raster2", made, &RASTER2);
        describe(made, RASTER_DESC2, 12);
        drop(made);
        done();
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11later: start\r\n");
    open_device();
    device_before = count(device);
    immediate();
    multisample();
    sweep();
    queries();
    faces(0, 5);
    faces(1, 5);
    faces(2, 5);
    faces(2, 0);
    faces(2, 7);
    faces(1, 0);
    rasters();
    put("d3d11later: end\r\n");
    ExitProcess(42);
}
