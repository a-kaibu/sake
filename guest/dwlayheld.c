/*
 * DirectWrite の文字のレイアウトの、範囲を持つゲストのオブジェクト (描画の効果・行の中のオブジェクト) の参照の数と、レイアウト自身の参照と、NULL の書体の集まり。
 *
 * - held: 呼び出しの後の、三つのオブジェクトの参照の数。
 * - null iid / null got: NULL の引数の QueryInterface の後の、レイアウトの参照の数。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwlayout.h"

typedef HRESULT(WINAPI *OBJECTFN)(void *self, void *object, DWORD start, DWORD length);
typedef HRESULT(WINAPI *OBJECTATFN)(void *self, DWORD position, void **got, DWORD *range);
typedef HRESULT(WINAPI *NUMBERFN)(void *self, DWORD value, DWORD start, DWORD length);

typedef HRESULT(WINAPI *SIDEFN)(void *self, DWORD side);
typedef HRESULT(WINAPI *MODELFN)(void *self, BOOL downloadable, DWORD model, void **collection);

typedef struct {
    const void *const *methods;
    const char *name;
    DWORD references;
} Object;

static HRESULT WINAPI object_query(Object *self, const GUID *iid, void **got) {
    add("  query ");
    add(self->name);
    add(" ");
    add_hex(iid->a, 8);
    flush();
    *got = NULL;
    return (HRESULT)0x80004002u;
}
static DWORD WINAPI object_add(Object *self) { return ++self->references; }
static DWORD WINAPI object_drop(Object *self) { return --self->references; }
static const void *const METHODS[] = {(const void *)object_query, (const void *)object_add, (const void *)object_drop};
static Object first = {METHODS, "first", 1}, second = {METHODS, "second", 1}, third = {METHODS, "third", 1};

static const WCHAR TEXT[] = {'a', 'b', 'c', 'd', 'e', 'f'};
static void *layout;

static void null_query(void) {
    void *got = (void *)MARK;
    result("null iid", SLOT(layout, 0, QIFN)(layout, NULL, &got));
}
static void null_got(void) {
    static const GUID TEXT_LAYOUT = {0x53737037, 0x6d14, 0x410b, {0x9b, 0xfe, 0x0b, 0x18, 0x2b, 0xb7, 0x09, 0x61}};
    result("null got", SLOT(layout, 0, QIFN)(layout, &TEXT_LAYOUT, NULL));
}
static void null_unknown(void) {
    static const GUID UNKNOWN = {0x00000000, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
    result("null unknown", SLOT(layout, 0, QIFN)(layout, &UNKNOWN, NULL));
}
static void counted(const char *name) {
    DWORD now = add_ref(layout);
    line(name, now - 1);
    release(layout);
}
/* いつもの集まりの参照の数。 */
static void shared(const char *name) {
    DWORD now = add_ref(collection);
    release(collection);
    line(name, now - 1);
}
static void held(void) {
    add_field("  held ", first.references);
    add_field(" ", second.references);
    add_field(" ", third.references);
    flush();
}
static void set(const char *name, DWORD slot, void *object, DWORD start, DWORD length) {
    result(name, SLOT(layout, slot, OBJECTFN)(layout, object, start, length));
    held();
}

static void grasped(const char *name, void *shapes) {
    DWORD now = add_ref(shapes);
    release(shapes);
    line(name, now - 1);
}
static void asked(void *shapes, DWORD position) {
    void *got = factory;
    result("get", SLOT(layout, 44, OBJECTATFN)(layout, position, &got, NULL));
    if (got) release(got);
    grasped("  after get", shapes);
}
static void chosen(void *shapes, DWORD start, DWORD length, void *value) {
    result("choose", SLOT(layout, 30, OBJECTFN)(layout, value, start, length));
    grasped("  after choose", shapes);
}
/* 書体の集まりの、レイアウトの範囲が持つ参照の数。 */
static void grasps(void *shapes, void *format) {
    grasped("grasps", shapes);
    SLOT(factory, 18, LAYOUTFN)(factory, TEXT, COUNT(TEXT), format, 0x42c80000u, 0x42c80000u, &layout);
    grasped("  made", shapes);
    chosen(shapes, 1, 2, NULL);
    asked(shapes, 0);
    asked(shapes, 1);
    asked(shapes, 1);
    chosen(shapes, 0, 3, shapes);
    asked(shapes, 0);
    chosen(shapes, 1, 1, shapes);
    chosen(shapes, 4, 1, NULL);
    chosen(shapes, 4, 1, shapes);
    chosen(shapes, 0, 6, NULL);
    chosen(shapes, 0, 0xFFFFFFFFu, NULL);
    asked(shapes, 9);
    chosen(shapes, 0, 0xFFFFFFFFu, shapes);
    result("weight", SLOT(layout, 32, NUMBERFN)(layout, 700, 2, 1));
    grasped("  after weight", shapes);
    result("weight", SLOT(layout, 32, NUMBERFN)(layout, 400, 2, 1));
    grasped("  after weight", shapes);
    line("release", release(layout));
    grasped("  gone", shapes);
}

