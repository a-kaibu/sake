/*
 * oleaut32 の、放すものを持つ要素の SAFEARRAY (BSTR・IUnknown・IDispatch・VARIANT)。写す・置く・取る・作り直す・放す。
 *
 * 一行は `名前=答え !最後のエラー` と、間に呼ばれた AddRef・Release (`a+2`・`b-1`)。
 * - put.T.*・get.T.*: 要素を置く・取る。前にあった値を放す順と、NULL の値。
 * - data.T・all.T: SafeArrayDestroyData・SafeArrayDestroy。放した後のデータ (静的なデータ) を書く。
 * - less.T・more.T: SafeArrayRedim で減らす・増やす。
 * - copy.*: SafeArrayCopy・SafeArrayCopyData。印・要素の大きさ・錠・範囲と、写した要素。
 * - hidden.T: 記述の前の 16 バイト (IID か型) の写し。
 * - bad.*: 要素の途中に知らない種類の VARIANT のある配列。
 * - lent.*: 自分のものでない配列 (FADF_AUTO・FADF_STATIC・FADF_EMBEDDED)。
 * データの無い配列の SafeArrayCopy は、Windows が落ちるので測らない。
 */
#include "variant.h"

IMPORT HRESULT WINAPI SafeArrayCopy(SAFEARRAY *array, SAFEARRAY **copy);
IMPORT HRESULT WINAPI SafeArrayCopyData(SAFEARRAY *from, SAFEARRAY *to);

static Unknown first = {UNKNOWN, 'a', 1};
static Unknown second = {UNKNOWN, 'b', 1};
static Unknown third = {UNKNOWN, 'c', 1};
static const WCHAR TEXT[] = {'x', 0, 0x3042};

static void title(const char *kind, DWORD type) {
    add_text(kind);
    add('.');
    add_number(type);
}

static void counts(void) {
    first.count = second.count = third.count = 5;
    SetLastError(MARK);
}

/* BSTR の中身。 */
static void string(const WCHAR *text) {
    DWORD i;
    if (text == NULL) {
        add_text(" 0");
        return;
    }
    add_text(" b");
    add_number(((const DWORD *)text)[-1]);
    for (i = 0; i < ((const DWORD *)text)[-1] / 2; i++) {
        add('.');
        add_number(text[i]);
    }
}

/* 要素の列。 */
static void elements(const SAFEARRAY *array, DWORD type, DWORD count) {
    DWORD i;
    add_text(" [");
    for (i = 0; i < count; i++) {
        const DWORD *at = (const DWORD *)(array->data + i * array->element);
        if (type == VT_VARIANT) {
            add_variant((const VARIANT *)at, (DWORD)&first);
        } else if (type == VT_BSTR) {
            string((const WCHAR *)at[0]);
        } else {
            add(' ');
            add_text(at[0] == 0 ? "0" : at[0] == (DWORD)&first ? "a" : at[0] == (DWORD)&second ? "b" : at[0] == (DWORD)&third ? "c" : "other");
        }
    }
    add(']');
}

/* 要素 `index` に種類ごとの値を置く。`which` は 0 が NULL、1 から 3 が三つの値。 */
static HRESULT put_one(SAFEARRAY *array, DWORD type, long index, DWORD which) {
    static Unknown *const OBJECTS[4] = {NULL, &first, &second, &third};
    VARIANT value;
    HRESULT got;
    WCHAR *text = which == 0 ? NULL : SysAllocStringLen(TEXT, which);
    if (type == VT_BSTR) {
        SetLastError(MARK);
        got = SafeArrayPutElement(array, &index, text);
    } else if (type == VT_VARIANT) {
        DWORD kind = which == 2 ? VT_BSTR : which == 3 ? 3 : VT_UNKNOWN;
        set_variant(&value, kind, kind == VT_BSTR ? (DWORD)text : (DWORD)OBJECTS[which], 0x44444444u);
        if (kind == 3) {
            value.data[0] = 0x778899u;
        }
        SetLastError(MARK);
        got = SafeArrayPutElement(array, &index, &value);
    } else {
        SetLastError(MARK);
        got = SafeArrayPutElement(array, &index, OBJECTS[which]);
    }
    return got;
}

