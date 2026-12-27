/*
 * ID3DXConstantTable の値を書く方法 (SetDefaults、SetValue、SetBool…SetMatrixTransposePointerArray)。
 *
 * 装置は手で作った IDirect3DDevice9 の表で、Set{Vertex,Pixel}ShaderConstant{F,I,B} の初めのレジスタ、数、語を書く。ほかの
 * 方法を呼ぶと落ちる。定数の形とレジスタの組ごとに、書く方法を順に呼ぶ。
 */
#include "out.h"
#include "guard.h"
#include "d3dxctab.h"

typedef long HRESULT;
typedef const char *D3DXHANDLE;

IMPORT HRESULT WINAPI D3DXGetShaderConstantTable(const DWORD *code, void **table);

typedef DWORD(WINAPI *COUNT_OF)(void *);
typedef D3DXHANDLE(WINAPI *NAMED_OF)(void *, D3DXHANDLE, const char *);
typedef HRESULT(WINAPI *DEFAULTS_OF)(void *, void *);
typedef HRESULT(WINAPI *WORD_OF)(void *, void *, D3DXHANDLE, DWORD);
typedef HRESULT(WINAPI *DATA_OF)(void *, void *, D3DXHANDLE, const void *);
typedef HRESULT(WINAPI *ARRAY_OF)(void *, void *, D3DXHANDLE, const void *, DWORD);

#define METHOD(object, slot, type) ((type)(*(void ***)(object))[slot])

#define BOOL_SET 0
#define INT_SET 1
#define FLOAT_SET 2
#define SAMPLER_SET 3
#define SCALAR 0
#define VECTOR 1
#define ROW_MATRIX 2
#define COLUMN_MATRIX 3
#define OBJECT 4
#define STRUCT 5
#define TYPE_BOOL 1
#define TYPE_INT 2
#define TYPE_FLOAT 3
#define TYPE_SAMPLER2D 12
#define TYPE_VOID 0

static DWORD calls;
static HRESULT returned;

static void words(const char *name, DWORD start, const DWORD *data, DWORD count, DWORD per) {
    DWORD i, j;
    calls++;
    put("  ");
    put(name);
    put(" ");
    put_hex(start);
    put(" ");
    put_hex(count);
    put(":");
    for (i = 0; i < count && i < 24; i++) {
        for (j = 0; j < per; j++) {
            put(j == 0 ? " " : ",");
            put_hex(data[per * i + j]);
        }
    }
    put("\r\n");
}

#define STORE(function, name, per)                                                                 \
    static HRESULT WINAPI function(void *self, DWORD start, const DWORD *data, DWORD count) {      \
        (void)self;                                                                                \
        words(name, start, data, count, per);                                                      \
        return returned;                                                                             \
    }

STORE(vertex_f, "vF", 4)
STORE(vertex_i, "vI", 4)
STORE(vertex_b, "vB", 1)
STORE(pixel_f, "pF", 4)
STORE(pixel_i, "pI", 4)
STORE(pixel_b, "pB", 1)

static DWORD WINAPI add_reference(void *self) {
    (void)self;
    put("  AddRef\r\n");
    return 2;
}

static DWORD WINAPI release_device(void *self) {
    (void)self;
    put("  Release\r\n");
    return 1;
}

static void *slots[119];
static void **device = slots;

static void fake_device(void) {
    slots[1] = (void *)add_reference;
    slots[2] = (void *)release_device;
    slots[94] = (void *)vertex_f;
    slots[96] = (void *)vertex_i;
    slots[98] = (void *)vertex_b;
    slots[109] = (void *)pixel_f;
    slots[111] = (void *)pixel_i;
    slots[113] = (void *)pixel_b;
}

/* 欄のある構造体の型。 */
static DWORD structure(DWORD columns, DWORD elements, const char *const *names, const DWORD *types, DWORD count) {
    DWORD members = room(8 * count), i;
    for (i = 0; i < count; i++) {
        DWORD at = text(names[i]);
        word(members + 8 * i, at);
        word(members + 8 * i + 4, types[i]);
    }
    return type(STRUCT, TYPE_VOID, 1, columns, elements, count, members);
}

