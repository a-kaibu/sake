/*
 * DirectWrite の工場の縦の測定: DWriteCreateFactory の行列 (種類と IID)、共有の工場と分かれた工場のポインタと参照の数、
 * 工場の照会。
 *
 * 出力には、実行のたびに変わる値 (アドレス) を含めない。
 */
#include "dwrite.h"

static const Named FACTORIES[] = {
    {"unknown", {0x00000000, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}}},
    {"factory", {0xb859ee5a, 0xd838, 0x4b5b, {0xa2, 0xe8, 0x1a, 0xdc, 0x7d, 0x93, 0xdb, 0x48}}},
    {"factory1", {0x30572f99, 0xdac6, 0x41db, {0xa1, 0x6e, 0x04, 0x86, 0x30, 0x7e, 0x60, 0x6a}}},
    {"factory2", {0x0439fc60, 0xca44, 0x4994, {0x8d, 0xee, 0x3a, 0x9a, 0xf7, 0xb7, 0x32, 0xec}}},
    {"factory3", {0x9a1b41c3, 0xd3bb, 0x466a, {0x87, 0xfc, 0xfe, 0x67, 0x55, 0x6a, 0x3b, 0x65}}},
    {"factory4", {0x4b0b5bd3, 0x0797, 0x4549, {0x8a, 0xc5, 0xfe, 0x91, 0x5c, 0xc5, 0x38, 0x56}}},
    {"factory5", {0x958db99a, 0xbe2a, 0x4f09, {0xaf, 0x7d, 0x65, 0x18, 0x98, 0x03, 0xd1, 0xd3}}},
    {"factory6", {0xf3744d80, 0x21f7, 0x42eb, {0xb3, 0x5d, 0x99, 0x5b, 0xc7, 0x2f, 0xc2, 0x23}}},
    {"factory7", {0x35d0e0b3, 0x9076, 0x4d2e, {0xa0, 0x16, 0xa9, 0x1b, 0x56, 0x8a, 0x06, 0xb4}}},
    {"format", {0x9c906818, 0x31d7, 0x4fd3, {0xa1, 0x51, 0x7c, 0x5e, 0x22, 0x5d, 0xb5, 0x5a}}},
    {"other", {0x12345678, 0x1234, 0x5678, {0x9a, 0xbc, 0xde, 0xf0, 0x11, 0x22, 0x33, 0x44}}},
};

static void *made_factory;

static void *create(const char *name, DWORD type, const GUID *iid) {
    void *got = (void *)MARK;
    HRESULT hr;
    SetLastError(MARK);
    hr = DWriteCreateFactory(type, iid, &got);
    made(name, hr, got);
    return hr == 0 ? got : NULL;
}

static void create_null_out(void) {
    SetLastError(MARK);
    result("null out", DWriteCreateFactory(1, &IID_FACTORY, NULL));
}

static void create_null_out_other(void) {
    SetLastError(MARK);
    result("null out other", DWriteCreateFactory(1, &IID_OTHER, NULL));
}

static void create_null_iid(void) {
    SetLastError(MARK);
    result("null iid", DWriteCreateFactory(1, NULL, &made_factory));
}

static void query_null_out(void) {
    SetLastError(MARK);
    result("query null out", SLOT(made_factory, 0, QIFN)(made_factory, &IID_FACTORY, NULL));
}

static void query_null_iid(void) {
    void *got = (void *)MARK;
    SetLastError(MARK);
    result("query null iid", SLOT(made_factory, 0, QIFN)(made_factory, NULL, &got));
}

void entry(void) {
    static const DWORD TYPES[] = {0, 1, 2, 3, 0x7fffffffu, 0xffffffffu};
    void *first;
    void *second;
    void *alone;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dwfactory: start\r\n");

    /* 種類。 */
    for (i = 0; i < COUNT(TYPES); i++) {
        line("type", TYPES[i]);
        first = create("  factory", TYPES[i], &IID_FACTORY);
        if (first != NULL) {
            line("  release", release(first));
        }
    }

    /* IID: 分かれた工場は、作ったばかりの参照の数。 */
    for (i = 0; i < COUNT(FACTORIES); i++) {
        first = create(FACTORIES[i].name, 1, &FACTORIES[i].iid);
        if (first != NULL) {
            line("  add", add_ref(first));
            line("  release", release(first));
            line("  release", release(first));
        }
    }

    /* 共有の工場は、同じポインタか。 */
    first = create("shared first", 0, &IID_FACTORY);
    line("  add", add_ref(first));
    line("  release", release(first));
    second = create("shared second", 0, &IID_FACTORY);
    line("  same", first == second);
    line("  add", add_ref(second));
    line("  release", release(second));
    second = create("shared unknown", 0, &IID_UNKNOWN);
    line("  same", first == second);
    line("  release", release(second));
    line("shared other", create("shared other", 0, &IID_OTHER) != NULL);
    alone = create("isolated first", 1, &IID_FACTORY);
    line("  same", first == alone);
    second = create("isolated second", 1, &IID_FACTORY);
    line("  same", second == alone);
    line("  release", release(second));

    /* 全て放した後の共有の工場。 */
    line("shared release", release(first));
    line("shared release", release(first));
    second = create("shared again", 0, &IID_FACTORY);
    line("  add", add_ref(second));
    line("  release", release(second));
    line("  release", release(second));

    put("query\r\n");
    query_all(alone, FACTORIES, COUNT(FACTORIES));

    made_factory = alone;
    guarded("null out", create_null_out);
    guarded("null out other", create_null_out_other);
    guarded("null iid", create_null_iid);
    made_factory = alone;
    guarded("query null out", query_null_out);
    guarded("query null iid", query_null_iid);
    line("release", release(alone));
    put("dwfactory: done\r\n");
    ExitProcess(42);
}