/* 一つの呼び出しを新しいレイアウトで初めてした後の、書体の集まりの参照の数。 */
static void firsts(void *format) {
    static const char *const NAMES[] = {"weight same", "weight empty", "weight far", "weight bad", "weight past", "typography", "effect null",
                                        "inline null", "choose same", "size same", "max width", "get weight", "get collection"};
    DWORD i;
    for (i = 0; i < COUNT(NAMES); i++) {
        void *got = NULL;
        HRESULT hr = 0;
        SLOT(factory, 18, LAYOUTFN)(factory, TEXT, COUNT(TEXT), format, 0x42c80000u, 0x42c80000u, &layout);
        switch (i) {
        case 0: hr = SLOT(layout, 32, NUMBERFN)(layout, 400, 0, 3); break;
        case 1: hr = SLOT(layout, 32, NUMBERFN)(layout, 700, 1, 0); break;
        case 2: hr = SLOT(layout, 32, NUMBERFN)(layout, 700, 1, 0xFFFFFFFFu); break;
        case 3: hr = SLOT(layout, 32, NUMBERFN)(layout, 0, 0, 3); break;
        case 4: hr = SLOT(layout, 32, NUMBERFN)(layout, 700, 50, 3); break;
        case 5: hr = SLOT(layout, 40, OBJECTFN)(layout, NULL, 0, 3); break;
        case 6: hr = SLOT(layout, 38, OBJECTFN)(layout, NULL, 0, 3); break;
        case 7: hr = SLOT(layout, 39, OBJECTFN)(layout, NULL, 0, 3); break;
        case 8: hr = SLOT(layout, 30, OBJECTFN)(layout, collection, 0, 3); break;
        case 9: hr = SLOT(layout, 35, NUMBERFN)(layout, 0x41800000u, 0, 3); break;
        case 10: hr = SLOT(layout, 28, SIDEFN)(layout, 0x41800000u); break;
        case 11: hr = SLOT(layout, 47, OBJECTATFN)(layout, 0, &got, NULL); break;
        default: hr = SLOT(layout, 44, OBJECTATFN)(layout, 0, &got, NULL); release(got); break;
        }
        result(NAMES[i], hr);
        grasped("  after", collection);
        line("  release", release(layout));
    }
}

static void cleared(void) {
    void *shapes = NULL, *format = NULL, *got = NULL, *whole = NULL;
    DWORD position;
    SLOT(factory, 51, MODELFN)(factory, 0, 0, &shapes);
    SLOT(factory, 15, FORMATFN)(factory, GOTHIC, shapes, 400, 0, 5, 0x41800000u, ENGLISH, &format);
    SLOT(factory, 18, LAYOUTFN)(factory, TEXT, COUNT(TEXT), format, 0x42c80000u, 0x42c80000u, &layout);
    result("clear", SLOT(layout, 30, OBJECTFN)(layout, NULL, 1, 2));
    SLOT(layout, 19, OUTFN)(layout, &whole);
    add_field("  whole typographic=", whole == shapes);
    flush();
    for (position = 0; position < 4; position++) {
        DWORD range[2] = {MARK, MARK};
        got = factory;
        result("get", SLOT(layout, 44, OBJECTATFN)(layout, position, &got, range));
        add_field("  at ", position);
        add_field(" null=", got == NULL);
        add_field(" typographic=", got == shapes);
        add_field(" usual=", got == collection);
        add_field(" range=", range[0]);
        add_field("+", range[1]);
        flush();
        if (got) release(got);
    }
    shared("asked");
    line("release", release(layout));
    shared("released");
    grasps(shapes, format);
    format = gothic(0x41800000u);
    grasps(collection, format);
    firsts(format);
}

void entry(void) {
    void *format, *got = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwlayheld");
    shared("collection");
    format = gothic(0x41800000u);
    shared("with format");
    SLOT(factory, 18, LAYOUTFN)(factory, TEXT, COUNT(TEXT), format, 0x42c80000u, 0x42c80000u, &layout);
    shared("with layout");
    counted("made");
    guarded("null iid", null_query);
    counted("after null iid");
    guarded("null got", null_got);
    counted("after null got");
    guarded("null unknown", null_unknown);
    counted("after null unknown");
    SLOT(layout, 53, OBJECTATFN)(layout, 0, &got, NULL);
    counted("after get");
    line("release", release(layout));

    shared("layout lost");
    SLOT(factory, 18, LAYOUTFN)(factory, TEXT, COUNT(TEXT), format, 0x42c80000u, 0x42c80000u, &layout);
    shared("with another");
    set("effect first 1 4", 38, &first, 1, 4);
    set("effect first 1 4 again", 38, &first, 1, 4);
    set("effect first 2 1 again", 38, &first, 2, 1);
    set("effect second 2 1", 38, &second, 2, 1);
    set("effect third 0 3", 38, &third, 0, 3);
    set("effect second 1 1", 38, &second, 1, 1);
    set("effect first 0 0", 38, &first, 0, 0);
    set("effect first far", 38, &first, 1, 0xFFFFFFFFu);
    set("inline second 0 6", 39, &second, 0, 6);
    set("inline first 3 1", 39, &first, 3, 1);
    set("effect null 0 6", 38, NULL, 0, 6);
    set("inline null 0 3", 39, NULL, 0, 3);
    set("effect first 2 3", 38, &first, 2, 3);
    result("weight", SLOT(layout, 32, NUMBERFN)(layout, 700, 1, 2));
    result("weight", SLOT(layout, 32, NUMBERFN)(layout, 700, 0, 6));
    result("weight", SLOT(layout, 32, NUMBERFN)(layout, 700, 0, 0xFFFFFFFFu));
    held();
    result("effect at 2", SLOT(layout, 53, OBJECTATFN)(layout, 2, &got, NULL));
    result("inline at 3", SLOT(layout, 54, OBJECTATFN)(layout, 3, &got, NULL));
    held();
    shared("divided");
    line("release", release(layout));
    held();
    shared("released");
    cleared();
    put("dwlayheld: done\r\n");
    ExitProcess(42);
}