static SAFEARRAY *made(DWORD type, DWORD count) {
    BOUND bound = {count, 0};
    SAFEARRAY *array = SafeArrayCreate((VARTYPE)type, 1, &bound);
    long i;
    for (i = 0; i < (long)count; i++) {
        put_one(array, type, i, (DWORD)i % 3 + 1);
    }
    filled = 0;
    flush();
    filled = 0;
    return array;
}

static void lives(DWORD type) {
    SAFEARRAY *array;
    SAFEARRAY *copy = NULL;
    BOUND bound = {3, 0};
    DWORD room[4];
    long index;
    DWORD which;
    array = SafeArrayCreate((VARTYPE)type, 1, &bound);
    counts();
    for (which = 0; which < 4; which++) {
        title("put", type);
        add('.');
        add_number(which);
        add_answer(put_one(array, type, 1, which));
        elements(array, type, 3);
        finish();
    }
    for (index = 0; index < 4; index++) {
        title("get", type);
        add('.');
        add_number((DWORD)index);
        room[0] = room[1] = room[2] = room[3] = 0;
        if (type == VT_VARIANT) {
            set_variant((VARIANT *)room, 3, 1, 2);
        }
        counts();
        add_answer(SafeArrayGetElement(array, &index, room));
        if (type == VT_VARIANT) {
            add_variant((const VARIANT *)room, (DWORD)&first);
        } else if (type == VT_BSTR) {
            string((const WCHAR *)room[0]);
        } else {
            add_text(room[0] == 0 ? " 0" : " c");
        }
        finish();
    }
    /* 前からあるものを上書きする取り出しと、NULL の値。 */
    title("get.held", type);
    index = 1;
    room[0] = (DWORD)&second;
    if (type == VT_VARIANT) {
        set_variant((VARIANT *)room, VT_UNKNOWN, (DWORD)&second, 2);
    }
    counts();
    add_answer(SafeArrayGetElement(array, &index, room));
    finish();
    if (type == VT_VARIANT) {
        put_one(array, type, 1, 2);
        filled = 0;
        title("get.string", type);
        set_variant((VARIANT *)room, 3, 1, 2);
        counts();
        add_answer(SafeArrayGetElement(array, &index, room));
        add_variant((const VARIANT *)room, (DWORD)&first);
        finish();
    }
    title("put.null", type);
    counts();
    add_answer(put_one(array, type, 1, 0));
    elements(array, type, 3);
    finish();
    title("over", type);
    add_answer(put_one(array, type, 1, 1));
    finish();
    title("all", type);
    counts();
    add_answer(SafeArrayDestroy(array));
    finish();

    array = made(type, 4);
    title("less", type);
    bound.count = 2;
    counts();
    add_answer(SafeArrayRedim(array, &bound));
    elements(array, type, 2);
    finish();
    title("more", type);
    bound.count = 4;
    counts();
    add_answer(SafeArrayRedim(array, &bound));
    elements(array, type, 4);
    finish();
    title("copy", type);
    array->locks = 2;
    counts();
    add_answer(SafeArrayCopy(array, &copy));
    if (copy != NULL) {
        add(' ');
        add_number(copy->dims);
        add(' ');
        add_number(copy->features);
        add(' ');
        add_number(copy->element);
        add(' ');
        add_number(copy->locks);
        add(' ');
        add_number(copy->bounds[0].count);
        add(' ');
        add_number((DWORD)copy->bounds[0].low);
        elements(copy, type, 4);
    }
    finish();
    title("hidden", type);
    for (which = 0; which < 4; which++) {
        ((DWORD *)array)[(int)which - 4] = type == VT_DISPATCH || type == VT_UNKNOWN ? 0x1234u + which : ((DWORD *)array)[(int)which - 4];
    }
    {
        SAFEARRAY *twin = NULL;
        filled = 0;
        SafeArrayCopy(array, &twin);
        filled = 0;
        title("hidden", type);
        for (which = 0; which < 4; which++) {
            add(' ');
            add_number(((DWORD *)twin)[(int)which - 4]);
        }
        finish();
        SafeArrayDestroy(twin);
        filled = 0;
    }
    title("copydata", type);
    counts();
    add_answer(SafeArrayCopyData(array, copy));
    elements(copy, type, 4);
    finish();
    array->locks = 0;
    title("data", type);
    counts();
    add_answer(SafeArrayDestroyData(array));
    add_text(array->data == NULL ? " none" : " data");
    finish();
    SafeArrayDestroyDescriptor(array);
    title("static", type);
    copy->features |= 2;
    counts();
    add_answer(SafeArrayDestroyData(copy));
    elements(copy, type, 4);
    finish();
}