/* 組の番号で呼ぶ定数の名前。 */
static const char *asked[40];
static DWORD asked_count;

static WANTED list[40];
static DWORD listed;

static void add(const char *name, DWORD set, DWORD index, DWORD count, DWORD of, DWORD value) {
    list[listed++] = (WANTED){name, set, index, count, of, value};
    asked[asked_count++] = name;
}

/* 表 `page` に定数を組む。名前は名前の順に書く。 */
static void build_page(DWORD version, DWORD page) {
    static const char *const member_names[] = {"dir", "power", "m"};
    DWORD types[3], value, i;
    clear();
    listed = 0;
    asked_count = 0;
    value = room(256);
    for (i = 0; i < 64; i++) {
        word(value + 4 * i, i % 3 == 0 ? 0 : 0x40000000u + 0x00100000u * i);
    }
    types[0] = type(VECTOR, TYPE_FLOAT, 1, 3, 1, 0, 0);
    types[1] = type(SCALAR, TYPE_FLOAT, 1, 1, 1, 0, 0);
    types[2] = type(COLUMN_MATRIX, TYPE_FLOAT, 2, 2, 1, 0, 0);
    if (page == 0) {
        add("arr", FLOAT_SET, 0, 3, type(SCALAR, TYPE_FLOAT, 1, 1, 3, 0, 0), 0);
        add("c23", FLOAT_SET, 3, 3, type(COLUMN_MATRIX, TYPE_FLOAT, 2, 3, 1, 0, 0), 0);
        add("cm", FLOAT_SET, 6, 4, type(COLUMN_MATRIX, TYPE_FLOAT, 4, 4, 1, 0, 0), 0);
        add("cuta", FLOAT_SET, 10, 2, type(VECTOR, TYPE_FLOAT, 1, 4, 4, 0, 0), 0);
        add("cutm", FLOAT_SET, 12, 2, type(COLUMN_MATRIX, TYPE_FLOAT, 4, 4, 1, 0, 0), 0);
        add("r32", FLOAT_SET, 14, 3, type(ROW_MATRIX, TYPE_FLOAT, 3, 2, 1, 0, 0), 0);
        add("rm", FLOAT_SET, 17, 3, type(ROW_MATRIX, TYPE_FLOAT, 3, 4, 1, 0, 0), 0);
        add("s", FLOAT_SET, 20, 1, types[1], 0);
        add("v2a", FLOAT_SET, 21, 3, type(VECTOR, TYPE_FLOAT, 1, 2, 3, 0, 0), 0);
        add("v3", FLOAT_SET, 24, 1, types[0], 0);
        add("v4", FLOAT_SET, 25, 1, type(VECTOR, TYPE_FLOAT, 1, 4, 1, 0, 0), 0);
    } else if (page == 1) {
        add("fb", FLOAT_SET, 0, 1, type(VECTOR, TYPE_BOOL, 1, 4, 1, 0, 0), 0);
        add("iv", FLOAT_SET, 1, 1, type(VECTOR, TYPE_INT, 1, 4, 1, 0, 0), 0);
        add("light", FLOAT_SET, 2, 8, structure(8, 2, member_names, types, 3), 0);
        add("marr", FLOAT_SET, 10, 6, type(COLUMN_MATRIX, TYPE_FLOAT, 3, 3, 2, 0, 0), 0);
        add("n", FLOAT_SET, 16, 1, type(SCALAR, TYPE_INT, 1, 1, 1, 0, 0), 0);
        add("rarr", FLOAT_SET, 17, 4, type(ROW_MATRIX, TYPE_FLOAT, 2, 3, 2, 0, 0), 0);
        add("tex", SAMPLER_SET, 0, 1, type(OBJECT, TYPE_SAMPLER2D, 1, 1, 1, 0, 0), 0);
    } else if (page == 2) {
        add("b", BOOL_SET, 0, 1, type(SCALAR, TYPE_BOOL, 1, 1, 1, 0, 0), 0);
        add("ba", BOOL_SET, 1, 3, type(SCALAR, TYPE_BOOL, 1, 1, 3, 0, 0), 0);
        add("bf", BOOL_SET, 4, 1, types[1], 0);
        add("bm", BOOL_SET, 5, 6, type(COLUMN_MATRIX, TYPE_BOOL, 3, 2, 1, 0, 0), 0);
        add("bv", BOOL_SET, 11, 4, type(VECTOR, TYPE_BOOL, 1, 4, 1, 0, 0), 0);
        add("fi", INT_SET, 0, 1, types[1], 0);
        add("i", INT_SET, 1, 1, type(VECTOR, TYPE_INT, 1, 4, 1, 0, 0), 0);
        add("ia", INT_SET, 2, 2, type(SCALAR, TYPE_INT, 1, 1, 2, 0, 0), 0);
        add("im", INT_SET, 4, 2, type(ROW_MATRIX, TYPE_INT, 2, 3, 1, 0, 0), 0);
    }
    if (page == 4) {
        /* float のレジスタに置く int と bool の形。 */
        add("b2", FLOAT_SET, 0, 1, type(VECTOR, TYPE_BOOL, 1, 2, 1, 0, 0), 0);
        add("bm", FLOAT_SET, 1, 2, type(ROW_MATRIX, TYPE_BOOL, 2, 4, 1, 0, 0), 0);
        add("bs", FLOAT_SET, 3, 1, type(SCALAR, TYPE_BOOL, 1, 1, 1, 0, 0), 0);
        add("i2", FLOAT_SET, 4, 1, type(VECTOR, TYPE_INT, 1, 2, 1, 0, 0), 0);
        add("i3", FLOAT_SET, 5, 1, type(VECTOR, TYPE_INT, 1, 3, 1, 0, 0), 0);
        add("i4a", FLOAT_SET, 6, 2, type(VECTOR, TYPE_INT, 1, 4, 2, 0, 0), 0);
        add("ia", FLOAT_SET, 8, 3, type(SCALAR, TYPE_INT, 1, 1, 3, 0, 0), 0);
        add("ic", FLOAT_SET, 11, 4, type(COLUMN_MATRIX, TYPE_INT, 4, 4, 1, 0, 0), 0);
        add("ir", FLOAT_SET, 15, 2, type(ROW_MATRIX, TYPE_INT, 2, 4, 1, 0, 0), 0);
    } else if (page == 5) {
        /* int と bool のレジスタに置くほかの型。 */
        add("bf4", BOOL_SET, 0, 4, type(VECTOR, TYPE_FLOAT, 1, 4, 1, 0, 0), 0);
        add("bfm", BOOL_SET, 4, 4, type(ROW_MATRIX, TYPE_FLOAT, 2, 2, 1, 0, 0), 0);
        add("bi", BOOL_SET, 8, 1, type(SCALAR, TYPE_INT, 1, 1, 1, 0, 0), 0);
        add("bi4", BOOL_SET, 9, 4, type(VECTOR, TYPE_INT, 1, 4, 1, 0, 0), 0);
        add("fa", INT_SET, 0, 2, type(SCALAR, TYPE_FLOAT, 1, 1, 2, 0, 0), 0);
        add("fv", INT_SET, 2, 1, type(VECTOR, TYPE_FLOAT, 1, 4, 1, 0, 0), 0);
        add("ib", INT_SET, 3, 1, type(VECTOR, TYPE_BOOL, 1, 4, 1, 0, 0), 0);
        add("is", INT_SET, 4, 1, type(SCALAR, TYPE_INT, 1, 1, 1, 0, 0), 0);
    } else if (page == 6) {
        /* 初めの欄の形が違う構造体。 */
        static const char *const two[] = {"a", "b"};
        DWORD pair[2];
        pair[0] = types[1];
        pair[1] = type(VECTOR, TYPE_FLOAT, 1, 4, 1, 0, 0);
        add("sa", FLOAT_SET, 0, 4, structure(5, 2, two, pair, 2), 0);
        pair[0] = type(COLUMN_MATRIX, TYPE_FLOAT, 3, 3, 1, 0, 0);
        pair[1] = types[1];
        add("sm", FLOAT_SET, 4, 8, structure(10, 2, two, pair, 2), 0);
        pair[0] = type(VECTOR, TYPE_FLOAT, 1, 2, 3, 0, 0);
        add("sv", FLOAT_SET, 12, 8, structure(7, 2, two, pair, 2), 0);
        pair[0] = type(VECTOR, TYPE_INT, 1, 4, 1, 0, 0);
        pair[1] = type(VECTOR, TYPE_BOOL, 1, 4, 1, 0, 0);
        add("sx", FLOAT_SET, 20, 2, structure(8, 1, two, pair, 2), 0);
        pair[0] = structure(2, 1, two, pair, 2);
        pair[1] = types[1];
        add("sy", FLOAT_SET, 22, 3, structure(9, 1, two, pair, 2), 0);
    } else if (page == 3) {
        listed = 0;
        asked_count = 0;
        types[2] = type(COLUMN_MATRIX, TYPE_FLOAT, 2, 2, 1, 0, 0);
        add("bdef", BOOL_SET, 0, 2, type(SCALAR, TYPE_BOOL, 1, 1, 2, 0, 0), value);
        add("idef", INT_SET, 0, 1, type(VECTOR, TYPE_INT, 1, 4, 1, 0, 0), value);
        add("light", FLOAT_SET, 0, 8, structure(8, 2, member_names, types, 3), value);
        add("mdef", FLOAT_SET, 8, 3, type(COLUMN_MATRIX, TYPE_FLOAT, 3, 3, 1, 0, 0), value);
        add("none", FLOAT_SET, 11, 1, type(VECTOR, TYPE_FLOAT, 1, 4, 1, 0, 0), 0);
        add("tint", FLOAT_SET, 12, 1, type(VECTOR, TYPE_FLOAT, 1, 4, 1, 0, 0), value + 16);
    }
    build(version, list, listed);
}

