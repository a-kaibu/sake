/*
 * DirectWrite の文字のレイアウト (IDWriteTextLayout) の、範囲ごとの書式と、全体の設定。
 *
 * - made: レイアウトを作る引数の誤りと、参照の数、形式との関わり (形式を後で変えても変わらないか)。
 * - set <書式> <値> <初め>+<長さ>: 設定の答えと、その後の全ての位置の値と範囲 (同じ値の続く区間を一度ずつ)。
 * - get: 文字列の外の位置、NULL の出力先、足りない長さの答え。
 * - size: 幅と高さの設定の、受ける値と、受けた後の値。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwlayout.h"

typedef HRESULT(WINAPI *RANGEDFN)(void *self, DWORD value, DWORD start, DWORD length);
typedef HRESULT(WINAPI *NAMEDFN)(void *self, const WCHAR *name, DWORD start, DWORD length);
typedef HRESULT(WINAPI *SPACEDFN)(void *self, DWORD leading, DWORD trailing, DWORD least, DWORD start, DWORD length);
typedef HRESULT(WINAPI *VALUEFN)(void *self, DWORD position, DWORD *value, DWORD *range);
typedef HRESULT(WINAPI *THREEVALUESFN)(void *self, DWORD position, DWORD *leading, DWORD *trailing, DWORD *least, DWORD *range);
typedef HRESULT(WINAPI *NAMEATFN)(void *self, DWORD position, WCHAR *name, DWORD room, DWORD *range);
typedef float(WINAPI *FLOATFN)(void *self);

/* 数の書式: 名前と、設定と取得の番号。 */
typedef struct {
    const char *name;
    DWORD set;
    DWORD get;
} Property;
static const Property PROPERTIES[] = {{"weight", 32, 47}, {"style", 33, 48}, {"stretch", 34, 49}, {"size", 35, 50}, {"underline", 36, 51}, {"strike", 37, 52}};
static const WCHAR TEXT[] = {'a', 'b', ' ', 0x3042, 0x4E00, 'c', '\n', 'd', 'e', 'f'};
static void *layout;

static DWORD bits(float value) {
    union {
        float value;
        DWORD bits;
    } made;
    made.value = value;
    return made.bits;
}
static void add_range(const DWORD *range) {
    add_field("[", range[0]);
    add("+");
    add_hex(range[1], 8);
    add("]");
}
/* 書式 `property` の、位置 0 から文字列の終わりの次までの値と範囲。範囲は次の区間の初めへ進む。 */
static void values(const Property *property) {
    DWORD position = 0, rows;
    for (rows = 0; rows < 12; rows++) {
        DWORD value = MARK, range[2] = {MARK, MARK};
        HRESULT hr = SLOT(layout, property->get, VALUEFN)(layout, position, &value, range);
        add(" ");
        if (hr != 0) {
            add_hex((DWORD)hr, 8);
            break;
        }
        add_hex(value, 1 + 7 * (value > 0xFu));
        add_range(range);
        if (range[1] > 100u) {
            break;
        }
        position = range[0] + range[1];
    }
    flush();
}
static void set(const Property *property, DWORD value, DWORD start, DWORD length) {
    HRESULT hr;
    SetLastError(MARK);
    hr = SLOT(layout, property->set, RANGEDFN)(layout, value, start, length);
    add("set ");
    add(property->name);
    add(" ");
    add_hex(value, 8);
    add_field(" ", start);
    add("+");
    add_hex(length, 8);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    add_field(" error=", GetLastError());
    values(property);
}
static void *laid(void) {
    void *format = gothic(0x41800000u);
    void *got = NULL;
    SLOT(factory, 18, LAYOUTFN)(factory, TEXT, COUNT(TEXT), format, 0x42c80000u, 0x42c80000u, &got);
    release(format);
    return got;
}

/* 区間の重なり方: 中・前と重なる・同じ値で隣・全体・空・終わりを越える・初めが外・長さが桁あふれする。 */
static const DWORD RANGES[][2] = {{2, 3}, {4, 3}, {7, 1}, {0, 2}, {3, 0}, {8, 100}, {10, 1}, {11, 5}, {5, 0xFFFFFFFFu}, {0xFFFFFFFFu, 1}, {1, 0xFFFFFFFEu}, {0, 0xFFFFFFFFu}, {0, 10}};

