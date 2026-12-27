/*
 * D3DXGetShaderConstantTable (d3dx9_35.dll。この版に Ex は無い) と、ID3DXConstantTable の問い合わせの方法。
 *
 * 定数の表 (CTAB の注釈) を手で組んだ版ごとのコードから表を作り、返す値、定数の形、ハンドルの同じ・違いを書く。ハンドルは
 * 初めに出た順の番号で、表の中を指す番地は表の先頭 (GetBufferPointer) からの位置で書く。
 */
#include "out.h"
#include "guard.h"

typedef long HRESULT;
typedef unsigned short WORD;
typedef unsigned char BYTE;
typedef const char *D3DXHANDLE;

typedef struct {
    const char *Creator;
    DWORD Version;
    DWORD Constants;
} TABLE_DESC;

typedef struct {
    const char *Name;
    DWORD RegisterSet, RegisterIndex, RegisterCount, Class, Type, Rows, Columns, Elements, StructMembers, Bytes;
    const void *DefaultValue;
} CONSTANT_DESC;

IMPORT HRESULT WINAPI D3DXGetShaderConstantTable(const DWORD *code, void **table);

typedef HRESULT(WINAPI *QUERY_OF)(void *, const BYTE *, void **);
typedef DWORD(WINAPI *COUNT_OF)(void *);
typedef const void *(WINAPI *POINTER_OF)(void *);
typedef HRESULT(WINAPI *DESC_OF)(void *, TABLE_DESC *);
typedef HRESULT(WINAPI *CONSTANT_DESC_OF)(void *, D3DXHANDLE, CONSTANT_DESC *, DWORD *);
typedef DWORD(WINAPI *SAMPLER_OF)(void *, D3DXHANDLE);
typedef D3DXHANDLE(WINAPI *CHILD_OF)(void *, D3DXHANDLE, DWORD);
typedef D3DXHANDLE(WINAPI *NAMED_OF)(void *, D3DXHANDLE, const char *);

#define METHOD(object, slot, type) ((type)(*(void ***)(object))[slot])

/* 表の組み立て。`body` は CTAB の後ろの本体で、位置は本体の先頭から。 */
static BYTE body[2048];
static DWORD used;
static DWORD code[640];

static DWORD text(const char *s) {
    DWORD at = used;
    while ((body[used++] = (BYTE)*s++) != 0) {
    }
    used = (used + 3u) & ~3u;
    return at;
}

static void word(DWORD at, DWORD value) {
    body[at] = (BYTE)value;
    body[at + 1] = (BYTE)(value >> 8);
    body[at + 2] = (BYTE)(value >> 16);
    body[at + 3] = (BYTE)(value >> 24);
}

static void half(DWORD at, DWORD value) {
    body[at] = (BYTE)value;
    body[at + 1] = (BYTE)(value >> 8);
}

static DWORD room(DWORD bytes) {
    DWORD at = used;
    used += bytes;
    return at;
}

/* D3DXSHADER_TYPEINFO。 */
static DWORD type(DWORD class, DWORD kind, DWORD rows, DWORD columns, DWORD elements, DWORD members, DWORD info) {
    DWORD at = room(16);
    half(at, class);
    half(at + 2, kind);
    half(at + 4, rows);
    half(at + 6, columns);
    half(at + 8, elements);
    half(at + 10, members);
    word(at + 12, info);
    return at;
}

typedef struct {
    const char *name;
    DWORD set, index, count, type, value;
} WANTED;

/* 表を組んで `code` に版 `version` のコードを作る。 */
static void build(DWORD version, const WANTED *constants, DWORD count) {
    DWORD creator, target, infos, i, words;
    creator = text("sake guest 1.0");
    target = text(version >= 0xFFFF0000u ? "ps_3_0" : "vs_3_0");
    infos = room(20 * count);
    for (i = 0; i < count; i++) {
        DWORD at = infos + 20 * i;
        word(at, text(constants[i].name));
        half(at + 4, constants[i].set);
        half(at + 6, constants[i].index);
        half(at + 8, constants[i].count);
        half(at + 10, 0);
        word(at + 12, constants[i].type);
        word(at + 16, constants[i].value);
    }
    word(0, 28);
    word(4, creator);
    word(8, version);
    word(12, count);
    word(16, infos);
    word(20, 0);
    word(24, target);
    words = used / 4;
    code[0] = version;
    code[1] = 0xFFFEu | (words + 1) << 16;
    code[2] = (DWORD)'C' | (DWORD)'T' << 8 | (DWORD)'A' << 16 | (DWORD)'B' << 24;
    for (i = 0; i < words; i++) {
        code[3 + i] = *(const DWORD *)(body + 4 * i);
    }
    code[3 + words] = 0x0000FFFFu;
}

