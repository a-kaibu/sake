/*
 * x64 の oleaut32 の VARIANT の関数: VariantInit・VariantClear・VariantCopy・VariantCopyInd・VariantChangeType(Ex)・
 * VarAdd・VarSub・VarMul・VarDiv・VarIdiv・VarMod・VarNeg。
 *
 * VARIANT は 24 バイト。書き先は 0xDD で埋めて、呼んだ後の 24 バイトを四語ずつ全て書く (番地を持つ中身は番地でなく指す先を書く)。
 */
#include "row.h"

typedef unsigned short WCHAR;
typedef long HRESULT;

typedef struct {
    unsigned short type;
    unsigned short spare[3];
    unsigned long long value;
    unsigned long long info;
} VARIANT;

typedef struct Object Object;
typedef struct {
    HRESULT(WINAPI *query)(Object *self, const void *id, void **out);
    DWORD(WINAPI *add_ref)(Object *self);
    DWORD(WINAPI *release)(Object *self);
} Table;
struct Object {
    const Table *table;
    DWORD references;
};

IMPORT WCHAR *WINAPI SysAllocString(const WCHAR *text);
IMPORT void WINAPI SysFreeString(WCHAR *string);
IMPORT void WINAPI VariantInit(VARIANT *value);
IMPORT HRESULT WINAPI VariantClear(VARIANT *value);
IMPORT HRESULT WINAPI VariantCopy(VARIANT *to, const VARIANT *from);
IMPORT HRESULT WINAPI VariantCopyInd(VARIANT *to, const VARIANT *from);
IMPORT HRESULT WINAPI VariantChangeType(VARIANT *to, const VARIANT *from, unsigned short flags, unsigned short kind);
IMPORT HRESULT WINAPI VariantChangeTypeEx(VARIANT *to, const VARIANT *from, DWORD locale, unsigned short flags, unsigned short kind);
IMPORT HRESULT WINAPI VarAdd(const VARIANT *left, const VARIANT *right, VARIANT *to);
IMPORT HRESULT WINAPI VarSub(const VARIANT *left, const VARIANT *right, VARIANT *to);
IMPORT HRESULT WINAPI VarMul(const VARIANT *left, const VARIANT *right, VARIANT *to);
IMPORT HRESULT WINAPI VarDiv(const VARIANT *left, const VARIANT *right, VARIANT *to);
IMPORT HRESULT WINAPI VarIdiv(const VARIANT *left, const VARIANT *right, VARIANT *to);
IMPORT HRESULT WINAPI VarMod(const VARIANT *left, const VARIANT *right, VARIANT *to);
IMPORT HRESULT WINAPI VarNeg(const VARIANT *value, VARIANT *to);

#define MARKER 0x7766554433221100ull
#define VT_EMPTY 0
#define VT_NULL 1
#define VT_I2 2
#define VT_I4 3
#define VT_R8 5
#define VT_BSTR 8
#define VT_DISPATCH 9
#define VT_VARIANT 12
#define VT_UNKNOWN 13
#define VT_BYREF 0x4000

static HRESULT WINAPI query(Object *self, const void *id, void **out) {
    const unsigned char *bytes = id;
    add_text(" q");
    add_number(bytes[0]);
    self->references++;
    *out = self;
    return 0;
}

static DWORD WINAPI add_ref(Object *self) {
    return ++self->references;
}

static DWORD WINAPI release(Object *self) {
    return --self->references;
}

static const Table table = {query, add_ref, release};

static void fill(VARIANT *value) {
    unsigned char *bytes = (unsigned char *)value;
    DWORD i;
    for (i = 0; i < sizeof(*value); i++) {
        bytes[i] = 0xDD;
    }
}

/* 書き先: 種類は VT_EMPTY で、他のバイトは 0xDD。 */
static void blank(VARIANT *value) {
    fill(value);
    value->type = VT_EMPTY;
}

static VARIANT make(unsigned short type, unsigned long long value) {
    VARIANT made = {type, {0x1111, 0x2222, 0x3333}, value, MARKER};
    return made;
}

