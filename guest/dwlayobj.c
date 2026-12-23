/*
 * DirectWrite の文字のレイアウトと、代わりの書体を探すオブジェクトの、照会と、オブジェクトの間の参照。
 *
 * - layout・fallback: 照会 (答え・同じポインタか・放した後の参照の数)。
 * - collection: 範囲ごとの書体の集まりの設定と取得。
 * - effect・inline・typography: ゲストのオブジェクトの設定と取得で、数えられる参照。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwlayout.h"

typedef HRESULT(WINAPI *OBJECTFN)(void *self, void *object, DWORD start, DWORD length);
typedef HRESULT(WINAPI *OBJECTATFN)(void *self, DWORD position, void **object, DWORD *range);

static const Named NAMES[] = {
    {"IDWriteTextLayout", {0x53737037, 0x6d14, 0x410b, {0x9b, 0xfe, 0x0b, 0x18, 0x2b, 0xb7, 0x09, 0x61}}},
    {"IDWriteTextLayout1", {0x9064d822, 0x80a7, 0x465c, {0xa9, 0x86, 0xdf, 0x65, 0xf7, 0x8b, 0x8f, 0xeb}}},
    {"IDWriteTextLayout2", {0x1093c18f, 0x8d5e, 0x43f0, {0xb0, 0x64, 0x09, 0x17, 0x31, 0x1b, 0x52, 0x5e}}},
    {"IDWriteTextLayout3", {0x07ddcd52, 0x020e, 0x4de8, {0xac, 0x33, 0x6c, 0x95, 0x3d, 0x83, 0xf9, 0x2d}}},
    {"IDWriteTextLayout4", {0x05a9bf42, 0x223f, 0x4441, {0xb5, 0xfb, 0x82, 0x63, 0x68, 0x5f, 0x55, 0xe9}}},
    {"IDWriteTextFormat", {0x9c906818, 0x31d7, 0x4fd3, {0xa1, 0x51, 0x7c, 0x5e, 0x22, 0x5d, 0xb5, 0x5a}}},
    {"IDWriteTextFormat1", {0x5f174b49, 0x0d8b, 0x4cfb, {0x8b, 0xca, 0xf1, 0xcc, 0xe9, 0xd0, 0x6c, 0x67}}},
    {"IDWriteTextFormat2", {0xf67e0edd, 0x9e3d, 0x4ecc, {0x8c, 0x32, 0x41, 0x83, 0x25, 0x3d, 0xfe, 0x70}}},
    {"IDWriteTextFormat3", {0x6d3b5641, 0xe550, 0x430d, {0xa8, 0x5b, 0xb7, 0xbf, 0x48, 0xa9, 0x34, 0x27}}},
    {"IDWriteFontFallback", {0xefa008f9, 0xf7a1, 0x48bf, {0xb0, 0x5c, 0xf2, 0x24, 0x71, 0x3c, 0xc0, 0xff}}},
    {"IDWriteFontFallback1", {0x2397599d, 0xdd0d, 0x4681, {0xbd, 0x6a, 0xf4, 0xf3, 0x1e, 0xaa, 0xde, 0x77}}},
    {"IUnknown", {0x00000000, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}}},
    {"other", {0x12345678, 0x1234, 0x5678, {0x9a, 0xbc, 0xde, 0xf0, 0x11, 0x22, 0x33, 0x44}}},
};
static const WCHAR TEXT[] = {'a', 'b', 'c', 'd', 'e', 'f'};
static void *layout;
static DWORD references = 1;

static HRESULT WINAPI object_query(void *self, const GUID *iid, void **got) {
    (void)self;
    add("  object query ");
    add_hex(iid->a, 8);
    flush();
    *got = NULL;
    return (HRESULT)0x80004002u;
}
static DWORD WINAPI object_add(void *self) {
    (void)self;
    return ++references;
}
static DWORD WINAPI object_drop(void *self) {
    (void)self;
    return --references;
}
static const void *const OBJECT_METHODS[] = {(const void *)object_query, (const void *)object_add, (const void *)object_drop};
static const void *const *object = OBJECT_METHODS;

static void null_query(void) {
    void *got = (void *)MARK;
    result("null iid", SLOT(layout, 0, QIFN)(layout, NULL, &got));
}
static void null_got(void) { result("null got", SLOT(layout, 0, QIFN)(layout, &NAMES[0].iid, NULL)); }

static void at_each(const char *name, DWORD slot, void *known) {
    DWORD position = 0;
    add("  ");
    add(name);
    while (position < 100) {
        void *got = (void *)MARK;
        DWORD range[2] = {MARK, MARK};
        HRESULT hr = SLOT(layout, slot, OBJECTATFN)(layout, position, &got, range);
        add(" ");
        add_hex((DWORD)hr, 1);
        add_field(" known=", got == known);
        add_field(" out=", kind_of(got));
        add_field("[", range[0]);
        add("+");
        add_hex(range[1], 8);
        add("]");
        if (hr != 0) {
            break;
        }
        if (got != NULL) {
            release(got);
        }
        position = range[1] > 100u ? 100u : range[0] + range[1];
    }
    add_field(" references=", references);
    flush();
}
static void held(const char *name, DWORD set, DWORD get) {
    static const DWORD RANGES[][2] = {{1, 2}, {2, 3}, {1, 0xFFFFFFFFu}, {0, 0}};
    DWORD i;
    for (i = 0; i < COUNT(RANGES); i++) {
        result(name, SLOT(layout, set, OBJECTFN)(layout, (void *)&object, RANGES[i][0], RANGES[i][1]));
        at_each(name, get, (void *)&object);
    }
    result(name, SLOT(layout, set, OBJECTFN)(layout, NULL, 2, 1));
    at_each(name, get, (void *)&object);
}

void entry(void) {
    void *format, *fallback = NULL, *shared = NULL, *got = NULL;
    DWORD before;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwlayobj");
    format = gothic(0x41800000u);
    before = add_ref(factory);
    SLOT(factory, 18, LAYOUTFN)(factory, TEXT, COUNT(TEXT), format, 0x42c80000u, 0x42c80000u, &layout);
    line("factory", add_ref(factory) - before);
    query_all(layout, NAMES, COUNT(NAMES));
    guarded("null iid", null_query);
    guarded("null got", null_got);
    SLOT(factory, 26, OUTFN)(factory, &fallback);
    line("factory", add_ref(factory) - before);
    query_all(fallback, NAMES, COUNT(NAMES));
    line("fallback release", release(fallback));
    line("factory", add_ref(factory) - before);

    SLOT(layout, 19, OUTFN)(layout, &shared);
    line("same", shared == collection);
    before = add_ref(collection);
    result("collection null", SLOT(layout, 30, OBJECTFN)(layout, NULL, 1, 2));
    at_each("collection", 44, collection);
    result("collection same", SLOT(layout, 30, OBJECTFN)(layout, collection, 0, 3));
    at_each("collection", 44, collection);
    line("collection", add_ref(collection) - before);
    held("effect", 38, 53);
    held("inline", 39, 54);
    result("typography null", SLOT(layout, 40, OBJECTFN)(layout, NULL, 1, 2));
    at_each("typography", 55, NULL);
    result("effect far", SLOT(layout, 38, OBJECTFN)(layout, (void *)&object, 50, 2));
    line("references", references);
    line("layout release", release(layout));
    line("references", references);
    line("collection", add_ref(collection) - before);
    line("format release", release(format));
    result("fallback again", SLOT(factory, 26, OUTFN)(factory, &got));
    put("dwlayobj: done\r\n");
    ExitProcess(42);
}