/* 書く値。float は 1.5、-2.75、0、…、int は 5、-3、0、…、bool は 0、1、2、…。 */
static DWORD floats[256];
static int ints[256];
static DWORD bools[256];
static const void *pointers[4];

static void fill(void) {
    static const DWORD first[] = {0x3FC00000u, 0xC0300000u, 0x00000000u, 0x40400000u, 0x80000000u, 0x7FC00000u, 0x3F000000u, 0x4F800000u};
    DWORD i;
    for (i = 0; i < 256; i++) {
        floats[i] = i < 8 ? first[i] : 0x41000000u + 0x00010000u * i;
        ints[i] = i % 3 == 0 ? 0 : (i % 3 == 1 ? (int)(100 + i) : -(int)(100 + i));
        bools[i] = i % 3;
    }
    for (i = 0; i < 4; i++) {
        pointers[i] = floats + 100 + 20 * i;
    }
}

static void *table;

static void result(const char *name, HRESULT hr) {
    put(" ");
    put(name);
    line("", (DWORD)hr);
}

#define WORD_CALL(label, slot, value) result(label, METHOD(table, slot, WORD_OF)(table, &device, h, value))
#define DATA_CALL(label, slot, data) result(label, METHOD(table, slot, DATA_OF)(table, &device, h, data))
#define ARRAY_CALL(label, slot, data, count) result(label, METHOD(table, slot, ARRAY_OF)(table, &device, h, data, count))

