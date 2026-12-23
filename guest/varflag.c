/*
 * oleaut32 の VariantChangeType・VariantChangeTypeEx の、旗・ロケール・行き先・元の形。書き方は guest/varchange.h。
 *
 * - flag.F: 旗 F で、BOOL・数・日時・文字列・オブジェクトを変える。
 * - place.*: 自分へ、持つもののある行き先へ、失敗したときの行き先。
 * - ref.T: VT_BYREF の元。
 * - locale.L: ロケール L での答え。
 * - null.*・error.*・empty.*・number.*・bad.*: NULL の BSTR、エラー、空、数、種類でない行き先。
 * - object.*: オブジェクトの元 (IDispatch の呼び方は a? の後の IID) と、オブジェクトへの変換。
 */
#include "varchange.h"
#include "safearraydef.h"

/* 行き先の種類と、種類の使う中身。予約の語と使わない中身は決まっていない。 */
static void target_of(const VARIANT *value, HRESULT got, DWORD other) {
    VARIANT shown = *value;
    if (got == 0) {
        shown.spare[0] = shown.spare[1] = shown.spare[2] = 0;
        if (value->type != 5) {
            shown.data[1] = 0;
        }
        if (value->type == 0 || value->type == 1) {
            shown.data[0] = 0;
        }
    }
    add_variant(&shown, other);
}

static Unknown object = {UNKNOWN, 'a', 1};
/* QueryInterface に応じて別のオブジェクトを渡すもの。 */
static Unknown given = {UNKNOWN, 'g', 1};

static HRESULT WINAPI give(Unknown *self, const DWORD *iid, void **out) {
    add(' ');
    add(self->name);
    add('!');
    add_number(iid[0]);
    *out = &given;
    return 0;
}

static const void *const GIVER[3] = {(const void *)give, (const void *)unknown_keep, (const void *)unknown_release};
static Unknown giver = {GIVER, 'v', 1};

static const WCHAR NUMBER[] = {'1', '2', '.', '5'};
static DWORD lent_object;
static const WCHAR WORD[] = {'T', 'r', 'u', 'e'};

static DWORD string(const WCHAR *text, DWORD count) {
    return (DWORD)SysAllocStringLen(text, count);
}

static void flags(DWORD flag) {
    VARIANT value;
    add_text("flag.");
    add_number(flag);
    set_variant(&value, 11, 0xFFFF, 0);
    changed(&value, (unsigned short)flag, 8);
    changed(&value, (unsigned short)flag, 3);
    set_variant(&value, 11, 0, 0);
    changed(&value, (unsigned short)flag, 8);
    set_variant(&value, 3, 12, 0);
    changed(&value, (unsigned short)flag, 8);
    changed(&value, (unsigned short)flag, 11);
    set_variant(&value, 7, 0x80000000u, 0x40E62008u);
    changed(&value, (unsigned short)flag, 8);
    set_variant(&value, 7, 0, 0x3FE00000u);
    changed(&value, (unsigned short)flag, 8);
    set_variant(&value, VT_BSTR, string(NUMBER, 4), 0);
    changed(&value, (unsigned short)flag, 3);
    changed(&value, (unsigned short)flag, 7);
    VariantClear(&value);
    set_variant(&value, VT_BSTR, string(WORD, 4), 0);
    changed(&value, (unsigned short)flag, 11);
    VariantClear(&value);
    finish();
}

static void place(const char *label, DWORD from_type, DWORD from, DWORD to_type, DWORD to, DWORD type) {
    VARIANT source;
    VARIANT target;
    HRESULT got;
    set_variant(&source, from_type, from, 0);
    set_variant(&target, to_type, to, 0x66666666u);
    object.count = 3;
    add_text(label);
    SetLastError(MARK);
    got = VariantChangeType(&target, &source, 0, (VARTYPE)type);
    add_answer(got);
    target_of(&target, got, to);
    add_variant(&source, from);
    finish();
}

static void self(const char *label, DWORD from_type, DWORD from, DWORD type) {
    VARIANT value;
    HRESULT got;
    set_variant(&value, from_type, from, 0x44444444u);
    object.count = 3;
    add_text(label);
    SetLastError(MARK);
    got = VariantChangeType(&value, &value, 0, (VARTYPE)type);
    add_answer(got);
    target_of(&value, got, from);
    finish();
}

