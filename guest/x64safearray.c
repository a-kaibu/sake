/*
 * x64 の oleaut32 の SAFEARRAY の関数。
 *
 * 記述は 24 バイトの頭 (pvData の前に 4 バイトの詰め物) と 8 バイトの範囲。番地は実行ごとに変わるので、番地そのものでなく
 * 記述からの位置と中身を書く。
 */
#include "row.h"

typedef unsigned short WCHAR;
typedef long HRESULT;

typedef struct {
    DWORD count;
    long low;
} BOUND;

typedef struct {
    unsigned short dims;
    unsigned short features;
    DWORD element;
    DWORD locks;
    DWORD pad;
    unsigned char *data;
    BOUND bounds[1];
} SAFEARRAY;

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
IMPORT HRESULT WINAPI VariantClear(VARIANT *value);
IMPORT SAFEARRAY *WINAPI SafeArrayCreate(unsigned short type, unsigned dims, BOUND *bounds);
IMPORT SAFEARRAY *WINAPI SafeArrayCreateEx(unsigned short type, unsigned dims, BOUND *bounds, const void *extra);
IMPORT SAFEARRAY *WINAPI SafeArrayCreateVector(unsigned short type, long low, DWORD count);
IMPORT HRESULT WINAPI SafeArrayAllocDescriptor(unsigned dims, SAFEARRAY **array);
IMPORT HRESULT WINAPI SafeArrayAllocDescriptorEx(unsigned short type, unsigned dims, SAFEARRAY **array);
IMPORT HRESULT WINAPI SafeArrayAllocData(SAFEARRAY *array);
IMPORT HRESULT WINAPI SafeArrayDestroy(SAFEARRAY *array);
IMPORT HRESULT WINAPI SafeArrayDestroyData(SAFEARRAY *array);
IMPORT HRESULT WINAPI SafeArrayDestroyDescriptor(SAFEARRAY *array);
IMPORT HRESULT WINAPI SafeArrayRedim(SAFEARRAY *array, BOUND *bound);
IMPORT HRESULT WINAPI SafeArrayCopy(SAFEARRAY *array, SAFEARRAY **to);
IMPORT HRESULT WINAPI SafeArrayCopyData(SAFEARRAY *array, SAFEARRAY *to);
IMPORT unsigned WINAPI SafeArrayGetDim(SAFEARRAY *array);
IMPORT unsigned WINAPI SafeArrayGetElemsize(SAFEARRAY *array);
IMPORT HRESULT WINAPI SafeArrayGetLBound(SAFEARRAY *array, unsigned dim, long *bound);
IMPORT HRESULT WINAPI SafeArrayGetUBound(SAFEARRAY *array, unsigned dim, long *bound);
IMPORT HRESULT WINAPI SafeArrayGetVartype(SAFEARRAY *array, unsigned short *type);
IMPORT HRESULT WINAPI SafeArrayLock(SAFEARRAY *array);
IMPORT HRESULT WINAPI SafeArrayUnlock(SAFEARRAY *array);
IMPORT HRESULT WINAPI SafeArrayAccessData(SAFEARRAY *array, void **data);
IMPORT HRESULT WINAPI SafeArrayUnaccessData(SAFEARRAY *array);
IMPORT HRESULT WINAPI SafeArrayPtrOfIndex(SAFEARRAY *array, const long *indices, void **place);
IMPORT HRESULT WINAPI SafeArrayPutElement(SAFEARRAY *array, const long *indices, const void *value);
IMPORT HRESULT WINAPI SafeArrayGetElement(SAFEARRAY *array, const long *indices, void *value);

static HRESULT WINAPI query(Object *self, const void *id, void **out) {
    (void)id;
    self->references++;
    *out = self;
    return 0;
}

static DWORD WINAPI add_ref(Object *self) {
    add_text(" +");
    return ++self->references;
}

static DWORD WINAPI release(Object *self) {
    add_text(" -");
    return --self->references;
}

static const Table table = {query, add_ref, release};

static void answer(HRESULT got) {
    DWORD error = GetLastError();
    add('=');
    add_number((DWORD)got);
    add_error(error);
}