/* 数の配列の写し。 */
static void plain(void) {
    static const DWORD MARKS[] = {0, 1, 2, 4, 7, 0x10};
    BOUND bounds[2] = {{2, 5}, {3, -1}};
    SAFEARRAY *array;
    SAFEARRAY *copy;
    DWORD i;
    DWORD k;
    for (i = 0; i < sizeof MARKS / sizeof MARKS[0]; i++) {
        array = SafeArrayCreate(3, 2, bounds);
        for (k = 0; k < 24; k++) {
            array->data[k] = (unsigned char)(k + 1);
        }
        array->features |= (unsigned short)MARKS[i];
        copy = (SAFEARRAY *)1;
        title("copy.plain", MARKS[i]);
        SetLastError(MARK);
        add_answer(SafeArrayCopy(array, &copy));
        add(' ');
        add_number(copy->features);
        add(' ');
        add_number(copy->dims);
        for (k = 0; k < 2; k++) {
            add(' ');
            add_number(copy->bounds[k].count);
            add(':');
            add_number((DWORD)copy->bounds[k].low);
        }
        add(' ');
        for (k = 0; k < 24; k++) {
            add_number(copy->data[k]);
        }
        finish();
    }
    copy = (SAFEARRAY *)1;
    add_text("copy.null");
    SetLastError(MARK);
    add_answer(SafeArrayCopy(NULL, &copy));
    add_text(copy == NULL ? " 0" : " kept");
    finish();
    add_text("copy.nowhere");
    SetLastError(MARK);
    add_answer(SafeArrayCopy(array, NULL));
    finish();
    add_text("copydata.null");
    SetLastError(MARK);
    add_answer(SafeArrayCopyData(NULL, array));
    SetLastError(MARK);
    add_answer(SafeArrayCopyData(array, NULL));
    finish();
    copy = SafeArrayCreateVector(3, 0, 6);
    add_text("copydata.dims");
    SetLastError(MARK);
    add_answer(SafeArrayCopyData(array, copy));
    finish();
    SafeArrayDestroy(copy);
    bounds[0].count = 3;
    bounds[1].count = 2;
    copy = SafeArrayCreate(3, 2, bounds);
    add_text("copydata.shape");
    SetLastError(MARK);
    add_answer(SafeArrayCopyData(array, copy));
    finish();
    bounds[0].count = 2;
    bounds[1].count = 3;
    bounds[0].low = 100;
    /* 要素の大きさが違っても写す。あふれないように、写し先のデータを広い場所にする。 */
    for (i = 0; i < 2; i++) {
        static unsigned char room[64];
        for (k = 0; k < sizeof room; k++) {
            room[k] = 0;
        }
        copy = SafeArrayCreate(i == 0 ? 2 : 5, 2, bounds);
        copy->data = room;
        title("copydata.size", i);
        SetLastError(MARK);
        add_answer(SafeArrayCopyData(array, copy));
        add(' ');
        for (k = 0; k < sizeof room; k++) {
            add_number(room[k]);
        }
        finish();
    }
    copy = SafeArrayCreate(4, 2, bounds);
    add_text("copydata.type");
    SetLastError(MARK);
    add_answer(SafeArrayCopyData(array, copy));
    add(' ');
    add_number(copy->data[5]);
    add(' ');
    add_number((DWORD)copy->bounds[1].low);
    finish();
    SafeArrayAllocDescriptor(1, &array);
    array->element = 4;
    array->bounds[0].count = 0;
    copy = (SAFEARRAY *)1;
    add_text("copy.empty");
    SetLastError(MARK);
    add_answer(SafeArrayCopy(array, &copy));
    if (copy != NULL && copy != (SAFEARRAY *)1) {
        add_text(copy->data == NULL ? " none " : " data ");
        add_number(copy->features);
    }
    finish();
}