static void numbers_(void) {
    static const DWORD GOOD[COUNT(PROPERTIES)][2] = {{700, 300}, {2, 1}, {3, 9}, {0x41c00000u, 0x41000000u}, {1, 1}, {1, 1}};
    static const DWORD EDGES[COUNT(PROPERTIES)][7] = {
        {0, 1, 999, 1000, 0xFFFFFFFFu, 350, 65536},
        {0, 2, 3, 0xFFFFFFFFu, 0x80000000u, 1, 0},
        {0, 1, 9, 10, 0xFFFFFFFFu, 5, 0},
        {0, F_NEG_ONE, F_NAN, F_INF, 1, F_MAX, 0x80000000u},
        {2, 0xFFFFFFFFu, 0, 1, 0x100, 0, 1},
        {2, 0xFFFFFFFFu, 0, 1, 0x100, 0, 1},
    };
    DWORD i, k;
    for (i = 0; i < COUNT(PROPERTIES); i++) {
        layout = laid();
        add("start ");
        add(PROPERTIES[i].name);
        values(&PROPERTIES[i]);
        for (k = 0; k < COUNT(RANGES); k++) {
            set(&PROPERTIES[i], GOOD[i][k / 2 % 2], RANGES[k][0], RANGES[k][1]);
        }
        release(layout);
        layout = laid();
        for (k = 0; k < COUNT(EDGES[0]); k++) {
            set(&PROPERTIES[i], EDGES[i][k], k, 1);
        }
        release(layout);
    }
}

/* 名前の書式 (家族と地域) の、区間ごとの長さと名前。 */
static void names(DWORD length_slot, DWORD name_slot) {
    DWORD position = 0, rows;
    for (rows = 0; rows < 12; rows++) {
        DWORD length = MARK, range[2] = {MARK, MARK}, again[2] = {MARK, MARK};
        HRESULT hr = SLOT(layout, length_slot, VALUEFN)(layout, position, &length, range);
        add(" ");
        if (hr != 0) {
            add_hex((DWORD)hr, 8);
            break;
        }
        text[0] = 0;
        hr = SLOT(layout, name_slot, NAMEATFN)(layout, position, text, COUNT(text), again);
        add_number(length);
        add("\"");
        add_wide(text);
        add("\"");
        add_hex((DWORD)hr, 1);
        add_range(range);
        if (again[0] != range[0] || again[1] != range[1]) {
            add_range(again);
        }
        if (range[1] > 100u) {
            break;
        }
        position = range[0] + range[1];
    }
    flush();
}
static void named(const char *name, DWORD slot, DWORD length_slot, DWORD name_slot, const WCHAR *value, DWORD start, DWORD length) {
    HRESULT hr = SLOT(layout, slot, NAMEDFN)(layout, value, start, length);
    add("name ");
    add(name);
    add_field(" ", start);
    add("+");
    add_hex(length, 8);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    names(length_slot, name_slot);
}
static void null_family(void) { result("null family", SLOT(layout, 31, NAMEDFN)(layout, NULL, 0, 1)); }
static void null_locale(void) { result("null locale", SLOT(layout, 41, NAMEDFN)(layout, NULL, 0, 1)); }
static void null_value(void) { result("null value", SLOT(layout, 47, VALUEFN)(layout, 0, NULL, NULL)); }
static void null_value_beyond(void) { result("null value beyond", SLOT(layout, 47, VALUEFN)(layout, 99, NULL, NULL)); }
static void names_(void) {
    static const WCHAR ARIAL[] = {'A', 'r', 'i', 'a', 'l', 0};
    static const WCHAR LOWER[] = {'a', 'r', 'i', 'a', 'l', 0};
    static const WCHAR ABSENT[] = {'N', 'o', ' ', 'S', 'u', 'c', 'h', 0};
    static const WCHAR JAPANESE[] = {'j', 'a', '-', 'J', 'P', 0};
    static const WCHAR WRONG[] = {'!', '!', 0};
    static const WCHAR EMPTY[] = {0};
    static const DWORD ROOMS[] = {0, 1, 9, 10, 11};
    DWORD i;
    layout = laid();
    named("family", 31, 45, 46, ARIAL, 2, 3);
    named("family lower", 31, 45, 46, LOWER, 5, 1);
    named("family absent", 31, 45, 46, ABSENT, 9, 5);
    named("family empty", 31, 45, 46, EMPTY, 0, 1);
    named("family gothic", 31, 45, 46, GOTHIC, 0, 10);
    named("family far", 31, 45, 46, ARIAL, 20, 3);
    named("family over", 31, 45, 46, ARIAL, 5, 0xFFFFFFFFu);
    named("locale", 41, 56, 57, JAPANESE, 1, 2);
    named("locale wrong", 41, 56, 57, WRONG, 4, 1);
    named("locale empty", 41, 56, 57, EMPTY, 6, 1);
    named("locale same", 41, 56, 57, ENGLISH, 0, 10);
    for (i = 0; i < COUNT(ROOMS); i++) {
        DWORD range[2] = {MARK, MARK};
        text[0] = 'z';
        text[1] = 0;
        add_field("room ", ROOMS[i]);
        add(" hr=");
        add_hex((DWORD)SLOT(layout, 46, NAMEATFN)(layout, 0, text, ROOMS[i], range), 8);
        add(" ");
        add_wide(text);
        add_range(range);
        flush();
    }
    guarded("null family", null_family);
    guarded("null locale", null_locale);
    guarded("null value", null_value);
    guarded("null value beyond", null_value_beyond);
    release(layout);
}