/* 本体の先頭は見出し (28 バイト) に空ける。 */
static void clear(void) {
    DWORD i;
    for (i = 0; i < sizeof(body); i++) {
        body[i] = 0;
    }
    used = 28;
}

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

/* 表の定数の並び: 0 は名前の順 (fxc の並べ方)、1 は書いた順、2 は書いた順の逆。 */
static DWORD order;

static int before(const char *a, const char *b) {
    while (*a != 0 && *a == *b) {
        a++;
        b++;
    }
    return (BYTE)*a < (BYTE)*b;
}

static void sort_by_name(WANTED *list, DWORD n) {
    DWORD i, j;
    for (i = 1; i < n; i++) {
        for (j = i; j > 0 && before(list[j].name, list[j - 1].name); j--) {
            WANTED swap = list[j];
            list[j] = list[j - 1];
            list[j - 1] = swap;
        }
    }
}

static void standard(DWORD version) {
    static WANTED list[16];
    DWORD members, value, n = 0, at;
    DWORD float4, direction, power;
    clear();
    float4 = type(VECTOR, TYPE_FLOAT, 1, 4, 1, 0, 0);
    value = room(16);
    word(value, 0x3F800000u);
    word(value + 4, 0x40000000u);
    word(value + 8, 0x40400000u);
    word(value + 12, 0x40800000u);
    list[n++] = (WANTED){"color", FLOAT_SET, 0, 1, float4, 0};
    list[n++] = (WANTED){"world", FLOAT_SET, 1, 4, type(COLUMN_MATRIX, TYPE_FLOAT, 4, 4, 1, 0, 0), 0};
    list[n++] = (WANTED){"rows", FLOAT_SET, 5, 3, type(ROW_MATRIX, TYPE_FLOAT, 3, 4, 1, 0, 0), 0};
    list[n++] = (WANTED){"weights", FLOAT_SET, 8, 3, type(SCALAR, TYPE_FLOAT, 1, 1, 3, 0, 0), 0};
    direction = type(VECTOR, TYPE_FLOAT, 1, 3, 1, 0, 0);
    power = type(SCALAR, TYPE_FLOAT, 1, 1, 1, 0, 0);
    members = room(16);
    at = text("dir");
    word(members, at);
    word(members + 4, direction);
    at = text("power");
    word(members + 8, at);
    word(members + 12, power);
    list[n++] = (WANTED){"light", FLOAT_SET, 11, 4, type(STRUCT, TYPE_VOID, 1, 4, 2, 2, members), 0};
    list[n++] = (WANTED){"flag", BOOL_SET, 0, 1, type(SCALAR, TYPE_BOOL, 1, 1, 1, 0, 0), 0};
    list[n++] = (WANTED){"loop", INT_SET, 0, 1, type(VECTOR, TYPE_INT, 1, 4, 1, 0, 0), 0};
    list[n++] = (WANTED){"n", FLOAT_SET, 15, 1, type(SCALAR, TYPE_INT, 1, 1, 1, 0, 0), 0};
    list[n++] = (WANTED){"tex", SAMPLER_SET, 1, 1, type(OBJECT, TYPE_SAMPLER2D, 1, 1, 1, 0, 0), 0};
    list[n++] = (WANTED){"maps", SAMPLER_SET, 2, 2, type(OBJECT, TYPE_SAMPLER2D, 1, 1, 2, 0, 0), 0};
    list[n++] = (WANTED){"tint", FLOAT_SET, 16, 1, float4, value};
    /* 表の形より使うレジスタが少ない行列。 */
    list[n++] = (WANTED){"short", FLOAT_SET, 17, 2, type(COLUMN_MATRIX, TYPE_FLOAT, 4, 4, 1, 0, 0), 0};
    if (order == 0) {
        sort_by_name(list, n);
    } else if (order == 2) {
        for (at = 0; at < n / 2; at++) {
            WANTED swap = list[at];
            list[at] = list[n - 1 - at];
            list[n - 1 - at] = swap;
        }
    }
    build(version, list, n);
}