static void begin(const char *name) {
    add_text(name);
    SetLastError(MARK);
}

static void number(DWORD value) {
    add(' ');
    add_number(value);
}

/* 記述の欄と、直前の 16 バイト、記述からのデータの位置 (同じブロックのときだけ書く)。 */
static void describe(const SAFEARRAY *array) {
    const DWORD *hidden;
    DWORD i;
    if (array == NULL) {
        add_text(" null");
        return;
    }
    hidden = (const DWORD *)array - 4;
    for (i = 0; i < 4; i++) {
        number(hidden[i]);
    }
    add_text(" d");
    number(array->dims);
    number(array->features);
    number(array->element);
    number(array->locks);
    number(array->pad);
    if ((array->features & 0x2000) != 0) {
        add_text(" at");
        number((DWORD)(array->data - (const unsigned char *)array));
    }
    for (i = 0; i < array->dims && i < 3; i++) {
        add_text(" b");
        number(array->bounds[i].count);
        number((DWORD)array->bounds[i].low);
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

static void shapes(void) {
    static const unsigned short TYPES[] = {2, 3, 4, 5, 6, 7, 8, 9, 0xA, 0xB, 0xC, 0xD, 0xE, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x25, 0x26};
    BOUND bound = {3, -1};
    DWORD i;
    for (i = 0; i < sizeof(TYPES) / sizeof(TYPES[0]); i++) {
        SAFEARRAY *array = SafeArrayCreate(TYPES[i], 1, &bound);
        add_text("type");
        number(TYPES[i]);
        describe(array);
        finish();
        SafeArrayDestroy(array);
    }
}

static void makers(void) {
    BOUND two[2] = {{2, 0}, {3, 1}};
    static const unsigned char IID[16] = {1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16};
    SAFEARRAY *array = NULL;
    unsigned short type = 0;
    long bound = 0;
    long indices[2] = {1, 2};
    void *place = NULL;
    begin("create2");
    array = SafeArrayCreate(3, 2, two);
    answer(0);
    describe(array);
    begin(" dim");
    number(SafeArrayGetDim(array));
    number(SafeArrayGetElemsize(array));
    finish();
    begin("lbound");
    answer(SafeArrayGetLBound(array, 2, &bound));
    number((DWORD)bound);
    answer(SafeArrayGetUBound(array, 1, &bound));
    number((DWORD)bound);
    answer(SafeArrayGetVartype(array, &type));
    number(type);
    finish();
    begin("index");
    answer(SafeArrayPtrOfIndex(array, indices, &place));
    number((DWORD)((unsigned char *)place - array->data));
    finish();
    begin("lock");
    answer(SafeArrayLock(array));
    answer(SafeArrayAccessData(array, &place));
    number(place == array->data);
    number(array->locks);
    answer(SafeArrayDestroy(array));
    answer(SafeArrayUnaccessData(array));
    answer(SafeArrayUnlock(array));
    answer(SafeArrayUnlock(array));
    finish();
    begin("destroydata");
    answer(SafeArrayDestroyData(array));
    number(array->data == NULL);
    describe(array);
    begin(" allocdata");
    answer(SafeArrayAllocData(array));
    number(array->data != NULL);
    describe(array);
    answer(SafeArrayDestroy(array));
    finish();

    begin("vector");
    array = SafeArrayCreateVector(8, 2, 3);
    answer(0);
    describe(array);
    answer(SafeArrayDestroy(array));
    finish();

    begin("createex");
    array = SafeArrayCreateEx(9, 2, two, IID);
    answer(0);
    describe(array);
    answer(SafeArrayDestroy(array));
    finish();

    array = NULL;
    begin("descriptor");
    answer(SafeArrayAllocDescriptor(2, &array));
    describe(array);
    answer(SafeArrayDestroyDescriptor(array));
    finish();
    array = NULL;
    begin("descriptorex");
    answer(SafeArrayAllocDescriptorEx(0xC, 1, &array));
    describe(array);
    array->element = 24;
    array->bounds[0].count = 2;
    answer(SafeArrayAllocData(array));
    describe(array);
    answer(SafeArrayDestroy(array));
    finish();
}

static void strings(void) {
    BOUND bound = {3, 0};
    SAFEARRAY *array = SafeArrayCreate(8, 1, &bound);
    SAFEARRAY *copy = NULL;
    WCHAR *apple = SysAllocString((const WCHAR *)L"apple");
    WCHAR *got = NULL;
    long at = 1;
    void *place = NULL;
    begin("bstr.put");
    answer(SafeArrayPutElement(array, &at, apple));
    answer(SafeArrayPtrOfIndex(array, &at, &place));
    number((DWORD)((unsigned char *)place - array->data));
    text(*(WCHAR **)place);
    number(*(WCHAR **)place == apple);
    answer(SafeArrayGetElement(array, &at, &got));
    text(got);
    finish();
    at = 0;
    got = NULL;
    begin("bstr.empty");
    answer(SafeArrayGetElement(array, &at, &got));
    text(got);
    SysFreeString(got);
    begin(" copy");
    answer(SafeArrayCopy(array, &copy));
    describe(copy);
    finish();
    at = 1;
    begin("bstr.copied");
    answer(SafeArrayGetElement(copy, &at, &got));
    text(got);
    SysFreeString(got);
    begin(" data");
    answer(SafeArrayCopyData(array, copy));
    finish();
    bound.count = 1;
    begin("bstr.shrink");
    answer(SafeArrayRedim(array, &bound));
    describe(array);
    bound.count = 4;
    answer(SafeArrayRedim(array, &bound));
    describe(array);
    finish();
    begin("bstr.destroy");
    answer(SafeArrayDestroy(array));
    answer(SafeArrayDestroy(copy));
    finish();
    SysFreeString(apple);
}

static void objects(void) {
    Object object = {&table, 1};
    BOUND bound = {2, 0};
    SAFEARRAY *array = SafeArrayCreate(0xD, 1, &bound);
    SAFEARRAY *copy = NULL;
    Object *got = NULL;
    long at = 1;
    begin("unknown.put");
    answer(SafeArrayPutElement(array, &at, &object));
    answer(SafeArrayGetElement(array, &at, &got));
    number(got == &object);
    number(object.references);
    finish();
    begin("unknown.copy");
    answer(SafeArrayCopy(array, &copy));
    number(object.references);
    finish();
    begin("unknown.destroy");
    answer(SafeArrayDestroy(copy));
    answer(SafeArrayDestroy(array));
    number(object.references);
    finish();
}

static void variants(void) {
    BOUND bound = {2, 0};
    SAFEARRAY *array = SafeArrayCreate(0xC, 1, &bound);
    SAFEARRAY *copy = NULL;
    VARIANT value = {8, {0x1111, 0x2222, 0x3333}, 0, 0x7766554433221100ull};
    VARIANT got;
    long at = 1;
    DWORD i;
    value.value = (unsigned long long)SysAllocString((const WCHAR *)L"inside");
    begin("variant.put");
    answer(SafeArrayPutElement(array, &at, &value));
    for (i = 0; i < sizeof(got); i++) {
        ((unsigned char *)&got)[i] = 0xDD;
    }
    got.type = 0;
    answer(SafeArrayGetElement(array, &at, &got));
    number(got.type);
    number(got.spare[0]);
    text((const WCHAR *)got.value);
    number(got.value == value.value);
    number((DWORD)got.info);
    number((DWORD)(got.info >> 32));
    finish();
    begin("variant.copy");
    answer(SafeArrayCopy(array, &copy));
    describe(copy);
    finish();
    begin("variant.clear");
    answer(VariantClear(&got));
    answer(VariantClear(&value));
    finish();
    begin("variant.destroy");
    answer(SafeArrayDestroy(array));
    answer(SafeArrayDestroy(copy));
    finish();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64safearray: start\r\n");
    shapes();
    makers();
    strings();
    objects();
    variants();
    put("x64safearray: end\r\n");
    ExitProcess(42);
}