/* 字の間隔 (IDWriteTextLayout1、番号 69 と 70)。 */
static void spacing(DWORD leading, DWORD trailing, DWORD least, DWORD start, DWORD length) {
    DWORD position = 0, rows;
    HRESULT hr = SLOT(layout, 69, SPACEDFN)(layout, leading, trailing, least, start, length);
    add("spacing ");
    add_hex(leading, 8);
    add(",");
    add_hex(trailing, 8);
    add(",");
    add_hex(least, 8);
    add_field(" ", start);
    add("+");
    add_hex(length, 8);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    for (rows = 0; rows < 12; rows++) {
        DWORD value[3] = {MARK, MARK, MARK}, range[2] = {MARK, MARK};
        hr = SLOT(layout, 70, THREEVALUESFN)(layout, position, &value[0], &value[1], &value[2], range);
        add(" ");
        if (hr != 0) {
            add_hex((DWORD)hr, 8);
            break;
        }
        add_words(value, 3);
        add_range(range);
        if (range[1] > 100u) {
            break;
        }
        position = range[0] + range[1];
    }
    flush();
}
static void spacings(void) {
    static const DWORD LEAST[] = {F_NEG_ONE, F_NAN, F_INF, F_MAX, 0x80000000u};
    DWORD i;
    layout = laid();
    spacing(F_ONE, 0x40000000u, 0, 2, 3);
    spacing(F_NEG_ONE, F_NEG_ONE, 0x41200000u, 4, 3);
    spacing(F_NAN, 0, 0, 0, 1);
    spacing(0, F_INF, 0, 0, 1);
    for (i = 0; i < COUNT(LEAST); i++) {
        spacing(0, 0, LEAST[i], 8, 1);
    }
    spacing(0, 0, 0, 0, 0xFFFFFFFFu);
    release(layout);
}