static D3DXHANDLE handles[64];
static DWORD handle_count;

static void handle(const char *name, D3DXHANDLE h) {
    DWORD i;
    if (h == NULL) {
        line(name, 0);
        return;
    }
    for (i = 0; i < handle_count && handles[i] != h; i++) {
    }
    if (i == handle_count && handle_count < 64) {
        handles[handle_count++] = h;
    }
    put(name);
    put("=h");
    put_hex(i);
    put("\r\n");
}

static const BYTE *start;
static DWORD length_of_table;

static void place(const char *name, const void *at) {
    const BYTE *p = at;
    if (p == NULL) {
        line(name, 0);
    } else if (p >= start && p < start + length_of_table) {
        put(name);
        put("=+");
        put_hex((DWORD)(p - start));
        put("\r\n");
    } else {
        put(name);
        put("=elsewhere\r\n");
    }
}

static void described(void *table, D3DXHANDLE h) {
    CONSTANT_DESC desc;
    DWORD count = 1, i;
    BYTE *bytes = (BYTE *)&desc;
    HRESULT hr;
    for (i = 0; i < sizeof(desc); i++) {
        bytes[i] = 0xCD;
    }
    hr = METHOD(table, 6, CONSTANT_DESC_OF)(table, h, &desc, &count);
    line(" hr", (DWORD)hr);
    line(" count", count);
    if (hr != 0) {
        line(" word0", *(const DWORD *)bytes);
        return;
    }
    put(" name=");
    put(desc.Name);
    put("\r\n");
    place(" name.at", desc.Name);
    line(" set", desc.RegisterSet);
    line(" index", desc.RegisterIndex);
    line(" regs", desc.RegisterCount);
    line(" class", desc.Class);
    line(" type", desc.Type);
    line(" rows", desc.Rows);
    line(" cols", desc.Columns);
    line(" elements", desc.Elements);
    line(" members", desc.StructMembers);
    line(" bytes", desc.Bytes);
    place(" default", desc.DefaultValue);
}

/* 定数 `h` と、その欄と要素を書く。 */
static void walked(void *table, D3DXHANDLE h, DWORD depth) {
    CONSTANT_DESC desc;
    DWORD count = 1, i;
    described(table, h);
    if (depth > 3 || METHOD(table, 6, CONSTANT_DESC_OF)(table, h, &desc, &count) != 0) {
        return;
    }
    if (desc.Elements > 1) {
        for (i = 0; i <= desc.Elements; i++) {
            D3DXHANDLE element = METHOD(table, 10, CHILD_OF)(table, h, i);
            handle(" element", element);
            if (element != NULL && i < desc.Elements) {
                walked(table, element, depth + 1);
            }
        }
    } else {
        handle(" element0", METHOD(table, 10, CHILD_OF)(table, h, 0));
        handle(" element1", METHOD(table, 10, CHILD_OF)(table, h, 1));
    }
    for (i = 0; i <= desc.StructMembers; i++) {
        D3DXHANDLE member = METHOD(table, 8, CHILD_OF)(table, h, i);
        handle(" member", member);
        if (member != NULL && i < desc.StructMembers) {
            walked(table, member, depth + 1);
        }
    }
}

static const char *const NAMES[] = {"color", "light", "light.dir", "light[1]", "light[1].power", "light[2]", "light.nothing",
                                    "weights", "weights[2]", "weights[3]", "weights[-1]", "weights[1", "weights[x]", "color[0]", "color[1]",
                                    "maps[1]", "tex", "world", "world[0]", "nothing", "", "Color", ".dir", "light.", "light[0].dir", "light[1].dir.x"};