/* 構造体の定数か。番地の並びと転置をここに渡すと、書かれる値が渡した値の並びだけで決まらないので呼ばない。 */
static int structured(const char *name) {
    static const char *const names[] = {"light", "light[1]", "sa", "sm", "sv", "sx", "sy"};
    DWORD i, j;
    for (i = 0; i < sizeof(names) / sizeof(names[0]); i++) {
        for (j = 0; names[i][j] == name[j] && name[j] != 0; j++) {
        }
        if (names[i][j] == name[j]) {
            return 1;
        }
    }
    return 0;
}

static void every(D3DXHANDLE h) {
    ARRAY_CALL("value 4", 12, floats + 32, 4);
    ARRAY_CALL("value 20", 12, floats, 20);
    ARRAY_CALL("value 400", 12, floats + 8, 400);
    WORD_CALL("bool", 13, 5);
    ARRAY_CALL("bools", 14, bools + 1, 7);
    WORD_CALL("int", 15, (DWORD)-3);
    ARRAY_CALL("ints", 16, ints + 1, 7);
    WORD_CALL("float", 17, 0x40300000u);
    ARRAY_CALL("floats", 18, floats, 6);
    ARRAY_CALL("floats 40", 18, floats + 40, 40);
    ARRAY_CALL("floats odd", 18, floats + 4, 16);
    DATA_CALL("vector", 19, floats + 64);
    ARRAY_CALL("vectors", 20, floats + 68, 3);
    DATA_CALL("matrix", 21, floats + 80);
    ARRAY_CALL("matrices", 22, floats + 120, 2);
    if (structured(h)) {
        return;
    }
    ARRAY_CALL("pointers", 23, pointers, 2);
    DATA_CALL("transpose", 24, floats + 160);
    ARRAY_CALL("transposes", 25, floats + 180, 2);
    ARRAY_CALL("transpose pointers", 26, pointers, 2);
}