static void sides(void) {
    static const DWORD SIDES[] = {0, F_ONE, F_NEG_ONE, 0x80000000u, F_NAN, F_INF, F_MAX, 1, 0xFF800000u};
    DWORD i, k;
    void *format = gothic(0x41800000u);
    for (i = 0; i < COUNT(SIDES); i++) {
        for (k = 0; k < 2; k++) {
            void *got = (void *)MARK;
            HRESULT hr;
            SetLastError(MARK);
            hr = SLOT(factory, 18, LAYOUTFN)(factory, TEXT, 1, format, k == 0 ? SIDES[i] : F_ONE, k == 1 ? SIDES[i] : F_ONE, &got);
            add_field("side ", k);
            add(" ");
            add_hex(SIDES[i], 8);
            add(" made=");
            add_hex((DWORD)hr, 8);
            add_field(" error=", GetLastError());
            add_field(" out=", kind_of(got));
            if (hr == 0) {
                release(got);
            }
            layout = laid();
            hr = SLOT(layout, 28 + k, SETFN)(layout, SIDES[i]);
            add(" set=");
            add_hex((DWORD)hr, 8);
            add(" ");
            add_hex(bits(SLOT(layout, 42, FLOATFN)(layout)), 8);
            add(",");
            add_hex(bits(SLOT(layout, 43, FLOATFN)(layout)), 8);
            release(layout);
            flush();
        }
    }
    release(format);
}

static void *shared;
static void null_string(void) {
    void *got = (void *)MARK;
    result("null string", SLOT(factory, 18, LAYOUTFN)(factory, NULL, 1, shared, F_ONE, F_ONE, &got));
    line(" out", kind_of(got));
}
static void null_string_empty(void) {
    void *got = (void *)MARK;
    result("null string empty", SLOT(factory, 18, LAYOUTFN)(factory, NULL, 0, shared, F_ONE, F_ONE, &got));
    line(" out", kind_of(got));
}
static void null_format(void) {
    void *got = (void *)MARK;
    result("null format", SLOT(factory, 18, LAYOUTFN)(factory, TEXT, 1, NULL, F_ONE, F_ONE, &got));
    line(" out", kind_of(got));
}
static void null_out(void) { result("null out", SLOT(factory, 18, LAYOUTFN)(factory, TEXT, 1, shared, F_ONE, F_ONE, NULL)); }
static void created(void) {
    static const DWORD PPDS[] = {F_ONE, 0, F_NEG_ONE, F_NAN, F_INF, 0x3fc00000u};
    void *collection_of = NULL;
    DWORD i;
    shared = gothic(0x41800000u);
    SLOT(shared, 3, SETFN)(shared, 2);
    SLOT(shared, 5, SETFN)(shared, 1);
    line("factory before", add_ref(factory));
    release(factory);
    line("made", (DWORD)SLOT(factory, 18, LAYOUTFN)(factory, TEXT, COUNT(TEXT), shared, F_ONE, F_ONE, &layout));
    line(" factory", add_ref(factory));
    release(factory);
    line(" format", add_ref(shared));
    release(shared);
    line(" references", add_ref(layout));
    release(layout);
    SLOT(shared, 3, SETFN)(shared, 1);
    line(" alignment", SLOT(layout, 11, GETFN)(layout));
    line(" wrapping", SLOT(layout, 13, GETFN)(layout));
    line(" collection", (DWORD)SLOT(layout, 19, OUTFN)(layout, &collection_of));
    line(" collection same", collection_of == collection);
    release(collection_of);
    for (i = 0; i < COUNT(PROPERTIES); i++) {
        add(" ");
        add(PROPERTIES[i].name);
        values(&PROPERTIES[i]);
    }
    line(" release", release(layout));
    guarded("null string", null_string);
    guarded("null string empty", null_string_empty);
    guarded("null format", null_format);
    guarded("null out", null_out);
    for (i = 0; i < COUNT(PPDS) * 2; i++) {
        void *got = (void *)MARK;
        HRESULT hr = SLOT(factory, 19, GDILAYOUTFN)(factory, TEXT, COUNT(TEXT), shared, 0x42c80000u, 0x42c80000u, PPDS[i / 2], NULL, (BOOL)(i % 2), &got);
        add("gdi ");
        add_hex(PPDS[i / 2], 8);
        add_field(" ", i % 2);
        add(" hr=");
        add_hex((DWORD)hr, 8);
        add_field(" out=", kind_of(got));
        flush();
        if (hr == 0) {
            metrics_and_lines(" gdi", got);
            clusters(" gdi", got);
            release(got);
        }
    }
    release(shared);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwrange");
    created();
    sides();
    numbers_();
    names_();
    spacings();
    put("dwrange: done\r\n");
    ExitProcess(42);
}