static void looked(void *table) {
    TABLE_DESC desc;
    DWORD i, total;
    HRESULT hr;
    start = METHOD(table, 3, POINTER_OF)(table);
    length_of_table = METHOD(table, 4, COUNT_OF)(table);
    line("size", length_of_table);
    total = 0;
    for (i = 0; i < length_of_table; i++) {
        total = total * 31 + start[i];
    }
    line("sum", total);
    hr = METHOD(table, 5, DESC_OF)(table, &desc);
    line("desc", (DWORD)hr);
    put(" creator=");
    put(desc.Creator);
    put("\r\n");
    place(" creator.at", desc.Creator);
    line(" version", desc.Version);
    line(" constants", desc.Constants);
    for (i = 0; i <= desc.Constants; i++) {
        D3DXHANDLE h = METHOD(table, 8, CHILD_OF)(table, NULL, i);
        handle("top", h);
        if (h != NULL) {
            walked(table, h, 0);
        }
    }
}

static void named(void *table) {
    DWORD i;
    D3DXHANDLE light;
    for (i = 0; i < sizeof(NAMES) / sizeof(NAMES[0]); i++) {
        D3DXHANDLE h = METHOD(table, 9, NAMED_OF)(table, NULL, NAMES[i]);
        put("name '");
        put(NAMES[i]);
        put("'");
        handle("", h);
    }
    light = METHOD(table, 9, NAMED_OF)(table, NULL, "light");
    handle("light>dir", METHOD(table, 9, NAMED_OF)(table, light, "dir"));
    handle("light>[1].power", METHOD(table, 9, NAMED_OF)(table, light, "[1].power"));
    handle("light>nothing", METHOD(table, 9, NAMED_OF)(table, light, "nothing"));
    handle("by string", METHOD(table, 10, CHILD_OF)(table, "weights", 1));
    handle("child of string", METHOD(table, 8, CHILD_OF)(table, "light", 0));
    handle("child of nothing", METHOD(table, 8, CHILD_OF)(table, "nothing", 0));
    handle("element of null", METHOD(table, 10, CHILD_OF)(table, NULL, 0));
    handle("element of null 3", METHOD(table, 10, CHILD_OF)(table, NULL, 3));
    line("sampler tex", METHOD(table, 7, SAMPLER_OF)(table, "tex"));
    line("sampler maps", METHOD(table, 7, SAMPLER_OF)(table, "maps"));
    line("sampler maps[1]", METHOD(table, 7, SAMPLER_OF)(table, "maps[1]"));
    line("sampler color", METHOD(table, 7, SAMPLER_OF)(table, "color"));
    line("sampler nothing", METHOD(table, 7, SAMPLER_OF)(table, "nothing"));
}

/* GetConstantDesc の数と失敗。 */
static void counted(void *table) {
    static CONSTANT_DESC many[8];
    DWORD count, i;
    static const char *const asked[] = {"color", "light", "weights", "nothing"};
    for (i = 0; i < 4; i++) {
        put(asked[i]);
        put("\r\n");
        count = 0;
        line(" zero", (DWORD)METHOD(table, 6, CONSTANT_DESC_OF)(table, asked[i], many, &count));
        line(" count", count);
        count = 5;
        many[1].Name = NULL;
        line(" five", (DWORD)METHOD(table, 6, CONSTANT_DESC_OF)(table, asked[i], many, &count));
        line(" count", count);
        line(" second", many[1].Name != NULL);
        line(" nocount", (DWORD)METHOD(table, 6, CONSTANT_DESC_OF)(table, asked[i], many, NULL));
        count = 7;
        line(" nodesc", (DWORD)METHOD(table, 6, CONSTANT_DESC_OF)(table, asked[i], NULL, &count));
        line(" count", count);
    }
    count = 1;
    line("null handle", (DWORD)METHOD(table, 6, CONSTANT_DESC_OF)(table, NULL, many, &count));
    line(" count", count);
    line("null desc", (DWORD)METHOD(table, 5, DESC_OF)(table, NULL));
}

static const BYTE IID_UNKNOWN[16] = {0, 0, 0, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46};
static const BYTE IID_BUFFER[16] = {0x08, 0xFB, 0xA5, 0x8B, 0x95, 0x51, 0xE2, 0x40, 0xAC, 0x58, 0x0D, 0x98, 0x9C, 0x3A, 0x01, 0x02};
static const BYTE IID_TABLE[16] = {0x8F, 0x75, 0x3C, 0xAB, 0x3E, 0x09, 0x56, 0x43, 0xB7, 0x62, 0x4D, 0xB1, 0x8F, 0x1B, 0x3A, 0x01};
static const BYTE IID_OTHER[16] = {1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16};