static void reference(DWORD type, DWORD low, DWORD high) {
    VARIANT value;
    DWORD room[2];
    room[0] = low;
    room[1] = high;
    set_variant(&value, type | VT_BYREF, (DWORD)room, 0);
    add_text("ref.");
    add_number(type);
    changed(&value, 0, type);
    changed(&value, 0, 3);
    changed(&value, 0, 5);
    changed(&value, 0, 8);
    changed(&value, 0, 0);
    changed(&value, 0, 1);
    changed(&value, 0, 9);
    finish();
}

static void locale(DWORD which) {
    static const DWORD KINDS[] = {5, 6, 7, 11};
    VARIANT value;
    VARIANT to;
    DWORD i;
    HRESULT got;
    add_text("locale.");
    add_number(which);
    for (i = 0; i < sizeof KINDS / sizeof KINDS[0]; i++) {
        set_variant(&value, KINDS[i], KINDS[i] == 11 ? 0xFFFF : 0x80000000u, KINDS[i] == 6 ? 5 : KINDS[i] == 7 ? 0x40E62008u : 0x40040000u);
        VariantInit(&to);
        SetLastError(MARK);
        got = VariantChangeTypeEx(&to, &value, which, 2, 8);
        add(' ');
        add_changed(got, &to, GetLastError());
    }
    set_variant(&value, VT_BSTR, string(NUMBER, 4), 0);
    VariantInit(&to);
    SetLastError(MARK);
    got = VariantChangeTypeEx(&to, &value, which, 0, 5);
    add(' ');
    add_changed(got, &to, GetLastError());
    VariantClear(&value);
    finish();
}

/* 値の種類と、配列なら要素の三つのバイト、文字列なら始めの語。 */
static void array_to(const char *label, const VARIANT *from, DWORD type) {
    VARIANT to;
    HRESULT got;
    VariantInit(&to);
    add_text(label);
    add_number(type);
    SetLastError(MARK);
    got = VariantChangeType(&to, from, 0, (VARTYPE)type);
    add_answer(got);
    add(' ');
    add_number(to.type);
    if ((to.type & VT_ARRAY) != 0) {
        const SAFEARRAY *array = (const SAFEARRAY *)to.data[0];
        if (array == 0) {
            add_text(" null");
        } else {
            const unsigned char *bytes = array->data;
            DWORD size = array->bounds[0].count * array->element;
            DWORD i;
            add_text(" dims ");
            add_number(array->dims);
            add(' ');
            add_number(array->features);
            add(' ');
            add_number(array->element);
            add(' ');
            add_number(array->bounds[0].count);
            add(' ');
            add_number((DWORD)array->bounds[0].low);
            for (i = 0; i < size; i++) {
                add('.');
                add_number(bytes[i]);
            }
            add(array == (const SAFEARRAY *)from->data[0] ? 's' : 'n');
        }
    } else if (to.type == VT_BSTR) {
        const unsigned char *bytes = (const unsigned char *)to.data[0];
        DWORD i;
        add(' ');
        add_number(((const DWORD *)bytes)[-1]);
        for (i = 0; i < ((const DWORD *)bytes)[-1]; i++) {
            add('.');
            add_number(bytes[i]);
        }
    }
    finish();
    VariantClear(&to);
}