static void paged(DWORD version, DWORD page) {
    DWORD i;
    build_page(version, page);
    line("table", (DWORD)D3DXGetShaderConstantTable(code, &table));
    for (i = 0; i < asked_count; i++) {
        put("constant ");
        put(asked[i]);
        put("\r\n");
        every(asked[i]);
    }
    line("released", METHOD(table, 2, COUNT_OF)(table));
}

static void floats_pixel(void) { paged(0xFFFF0300u, 0); }
static void mixed_pixel(void) { paged(0xFFFF0300u, 1); }
static void sets_vertex(void) { paged(0xFFFE0300u, 2); }

static void kinds_float(void) { paged(0xFFFF0300u, 4); }
static void kinds_other(void) { paged(0xFFFF0300u, 5); }
static void structures(void) { paged(0xFFFF0300u, 6); }

static void parts(void) {
    static const char *const names[] = {"light[1]", "light[1].power", "light.dir", "light[0].m", "marr[1]", "rarr[1]", "nothing"};
    DWORD i;
    build_page(0xFFFF0300u, 1);
    line("table", (DWORD)D3DXGetShaderConstantTable(code, &table));
    for (i = 0; i < sizeof(names) / sizeof(names[0]); i++) {
        put("part ");
        put(names[i]);
        put("\r\n");
        every(names[i]);
    }
    line("released", METHOD(table, 2, COUNT_OF)(table));
}

static void defaults(void) {
    static const char *const names[] = {"bdef", "idef", "light", "light[1]", "mdef", "none", "tint"};
    DWORD i;
    build_page(0xFFFE0300u, 3);
    line("table", (DWORD)D3DXGetShaderConstantTable(code, &table));
    result("defaults", METHOD(table, 11, DEFAULTS_OF)(table, &device));
    returned = (HRESULT)0x80004005L;
    result("defaults failing", METHOD(table, 11, DEFAULTS_OF)(table, &device));
    returned = 1;
    result("defaults one", METHOD(table, 11, DEFAULTS_OF)(table, &device));
    returned = 0;
    for (i = 0; i < sizeof(names) / sizeof(names[0]); i++) {
        put("default ");
        put(names[i]);
        put("\r\n");
        every(names[i]);
    }
    result("defaults after", METHOD(table, 11, DEFAULTS_OF)(table, &device));
    line("released", METHOD(table, 2, COUNT_OF)(table));
    build_page(0xFFFF0300u, 0);
    line("table", (DWORD)D3DXGetShaderConstantTable(code, &table));
    result("no defaults", METHOD(table, 11, DEFAULTS_OF)(table, &device));
    line("released", METHOD(table, 2, COUNT_OF)(table));
}