static void asked_for(const char *name, void *table, const BYTE *iid) {
    void *out_object = (void *)1;
    HRESULT hr = METHOD(table, 0, QUERY_OF)(table, iid, &out_object);
    line(name, (DWORD)hr);
    line(" same", out_object == table);
    line(" null", out_object == NULL);
    if (hr == 0) {
        line(" released", METHOD(table, 2, COUNT_OF)(table));
    }
}

static void made(const char *name, const DWORD *from) {
    void *table = (void *)0x11111111;
    HRESULT hr;
    SetLastError(0);
    hr = D3DXGetShaderConstantTable(from, &table);
    put(name);
    line(".error", GetLastError());
    line(" hr", (DWORD)hr);
    line(" out.null", table == NULL);
    line(" out.same", table == (void *)0x11111111);
    if (hr == 0) {
        line(" released", METHOD(table, 2, COUNT_OF)(table));
    }
}

static void null_out(void) {
    standard(0xFFFF0300u);
    line("null out", (DWORD)D3DXGetShaderConstantTable(code, NULL));
}

/* 壊れた表。 */
static void broken(const char *name, DWORD at, DWORD value) {
    standard(0xFFFF0300u);
    code[3 + at / 4] = value;
    made(name, code);
}

static const DWORD NONE[] = {0xFFFF0300u, 0x0000FFFFu};
static const DWORD ODD[] = {0x12345678u, 0x0000FFFFu};
static void null_code(void) { made("null code", NULL); }
static void no_table(void) { made("no table", NONE); }
static void odd_version(void) { made("odd version", ODD); }
static void size_24(void) { broken("size 24", 0, 24); }
static void size_32(void) { broken("size 32", 0, 32); }
static void other_version(void) { broken("other version", 8, 0xFFFF0200u); }
static void creator_outside(void) { broken("creator outside", 4, 0x10000); }
static void target_outside(void) { broken("target outside", 24, 0x10000); }
static void infos_outside(void) { broken("infos outside", 16, 0x10000); }
static void constants_many(void) { broken("constants many", 12, 1000); }

/* NULL の名前と、名前で表を引かない呼び出し。 */
static void *held;
static void null_name(void) { handle("null name", METHOD(held, 9, NAMED_OF)(held, NULL, NULL)); }
static void null_sampler(void) { line("sampler null", METHOD(held, 7, SAMPLER_OF)(held, NULL)); }

static void first(void) {
    void *table = NULL;
    void *second = NULL;
    void *copy;
    standard(0xFFFF0300u);
    line("ps", (DWORD)D3DXGetShaderConstantTable(code, &table));
    line("addref", METHOD(table, 1, COUNT_OF)(table));
    line("release", METHOD(table, 2, COUNT_OF)(table));
    looked(table);
    named(table);
    counted(table);
    line("again", (DWORD)D3DXGetShaderConstantTable(code, &second));
    line(" same object", table == second);
    copy = (void *)METHOD(second, 3, POINTER_OF)(second);
    line(" same bytes", copy == (const void *)start);
    line(" points into code", (const DWORD *)copy >= code && (const DWORD *)copy < code + 640);
    /* 別の表のハンドル。 */
    handle("top of second", METHOD(second, 8, CHILD_OF)(second, NULL, 0));
    handle("first's name of second", METHOD(table, 9, NAMED_OF)(table, NULL, "color"));
    asked_for("query unknown", table, IID_UNKNOWN);
    asked_for("query buffer", table, IID_BUFFER);
    asked_for("query table", table, IID_TABLE);
    asked_for("query other", table, IID_OTHER);
    line("released second", METHOD(second, 2, COUNT_OF)(second));
    line("released", METHOD(table, 2, COUNT_OF)(table));
}

static void vertex(void) {
    void *table = NULL;
    standard(0xFFFE0300u);
    line("vs", (DWORD)D3DXGetShaderConstantTable(code, &table));
    handle_count = 0;
    handle("top", METHOD(table, 8, CHILD_OF)(table, NULL, 0));
    line("sampler tex", METHOD(table, 7, SAMPLER_OF)(table, "tex"));
    line("released", METHOD(table, 2, COUNT_OF)(table));
}