/* 配列の元と、配列への変換。 */
static void arrays(void) {
    static const DWORD LENT[] = {3, 5, VT_BSTR, VT_VARIANT, 14, VT_UNKNOWN, 0x2011};
    static const unsigned char BYTES[] = {0x31, 0, 0x32, 0, 0x33};
    static const DWORD TYPES[] = {0, 1, 3, 8, 11, 12, 0x2002, 0x2011, 0x2010, 0x200C, 0x4011, 0x6011};
    VARIANT value;
    VARIANT lent;
    DWORD k;
    DWORD i;
    for (k = 0; k < 3; k++) {
        static const char *const LABELS[] = {"array.bytes.", "array.words.", "array.string."};
        static const DWORD FROM[] = {VT_ARRAY | 17, VT_ARRAY | 2, VT_BSTR};
        DWORD held = 0;
        if (k < 2) {
            SAFEARRAY *array = SafeArrayCreateVector(k == 0 ? 17 : 2, 3, k == 0 ? 5 : 2);
            unsigned char *bytes = array->data;
            for (i = 0; i < 5 - k; i++) {
                bytes[i] = BYTES[i];
            }
            held = (DWORD)array;
        } else if (k == 2) {
            held = string(NUMBER, 4);
        }
        set_variant(&value, FROM[k], held, 0);
        for (i = 0; i < sizeof TYPES / sizeof TYPES[0]; i++) {
            array_to(LABELS[k], &value, TYPES[i]);
        }
        set_variant(&lent, FROM[k] | VT_BYREF, (DWORD)&held, 0);
        add_text("lent.");
        array_to(LABELS[k], &lent, FROM[k]);
        add_text("lent.");
        array_to(LABELS[k], &lent, 8);
        VariantClear(&value);
    }
    set_variant(&value, VT_VARIANT, 7, 0);
    add_text("kinds.c");
    changed(&value, 0, 3);
    changed(&value, 0, 8);
    changed(&value, 0, VT_VARIANT);
    finish();
    set_variant(&value, VT_RECORD, 0, 0);
    add_text("kinds.24");
    changed(&value, 0, 3);
    changed(&value, 0, 8);
    changed(&value, 0, 0);
    finish();
    set_variant(&value, VT_BYREF | 3, 0, 0);
    add_text("kinds.4003.null");
    changed(&value, 0, 0);
    changed(&value, 0, 1);
    changed(&value, 0, VT_UNKNOWN);
    changed(&value, 0, 0x55);
    finish();
    for (k = 0; k < sizeof LENT / sizeof LENT[0]; k++) {
        set_variant(&value, VT_BYREF | LENT[k], 0, 0);
        add_text("lent.null.");
        add_number(LENT[k]);
        changed(&value, 0, 3);
        finish();
        add_text("lent.null.text.");
        add_number(LENT[k]);
        changed(&value, 0, 8);
        finish();
    }
}