static void refused(void) {
    D3DXHANDLE h;
    build_page(0xFFFF0300u, 0);
    line("table", (DWORD)D3DXGetShaderConstantTable(code, &table));
    h = "v4";
    result("count 0", METHOD(table, 18, ARRAY_OF)(table, &device, h, floats, 0));
    result("vectors 0", METHOD(table, 20, ARRAY_OF)(table, &device, h, floats, 0));
    result("value 0", METHOD(table, 12, ARRAY_OF)(table, &device, h, floats, 0));
    result("value 3", METHOD(table, 12, ARRAY_OF)(table, &device, h, floats, 3));
    result("value 17", METHOD(table, 12, ARRAY_OF)(table, &device, "arr", floats, 7));
    result("count 0 data null", METHOD(table, 18, ARRAY_OF)(table, &device, h, NULL, 0));
    result("handle null", METHOD(table, 17, WORD_OF)(table, &device, NULL, 0x3F800000u));
    result("handle unknown", METHOD(table, 17, WORD_OF)(table, &device, "nothing", 0x3F800000u));
    result("matrices 0", METHOD(table, 22, ARRAY_OF)(table, &device, "cm", floats, 0));
    returned = (HRESULT)0x80004005L;
    result("failing float", METHOD(table, 17, WORD_OF)(table, &device, h, 0x3F800000u));
    returned = 1;
    result("one float", METHOD(table, 17, WORD_OF)(table, &device, h, 0x3F800000u));
    returned = 0;
    line("released", METHOD(table, 2, COUNT_OF)(table));
    build_page(0xFFFF0300u, 1);
    line("table", (DWORD)D3DXGetShaderConstantTable(code, &table));
    returned = (HRESULT)0x80004005L;
    result("failing light", METHOD(table, 12, ARRAY_OF)(table, &device, "light", floats, 400));
    returned = 0;
    line("released", METHOD(table, 2, COUNT_OF)(table));
}

/* 落ちる形は一つずつ試す。 */
static void null_device(void) { result("null device", METHOD(table, 17, WORD_OF)(table, NULL, "v4", 0)); }
static void null_data(void) { result("null data", METHOD(table, 19, DATA_OF)(table, &device, "v4", NULL)); }
static void null_array(void) { result("null array", METHOD(table, 18, ARRAY_OF)(table, &device, "v4", NULL, 4)); }
static void null_value(void) { result("null value", METHOD(table, 12, ARRAY_OF)(table, &device, "v4", NULL, 16)); }
static void null_defaults(void) { result("null defaults", METHOD(table, 11, DEFAULTS_OF)(table, NULL)); }

static void tried(const char *name, void (*body_of)(void)) {
    if (escapes(body_of)) {
        put(name);
        line(".raised", raised);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3dxset: start\r\n");
    fake_device();
    fill();
    tried("floats", floats_pixel);
    tried("mixed", mixed_pixel);
    tried("sets", sets_vertex);
    tried("kinds float", kinds_float);
    tried("kinds other", kinds_other);
    tried("structures", structures);
    tried("parts", parts);
    tried("defaults", defaults);
    tried("refused", refused);
    build_page(0xFFFF0300u, 0);
    D3DXGetShaderConstantTable(code, &table);
    tried("null device", null_device);
    tried("null data", null_data);
    tried("null array", null_array);
    tried("null value", null_value);
    tried("null defaults", null_defaults);
    put("d3dxset: end\r\n");
    ExitProcess(42);
}