static void ordered(const char *name, DWORD wanted) {
    void *table = NULL;
    DWORD i;
    order = wanted;
    standard(0xFFFF0300u);
    put(name);
    line("", (DWORD)D3DXGetShaderConstantTable(code, &table));
    handle_count = 0;
    for (i = 0; i < 12; i++) {
        handle(" top", METHOD(table, 8, CHILD_OF)(table, NULL, i));
    }
    named(table);
    line("released", METHOD(table, 2, COUNT_OF)(table));
    order = 0;
}

static void written(void) { ordered("written order", 1); }
static void reversed(void) { ordered("reversed order", 2); }

/* 欄のある構造体の型。 */
static DWORD structure(DWORD rows, DWORD columns, DWORD elements, const char *const *names, const DWORD *types, DWORD count) {
    DWORD members = room(8 * count), i;
    for (i = 0; i < count; i++) {
        DWORD at = text(names[i]);
        word(members + 8 * i, at);
        word(members + 8 * i + 4, types[i]);
    }
    return type(STRUCT, TYPE_VOID, rows, columns, elements, count, members);
}

static const char *const DEEP_NAMES[] = {"bones[1]", "cut[1]", "cut[3]", "mix.z", "mix.y", "mix.a", "mix.M", "nest.inner.a", "nest.inner",
                                         "nest.y", "st[1].m", "st.b", "flags[2]", "Upper", "upper"};

/* 配列と構造体の既定値、切れたレジスタ、欄の順。 */
static void deep(void) {
    static WANTED list[16];
    static const char *const st_names[] = {"a", "m", "b"};
    static const char *const mix_names[] = {"z", "y", "a", "M"};
    static const char *const inner_names[] = {"z", "a"};
    static const char *const nest_names[] = {"inner", "y"};
    DWORD types[4], n = 0, value, i, inner;
    void *table = NULL;
    clear();
    value = room(512);
    for (i = 0; i < 128; i++) {
        word(value + 4 * i, 0x3F800000u + i);
    }
    list[n++] = (WANTED){"bones", FLOAT_SET, 0, 6, type(COLUMN_MATRIX, TYPE_FLOAT, 4, 3, 2, 0, 0), value};
    list[n++] = (WANTED){"counts", INT_SET, 1, 2, type(VECTOR, TYPE_INT, 1, 4, 2, 0, 0), value};
    list[n++] = (WANTED){"cut", FLOAT_SET, 6, 2, type(VECTOR, TYPE_FLOAT, 1, 4, 4, 0, 0), value};
    list[n++] = (WANTED){"flags", BOOL_SET, 1, 3, type(SCALAR, TYPE_BOOL, 1, 1, 3, 0, 0), value};
    types[0] = type(SCALAR, TYPE_FLOAT, 1, 1, 1, 0, 0);
    types[1] = type(VECTOR, TYPE_FLOAT, 1, 2, 1, 0, 0);
    types[2] = type(VECTOR, TYPE_FLOAT, 1, 3, 1, 0, 0);
    types[3] = type(COLUMN_MATRIX, TYPE_FLOAT, 2, 3, 1, 0, 0);
    list[n++] = (WANTED){"mix", FLOAT_SET, 8, 6, structure(1, 12, 1, mix_names, types, 4), value};
    types[0] = type(SCALAR, TYPE_FLOAT, 1, 1, 1, 0, 0);
    types[1] = type(SCALAR, TYPE_FLOAT, 1, 1, 2, 0, 0);
    inner = structure(1, 3, 2, inner_names, types, 2);
    types[0] = inner;
    types[1] = type(SCALAR, TYPE_FLOAT, 1, 1, 1, 0, 0);
    list[n++] = (WANTED){"nest", FLOAT_SET, 14, 7, structure(1, 7, 1, nest_names, types, 2), value};
    types[0] = type(VECTOR, TYPE_FLOAT, 1, 2, 1, 0, 0);
    types[1] = type(ROW_MATRIX, TYPE_FLOAT, 3, 3, 1, 0, 0);
    types[2] = type(SCALAR, TYPE_FLOAT, 1, 1, 1, 0, 0);
    list[n++] = (WANTED){"st", FLOAT_SET, 22, 10, structure(1, 12, 2, st_names, types, 3), value};
    list[n++] = (WANTED){"upper", FLOAT_SET, 32, 1, type(VECTOR, TYPE_FLOAT, 1, 4, 1, 0, 0), 0};
    build(0xFFFE0300u, list, n);
    line("deep", (DWORD)D3DXGetShaderConstantTable(code, &table));
    handle_count = 0;
    looked(table);
    for (i = 0; i < sizeof(DEEP_NAMES) / sizeof(DEEP_NAMES[0]); i++) {
        D3DXHANDLE h = METHOD(table, 9, NAMED_OF)(table, NULL, DEEP_NAMES[i]);
        put("deep name '");
        put(DEEP_NAMES[i]);
        put("'");
        handle("", h);
    }
    line("released", METHOD(table, 2, COUNT_OF)(table));
}