/* 知らない種類の VARIANT を持つ配列。 */
static void broken(void) {
    SAFEARRAY *array = made(VT_VARIANT, 3);
    SAFEARRAY *copy = (SAFEARRAY *)1;
    VARIANT *second_place = (VARIANT *)(array->data + 16);
    VariantClear(second_place);
    second_place->type = 0x55;
    second_place->data[0] = 7;
    add_text("bad.copy");
    counts();
    add_answer(SafeArrayCopy(array, &copy));
    add_text(copy == NULL ? " 0" : copy == (SAFEARRAY *)1 ? " kept" : " made");
    if (copy != NULL && copy != (SAFEARRAY *)1) {
        elements(copy, VT_VARIANT, 3);
    }
    finish();
    add_text("bad.put");
    {
        long index = 0;
        VARIANT value;
        set_variant(&value, 0x55, 7, 8);
        counts();
        add_answer(SafeArrayPutElement(array, &index, &value));
        elements(array, VT_VARIANT, 3);
    }
    finish();
    add_text("bad.get");
    {
        long index = 1;
        VARIANT value;
        set_variant(&value, VT_UNKNOWN, (DWORD)&second, 8);
        counts();
        add_answer(SafeArrayGetElement(array, &index, &value));
        add_variant(&value, (DWORD)&second);
    }
    finish();
    add_text("bad.data");
    {
        BOUND bound = {3, 0};
        SAFEARRAY *into = SafeArrayCreate(VT_VARIANT, 1, &bound);
        counts();
        add_answer(SafeArrayCopyData(array, into));
        elements(into, VT_VARIANT, 3);
    }
    finish();
    add_text("bad.all");
    counts();
    add_answer(SafeArrayDestroy(array));
    finish();
}

/* 自分のものでない配列 (FADF_AUTO・FADF_EMBEDDED) と、減らせない配列の要素。 */
static void lent(DWORD type) {
    static const DWORD MARKS[] = {1, 4, 5, 3};
    DWORD i;
    for (i = 0; i < sizeof MARKS / sizeof MARKS[0]; i++) {
        SAFEARRAY *array = made(type, 3);
        array->features |= (unsigned short)MARKS[i];
        title("lent.data", type);
        add('.');
        add_number(MARKS[i]);
        counts();
        add_answer(SafeArrayDestroyData(array));
        add_text(array->data == NULL ? " none" : " data");
        /* 放した BSTR の番地は書かない。 */
        if (type == VT_UNKNOWN || (MARKS[i] & 2) != 0) {
            elements(array, type, 3);
        }
        finish();
        array = made(type, 3);
        array->features |= (unsigned short)MARKS[i];
        title("lent.all", type);
        add('.');
        add_number(MARKS[i]);
        counts();
        add_answer(SafeArrayDestroy(array));
        finish();
    }
}

/* VARIANT の中の配列の写しと解放。 */
static void inside(void) {
    VARIANT value;
    VARIANT to;
    SAFEARRAY *array = made(VT_UNKNOWN, 3);
    set_variant(&value, VT_ARRAY | VT_UNKNOWN, (DWORD)array, 0x44444444u);
    set_variant(&to, 3, 1, 2);
    add_text("inside.copy");
    counts();
    add_answer(VariantCopy(&to, &value));
    add_variant(&to, (DWORD)array);
    finish();
    add_text("inside.clear");
    counts();
    add_answer(VariantClear(&to));
    finish();
    set_variant(&value, VT_ARRAY | 3, (DWORD)array, 0x44444444u);
    add_text("inside.other");
    counts();
    add_answer(VariantCopy(&to, &value));
    add_variant(&to, (DWORD)array);
    finish();
    add_text("inside.clear");
    counts();
    add_answer(VariantClear(&value));
    finish();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("saown: start\r\n");
    lives(VT_BSTR);
    lives(VT_DISPATCH);
    lives(VT_UNKNOWN);
    lives(VT_VARIANT);
    plain();
    broken();
    lent(VT_UNKNOWN);
    lent(VT_BSTR);
    lent(VT_VARIANT);
    inside();
    put("saown: end\r\n");
    ExitProcess(42);
}