static void words(const void *at, DWORD from, DWORD count) {
    const DWORD *word = at;
    DWORD i;
    for (i = from; i < from + count; i++) {
        add(' ');
        add_number(word[i]);
    }
}

static void text(const WCHAR *value) {
    DWORD i, units;
    if (value == NULL) {
        add_text(" null");
        return;
    }
    units = ((const DWORD *)value)[-1] / 2;
    add(' ');
    add_number(units);
    add(':');
    for (i = 0; i < units; i++) {
        add((char)value[i]);
    }
}

/* 種類と予約の語、中身。番地を持つ種類は、`other` と同じ番地なら same、0 なら null、他は new と指す先。 */
static void dump(const VARIANT *value, unsigned long long other) {
    unsigned short type = value->type;
    add_text(" <");
    words(value, 0, 2);
    if (type == VT_BSTR || type == VT_UNKNOWN || type == VT_DISPATCH || (type & VT_BYREF) != 0) {
        if (value->value == 0) {
            add_text(" null");
        } else if (value->value == other) {
            add_text(" same");
        } else {
            add_text(" new");
            if (type == VT_BSTR) {
                text((const WCHAR *)value->value);
            }
        }
        words(value, 4, 2);
    } else if (other != 0 && value->value == other) {
        add_text(" kept");
        words(value, 4, 2);
    } else {
        words(value, 2, 4);
    }
    add_text(" >");
}

static void begin(const char *name) {
    add_text(name);
    SetLastError(MARK);
}

static void answer(HRESULT got) {
    DWORD error = GetLastError();
    add('=');
    add_number((DWORD)got);
    add_error(error);
}

typedef HRESULT(WINAPI *Pair)(const VARIANT *left, const VARIANT *right, VARIANT *to);

static HRESULT WINAPI add_call(const VARIANT *left, const VARIANT *right, VARIANT *to) {
    return VarAdd(left, right, to);
}

static HRESULT WINAPI sub_call(const VARIANT *left, const VARIANT *right, VARIANT *to) {
    return VarSub(left, right, to);
}

static HRESULT WINAPI mul_call(const VARIANT *left, const VARIANT *right, VARIANT *to) {
    return VarMul(left, right, to);
}

static HRESULT WINAPI div_call(const VARIANT *left, const VARIANT *right, VARIANT *to) {
    return VarDiv(left, right, to);
}

static HRESULT WINAPI idiv_call(const VARIANT *left, const VARIANT *right, VARIANT *to) {
    return VarIdiv(left, right, to);
}

static HRESULT WINAPI mod_call(const VARIANT *left, const VARIANT *right, VARIANT *to) {
    return VarMod(left, right, to);
}

static void paired(const char *name, Pair compute, VARIANT left, VARIANT right) {
    VARIANT to;
    blank(&to);
    begin(name);
    answer(compute(&left, &right, &to));
    dump(&to, 0);
    finish();
}

static void negate(const char *name, VARIANT value) {
    VARIANT to;
    blank(&to);
    begin(name);
    answer(VarNeg(&value, &to));
    dump(&to, 0);
    finish();
}

static void copy(const char *name, VARIANT from, int indirect) {
    VARIANT to;
    unsigned long long held;
    blank(&to);
    begin(name);
    answer(indirect ? VariantCopyInd(&to, &from) : VariantCopy(&to, &from));
    dump(&to, from.value);
    finish();
    held = (to.type & VT_BYREF) != 0 || to.type == VT_BSTR || to.type == VT_UNKNOWN || to.type == VT_DISPATCH ? to.value : 0;
    begin(name);
    add_text(".clear");
    answer(VariantClear(&to));
    dump(&to, held);
    finish();
}

static void change(const char *name, VARIANT from, unsigned short kind) {
    VARIANT to;
    blank(&to);
    begin(name);
    answer(VariantChangeType(&to, &from, 0, kind));
    dump(&to, from.value);
    finish();
    VariantClear(&to);
}