static const char *const SPELLED[] = {"weights[01]", "weights[ 1]", "weights[1 ]", "weights[+1]", "weights[]", "weights[1]x", "weights[4294967297]",
                                      "weights[0x1]", "weights[1][0]", "light[0]dir", "light..dir", "light[0].", "light[0][0]", "color[0][0]", "color[0].x",
                                      "weights.x", "maps[1].x", "[0]", "weights [1]"};

/* 名前の書き方、bool と int のレジスタの数、数 0 の GetConstantDesc。 */
static void spelled(void) {
    static WANTED list[8];
    static CONSTANT_DESC one;
    DWORD n = 0, i, count;
    void *table = NULL;
    standard(0xFFFF0300u);
    line("spelled", (DWORD)D3DXGetShaderConstantTable(code, &table));
    handle_count = 0;
    for (i = 0; i < sizeof(SPELLED) / sizeof(SPELLED[0]); i++) {
        D3DXHANDLE h = METHOD(table, 9, NAMED_OF)(table, NULL, SPELLED[i]);
        put("spelled '");
        put(SPELLED[i]);
        put("'");
        handle("", h);
    }
    count = 0;
    one.Name = NULL;
    line("count 0", (DWORD)METHOD(table, 6, CONSTANT_DESC_OF)(table, "color", &one, &count));
    line(" count", count);
    line(" written", one.Name != NULL);
    line("released", METHOD(table, 2, COUNT_OF)(table));
    clear();
    list[n++] = (WANTED){"bm", BOOL_SET, 0, 12, type(COLUMN_MATRIX, TYPE_BOOL, 3, 2, 2, 0, 0), 0};
    list[n++] = (WANTED){"bv", BOOL_SET, 12, 8, type(VECTOR, TYPE_BOOL, 1, 4, 2, 0, 0), 0};
    list[n++] = (WANTED){"fb", FLOAT_SET, 0, 2, type(VECTOR, TYPE_BOOL, 1, 4, 2, 0, 0), 0};
    list[n++] = (WANTED){"im", INT_SET, 0, 8, type(ROW_MATRIX, TYPE_INT, 2, 3, 4, 0, 0), 0};
    list[n++] = (WANTED){"ms", FLOAT_SET, 2, 8, type(ROW_MATRIX, TYPE_FLOAT, 2, 2, 4, 0, 0), 0};
    build(0xFFFF0300u, list, n);
    line("sets", (DWORD)D3DXGetShaderConstantTable(code, &table));
    handle_count = 0;
    looked(table);
    line("released", METHOD(table, 2, COUNT_OF)(table));
}

static void tried(const char *name, void (*body_of)(void)) {
    if (escapes(body_of)) {
        put(name);
        line(".raised", raised);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3dxconst: start\r\n");
    tried("first", first);
    tried("vertex", vertex);
    standard(0xFFFF0300u);
    tried("deep", deep);
    tried("spelled", spelled);
    tried("written", written);
    tried("reversed", reversed);
    standard(0xFFFF0300u);
    D3DXGetShaderConstantTable(code, &held);
    tried("null name", null_name);
    tried("null sampler", null_sampler);
    tried("null code", null_code);
    tried("no table", no_table);
    tried("odd version", odd_version);
    tried("size 24", size_24);
    tried("size 32", size_32);
    tried("other version", other_version);
    tried("creator outside", creator_outside);
    tried("target outside", target_outside);
    tried("infos outside", infos_outside);
    tried("constants many", constants_many);
    tried("null out", null_out);
    put("d3dxconst: end\r\n");
    ExitProcess(42);
}