void entry(void) {
    static const DWORD FLAGS[] = {0, 1, 2, 4, 0x10, 0x20, 0x40, 0x12, 0x77};
    static const DWORD LOCALES[] = {0, 0x400, 0x800, 0x409, 0x411};
    VARIANT inner;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("varflag: start\r\n");
    for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
        flags(FLAGS[i]);
    }
    self("place.self", 3, 7, 5);
    self("place.self.string", VT_BSTR, string(NUMBER, 4), 5);
    self("place.self.string.same", VT_BSTR, string(NUMBER, 4), 8);
    self("place.self.fails", VT_BSTR, string(WORD, 4), 5);
    self("place.self.to.string", 3, 7, 8);
    self("place.self.unknown", VT_UNKNOWN, (DWORD)&object, 3);
    self("place.self.unknown.same", VT_UNKNOWN, (DWORD)&object, VT_UNKNOWN);
    self("place.self.dispatch", VT_UNKNOWN, (DWORD)&object, VT_DISPATCH);
    self("place.self.bad", 0x55, 7, 3);
    place("place.over.string", 3, 7, VT_BSTR, string(WORD, 4), 5);
    place("place.over.object", 3, 7, VT_UNKNOWN, (DWORD)&object, 8);
    place("place.over.bad", 3, 7, 0x55, 9, 5);
    place("place.over.fails", 3, 70000, VT_UNKNOWN, (DWORD)&object, 2);
    place("place.over.fails.string", VT_BSTR, string(WORD, 4), VT_BSTR, string(NUMBER, 4), 5);
    place("place.over.badtype", 3, 7, VT_UNKNOWN, (DWORD)&object, 0x55);
    place("place.same", 3, 7, 5, 6, 3);
    place("place.same.string", VT_BSTR, string(WORD, 4), 5, 6, 8);
    reference(2, 0xCCCC8000u, 0);
    reference(3, 0x80000000u, 0);
    reference(4, 0x40200000u, 0);
    reference(5, 0, 0x40040000u);
    reference(6, 25000, 0);
    reference(7, 0, 0x3FF80000u);
    reference(8, string(NUMBER, 4), 0);
    reference(11, 0xCCCCFFFFu, 0);
    reference(16, 0xCCCCCC80u, 0);
    reference(17, 0xCCCCCC80u, 0);
    reference(18, 0xCCCC8000u, 0);
    reference(19, 0x80000000u, 0);
    reference(20, 5, 1);
    reference(21, 5, 0x80000000u);
    reference(22, 0x80000000u, 0);
    reference(23, 0x80000000u, 0);
    set_variant(&inner, 4, 0x40200000u, 0);
    {
        VARIANT value;
        set_variant(&value, VT_VARIANT | VT_BYREF, (DWORD)&inner, 0);
        add_text("ref.c");
        changed(&value, 0, 3);
        changed(&value, 0, 8);
        changed(&value, 0, 4);
        changed(&value, 0, VT_VARIANT);
        finish();
    }
    for (i = 0; i < sizeof LOCALES / sizeof LOCALES[0]; i++) {
        locale(LOCALES[i]);
    }
    place("object.number", VT_UNKNOWN, (DWORD)&object, 0, 0, 3);
    place("object.string", VT_UNKNOWN, (DWORD)&object, 0, 0, 8);
    place("object.bool", VT_UNKNOWN, (DWORD)&object, 0, 0, 11);
    place("object.dispatch", VT_UNKNOWN, (DWORD)&object, 0, 0, VT_DISPATCH);
    place("object.same", VT_UNKNOWN, (DWORD)&object, 0, 0, VT_UNKNOWN);
    place("object.dispatch.unknown", VT_DISPATCH, (DWORD)&object, 0, 0, VT_UNKNOWN);
    place("object.give", VT_UNKNOWN, (DWORD)&giver, 0, 0, VT_DISPATCH);
    place("object.give.unknown", VT_DISPATCH, (DWORD)&giver, 0, 0, VT_UNKNOWN);
    place("object.give.over", VT_UNKNOWN, (DWORD)&giver, VT_UNKNOWN, (DWORD)&object, VT_DISPATCH);
    self("object.give.self", VT_UNKNOWN, (DWORD)&giver, VT_DISPATCH);
    place("object.to.a", VT_UNKNOWN, (DWORD)&object, 0, 0, 10);
    place("object.to.c", VT_UNKNOWN, (DWORD)&object, 0, 0, 12);
    lent_object = (DWORD)&object;
    place("object.lent", VT_UNKNOWN | VT_BYREF, (DWORD)&lent_object, 0, 0, VT_UNKNOWN);
    place("object.lent.dispatch", VT_UNKNOWN | VT_BYREF, (DWORD)&lent_object, 0, 0, VT_DISPATCH);
    place("object.dispatch.0", VT_DISPATCH, (DWORD)&object, 0, 0, 0);
    place("object.dispatch.1", VT_DISPATCH, 0, 0, 0, 1);
    place("error.0", 10, 5, 0, 0, 0);
    place("error.1", 10, 5, 0, 0, 1);
    place("bad.over.fails", VT_BSTR, string(WORD, 4), 0x55, 9, 5);
    place("null.string.number", VT_BSTR, 0, 0, 0, 3);
    place("null.string.date", VT_BSTR, 0, 0, 0, 7);
    place("null.string.bool", VT_BSTR, 0, 0, 0, 11);
    place("null.string.same", VT_BSTR, 0, 0, 0, 8);
    place("null.string.bytes", VT_BSTR, 0, 0, 0, 0x2011);
    place("empty.bytes", 0, 0, 0, 0, 0x2011);
    place("number.bytes", 3, 7, 0, 0, 0x2011);
    place("lent.array.3.same", 0x6003, (DWORD)&object, 0, 0, 0x6003);
    place("lent.array.11.same", 0x6011, (DWORD)&object, 0, 0, 0x6011);
    place("lent.array.8.same", 0x6008, (DWORD)&object, 0, 0, 0x6008);
    place("lent.array.other", 0x6003, (DWORD)&object, 0, 0, 0x6011);
    place("lent.array.null.same", 0x6003, 0, 0, 0, 0x6003);
    place("lent.array.over", 0x6003, (DWORD)&object, VT_UNKNOWN, (DWORD)&object, 0x6003);
    place("lent.object.same", 0x400D, (DWORD)&object, 0, 0, 0x400D);
    place("lent.variant.same", 0x400C, (DWORD)&object, 0, 0, 0x400C);
    place("object.null", VT_UNKNOWN, 0, 0, 0, 3);
    place("object.null.dispatch", VT_UNKNOWN, 0, 0, 0, VT_DISPATCH);
    place("object.null.other", VT_DISPATCH, 0, 0, 0, 3);
    place("object.empty", 0, 0, 0, 0, VT_UNKNOWN);
    place("object.empty.dispatch", 0, 0, 0, 0, VT_DISPATCH);
    place("object.from.number", 3, 7, 0, 0, VT_UNKNOWN);
    arrays();
    put("varflag: end\r\n");
    ExitProcess(42);
}