static void in_place(const char *name, VARIANT value, unsigned short kind) {
    unsigned long long before = value.value;
    begin(name);
    answer(VariantChangeTypeEx(&value, &value, 0x409, 0, kind));
    dump(&value, before);
    finish();
}

void entry(void) {
    WCHAR *twelve, *apple;
    long number = 77;
    Object object = {&table, 1};
    unsigned long long own = (unsigned long long)&object;
    VARIANT held, value;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64oautvar: start\r\n");
    twelve = SysAllocString((const WCHAR *)L"12");
    apple = SysAllocString((const WCHAR *)L"apple");

    fill(&value);
    begin("init");
    VariantInit(&value);
    answer(0);
    dump(&value, 0);
    finish();

    paired("add.int", add_call, make(VT_I4, 40), make(VT_I4, 2));
    paired("add.text", add_call, make(VT_BSTR, (unsigned long long)apple), make(VT_BSTR, (unsigned long long)twelve));
    paired("add.double", add_call, make(VT_R8, 0x3FF8000000000000ull), make(VT_I2, 1));
    paired("add.null", add_call, make(VT_NULL, 0), make(VT_I4, 2));
    paired("add.bad", add_call, make(VT_UNKNOWN, 0), make(VT_I4, 2));
    paired("sub.int", sub_call, make(VT_I4, 40), make(VT_I4, 2));
    paired("mul.short", mul_call, make(VT_I2, 300), make(VT_I2, 300));
    paired("div.int", div_call, make(VT_I4, 7), make(VT_I4, 2));
    paired("div.zero", div_call, make(VT_I4, 7), make(VT_I4, 0));
    paired("idiv.int", idiv_call, make(VT_I4, 7), make(VT_I4, 2));
    paired("mod.int", mod_call, make(VT_I4, 7), make(VT_I4, 2));
    negate("neg.int", make(VT_I4, 5));

    copy("copy.int", make(VT_I4, 5), 0);
    copy("copy.text", make(VT_BSTR, (unsigned long long)apple), 0);
    copy("copy.null.text", make(VT_BSTR, 0), 0);
    copy("copy.unknown", make(VT_UNKNOWN, own), 0);
    copy("copy.reference", make(VT_BYREF | VT_I4, (unsigned long long)&number), 0);
    add_text("refs=");
    add_number(object.references);
    finish();

    copy("ind.int", make(VT_BYREF | VT_I4, (unsigned long long)&number), 1);
    copy("ind.text", make(VT_BYREF | VT_BSTR, (unsigned long long)&apple), 1);
    held = make(VT_I4, 9);
    copy("ind.variant", make(VT_BYREF | VT_VARIANT, (unsigned long long)&held), 1);
    value = make(VT_UNKNOWN, own);
    copy("ind.unknown", make(VT_BYREF | VT_UNKNOWN, (unsigned long long)&value.value), 1);
    add_text("refs=");
    add_number(object.references);
    finish();

    change("change.text", make(VT_I4, 123), VT_BSTR);
    change("change.number", make(VT_BSTR, (unsigned long long)twelve), VT_I4);
    change("change.short", make(VT_R8, 0x3FF8000000000000ull), VT_I2);
    change("change.same", make(VT_BSTR, (unsigned long long)apple), VT_BSTR);
    change("change.reference", make(VT_BYREF | VT_I4, (unsigned long long)&number), VT_BYREF | VT_I4);
    change("change.read", make(VT_BYREF | VT_BSTR, (unsigned long long)&twelve), VT_I4);
    change("change.bad", make(VT_I4, 1), VT_UNKNOWN);
    change("change.object", make(VT_UNKNOWN, own), VT_UNKNOWN);
    change("change.query", make(VT_UNKNOWN, own), VT_DISPATCH);
    add_text("refs=");
    add_number(object.references);
    finish();
    in_place("place.text", make(VT_I4, 5), VT_BSTR);
    in_place("place.number", make(VT_BSTR, (unsigned long long)SysAllocString((const WCHAR *)L"34")), VT_I4);

    SysFreeString(apple);
    SysFreeString(twelve);
    put("x64oautvar: end\r\n");
    ExitProcess(42);
}
