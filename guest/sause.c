/*
 * oleaut32 の SAFEARRAY の、錠・範囲・要素・作り直し・旗ごとの放し方を問うゲスト。配列の書き方は guest/safearray.h。
 *
 * - g.*: SafeArrayGetDim・GetElemsize・GetLBound・GetUBound。l.*: SafeArrayLock・Unlock・AccessData・UnaccessData と、錠の数の端。
 *   u.<数>.<下限>: 範囲を書き換えた一次元の配列の同じ問い。
 * - i.<型>: 2 と 3 個の次元の添字ごとの SafeArrayPtrOfIndex の位置と、SafeArrayPutElement・GetElement。
 *   値が NULL の SafeArrayPutElement は access violation で落ちるので問わない。
 * - t.<番号>: 旗と要素の大きさを書き換えた記述の SafeArrayGetVartype。
 * - f.<旗>: 旗ごとの SafeArrayDestroyData・DestroyDescriptor・Destroy・Redim。
 *   IRecordInfo の旗 (0x20) は、在るはずの IRecordInfo を呼んで落ちるので問わない。
 * - r.<番号>: SafeArrayRedim の新しい範囲と、保たれた中身。
 * - k.*: 錠のかかった配列。
 */
#include "safearray.h"

static void clear(void) {
    SetLastError(MARK);
}

static void bounds_of(SAFEARRAY *array, UINT dim) {
    long low = 0x5555, high = 0x6666;
    name("g.", dim);
    clear();
    result(SafeArrayGetLBound(array, dim, &low));
    add_number((DWORD)low);
    add_text(" ");
    clear();
    result(SafeArrayGetUBound(array, dim, &high));
    add_number((DWORD)high);
    finish();
}

static void getters(void) {
    static const DWORD COUNTS[] = {0, 1, 2, 3, 0x7FFFFFFF, 0x80000000, 0x80000001, 0xFFFFFFFF};
    static const DWORD LOWS[] = {0, 1, 0x7FFFFFFD, 0x7FFFFFFF, 0x80000000, 0x80000001, 0xFFFFFFFF};
    BOUND bounds[3] = {{2, -1}, {0, 7}, {4, 100}};
    SAFEARRAY *array = SafeArrayCreate(3, 3, bounds);
    BOUND odd = {3, 0x7FFFFFFF};
    long got = 0x5555;
    UINT i;
    add_text("g.dim=");
    clear();
    add_number(SafeArrayGetDim(array));
    add_error(GetLastError());
    add_text(" ");
    add_number(SafeArrayGetElemsize(array));
    add_error(GetLastError());
    add_text(" ");
    add_number(SafeArrayGetDim(NULL));
    add_error(GetLastError());
    add_text(" ");
    add_number(SafeArrayGetElemsize(NULL));
    add_error(GetLastError());
    finish();
    for (i = 0; i < 5; i++) {
        bounds_of(array, i);
    }
    bounds_of(array, 0xFFFFFFFF);
    bounds_of(array, 0x10001);
    add_text("g.null=");
    result(SafeArrayGetLBound(NULL, 1, &got));
    result(SafeArrayGetUBound(NULL, 1, &got));
    result(SafeArrayGetLBound(array, 1, NULL));
    result(SafeArrayGetUBound(array, 1, NULL));
    result(SafeArrayGetLBound(array, 9, NULL));
    add_number((DWORD)got);
    finish();
    SafeArrayDestroy(array);
    array = SafeArrayCreate(3, 1, &odd);
    for (i = 0; i < sizeof COUNTS / sizeof COUNTS[0]; i++) {
        UINT j;
        for (j = 0; j < sizeof LOWS / sizeof LOWS[0]; j++) {
            array->bounds[0].count = COUNTS[i];
            array->bounds[0].low = (long)LOWS[j];
            add_text("u.");
            add_number(COUNTS[i]);
            add_text(".");
            add_number(LOWS[j]);
            add_text(" ");
            bounds_of(array, 1);
        }
    }
    SafeArrayDestroy(array);
}

static void locks(void) {
    static const DWORD STARTS[] = {0, 1, 0xFFFE, 0xFFFF, 0x10000, 0x7FFFFFFF, 0xFFFFFFFF};
    BOUND bound = {3, 5};
    SAFEARRAY *array = SafeArrayCreate(3, 1, &bound);
    DWORD i;
    for (i = 0; i < sizeof STARTS / sizeof STARTS[0]; i++) {
        void *data = &bound;
        name("l.", STARTS[i]);
        array->locks = STARTS[i];
        clear();
        result(SafeArrayLock(array));
        add_number(array->locks);
        add_text(" ");
        array->locks = STARTS[i];
        clear();
        result(SafeArrayUnlock(array));
        add_number(array->locks);
        add_text(" ");
        array->locks = STARTS[i];
        clear();
        result(SafeArrayAccessData(array, &data));
        add_number(array->locks);
        add_text(data == array->data ? " data " : data == NULL ? " null " : data == &bound ? " kept " : " other ");
        array->locks = STARTS[i];
        clear();
        result(SafeArrayUnaccessData(array));
        add_number(array->locks);
        finish();
    }
    array->locks = 0;
    add_text("l.null=");
    clear();
    result(SafeArrayLock(NULL));
    result(SafeArrayUnlock(NULL));
    result(SafeArrayUnaccessData(NULL));
    {
        void *data = &bound;
        result(SafeArrayAccessData(NULL, &data));
        add_text(data == NULL ? "null " : data == &bound ? "kept " : "other ");
        result(SafeArrayAccessData(array, NULL));
        add_number(array->locks);
    }
    finish();
    array->locks = 0;
    SafeArrayDestroy(array);
}

static void elements(VARTYPE type) {
    BOUND bounds[2] = {{2, -1}, {3, 10}};
    SAFEARRAY *array = SafeArrayCreate(type, 2, bounds);
    long at[2];
    DWORD number = 0;
    DWORD i;
    for (at[0] = -2; at[0] < 2; at[0]++) {
        for (at[1] = 9; at[1] < 14; at[1]++) {
            unsigned char value[24], back[24];
            void *place = &bounds;
            for (i = 0; i < 24; i++) {
                value[i] = (unsigned char)(number * 16u + i + 1u);
                back[i] = 0x23;
            }
            number++;
            name("i.", type);
            add_number((DWORD)at[0]);
            add_text(",");
            add_number((DWORD)at[1]);
            add_text(" ");
            clear();
            result(SafeArrayPtrOfIndex(array, at, &place));
            if (place == &bounds) {
                add_text("kept ");
            } else if (place == NULL) {
                add_text("null ");
            } else {
                add_number((DWORD)((unsigned char *)place - array->data));
                add_text(" ");
            }
            clear();
            result(SafeArrayPutElement(array, at, value));
            clear();
            result(SafeArrayGetElement(array, at, back));
            for (i = 0; i < 24 && back[i] != 0x23; i++) {
                add_hex(back[i], 2);
            }
            add_text(" ");
            add_number(array->locks);
            finish();
        }
    }
    name("i.all.", type);
    for (i = 0; i < 6 * array->element; i++) {
        add_hex(array->data[i], 2);
    }
    finish();
    at[0] = -1;
    at[1] = 10;
    name("i.null.", type);
    clear();
    result(SafeArrayPtrOfIndex(NULL, at, NULL));
    flush();
    result(SafeArrayPtrOfIndex(array, NULL, (void **)(void *)bounds));
    flush();
    result(SafeArrayPtrOfIndex(array, at, NULL));
    flush();
    result(SafeArrayPutElement(NULL, at, at));
    flush();
    result(SafeArrayPutElement(array, NULL, at));
    flush();
    result(SafeArrayGetElement(NULL, at, at));
    flush();
    result(SafeArrayGetElement(array, NULL, at));
    flush();
    result(SafeArrayGetElement(array, at, NULL));
    flush();
    add_number(array->locks);
    finish();
    array->locks = 0;
    SafeArrayDestroy(array);
}

static void vartypes(void) {
    static const unsigned short FEATURES[] = {0, 0x10, 0x20, 0x40, 0x80, 0x100, 0x200, 0x400, 0x800, 0x900, 0x600, 0x640, 0x240, 0x440, 0x180, 0x1000, 0x2000, 0x8000, 0xFFFF};
    static const DWORD ELEMENTS[] = {0, 1, 4, 8, 16};
    static DWORD block[10];
    SAFEARRAY *array = (SAFEARRAY *)(void *)&block[4];
    DWORD i, j;
    for (i = 0; i < sizeof FEATURES / sizeof FEATURES[0]; i++) {
        name("t.", FEATURES[i]);
        for (j = 0; j < sizeof ELEMENTS / sizeof ELEMENTS[0]; j++) {
            VARTYPE type = 0x5555;
            block[0] = 0x20400;
            block[1] = 0;
            block[2] = 0xC0;
            block[3] = FEATURES[i] & 0x40 ? 0x46000000 : 0x1234003;
            array->dims = 1;
            array->features = FEATURES[i];
            array->element = ELEMENTS[j];
            clear();
            result(SafeArrayGetVartype(array, &type));
            add_number(type);
            add_text(" ");
        }
        finish();
    }
    add_text("t.null=");
    clear();
    result(SafeArrayGetVartype(NULL, (VARTYPE *)(void *)block));
    result(SafeArrayGetVartype(array, NULL));
    finish();
}

static SAFEARRAY *filled_array(VARTYPE type, UINT dims, DWORD first, DWORD second) {
    BOUND bounds[2];
    SAFEARRAY *array;
    DWORD i, size;
    bounds[0].count = first;
    bounds[0].low = 1;
    bounds[1].count = second;
    bounds[1].low = 2;
    array = SafeArrayCreate(type, dims, bounds);
    size = first * (dims == 2 ? second : 1) * array->element;
    for (i = 0; i < size; i++) {
        array->data[i] = (unsigned char)(i + 1u);
    }
    return array;
}

static void bytes_of(SAFEARRAY *array) {
    DWORD i, size;
    if (array->data == NULL || heap->lpVtbl->DidAlloc(heap, array->data) != 1) {
        return;
    }
    size = heap->lpVtbl->GetSize(heap, array->data);
    add_text(" ");
    for (i = 0; i < size && i < 128; i++) {
        add_hex(array->data[i], 2);
    }
}

static void features(unsigned short flags) {
    SAFEARRAY *array;
    unsigned char *data;
    BOUND bound = {2, 9};
    DWORD step;
    for (step = 0; step < 4; step++) {
        static const char *const LABELS[] = {"f.data.", "f.desc.", "f.all.", "f.redim."};
        HRESULT got;
        array = filled_array(3, 1, 3, 0);
        array->features |= flags;
        data = array->data;
        name(LABELS[step], flags);
        clear();
        flush();
        got = step == 0 ? SafeArrayDestroyData(array) : step == 1 ? SafeArrayDestroyDescriptor(array) : step == 2 ? SafeArrayDestroy(array) : SafeArrayRedim(array, &bound);
        result(got);
        /* 放されたかどうか。放された場所は読まない。 */
        if (heap->lpVtbl->DidAlloc(heap, (unsigned char *)array - HIDDEN) == 1) {
            show(array);
            bytes_of(array);
        } else {
            add_text("freed");
        }
        /* 作り直しが同じ場所を使うかは、ヒープの空き方で決まる。 */
        if (step != 3) {
            add_text(heap->lpVtbl->DidAlloc(heap, data) == 1 ? " data" : " gone");
        }
        finish();
    }
}

static void redim(DWORD number, VARTYPE type, UINT dims, DWORD first, DWORD second, DWORD count, long low) {
    SAFEARRAY *array = filled_array(type, dims, first, second);
    BOUND bound;
    bound.count = count;
    bound.low = low;
    name("r.", number);
    flush();
    clear();
    result(SafeArrayRedim(array, &bound));
    show(array);
    bytes_of(array);
    finish();
    SafeArrayDestroy(array);
}

static void vector_redim(DWORD count) {
    SAFEARRAY *array = SafeArrayCreateVector(3, 0, 3);
    BOUND bound = {0, 4};
    bound.count = count;
    array->data[0] = 7;
    array->data[11] = 9;
    name("r.vector.", count);
    clear();
    result(SafeArrayRedim(array, &bound));
    show(array);
    add_text(" ");
    clear();
    result(SafeArrayDestroyData(array));
    show(array);
    add_text(" ");
    flush();
    clear();
    result(SafeArrayDestroyDescriptor(array));
    finish();
}

static void locked(void) {
    SAFEARRAY *array = filled_array(3, 1, 3, 0);
    BOUND bound = {4, 0};
    long at = 1;
    long value = 0x77;
    SafeArrayLock(array);
    add_text("k.locked=");
    clear();
    result(SafeArrayDestroyData(array));
    flush();
    result(SafeArrayDestroyDescriptor(array));
    flush();
    result(SafeArrayDestroy(array));
    flush();
    result(SafeArrayRedim(array, &bound));
    flush();
    result(SafeArrayPutElement(array, &at, &value));
    flush();
    result(SafeArrayGetElement(array, &at, &value));
    flush();
    result(SafeArrayAllocData(array));
    show(array);
    finish();
    add_text("k.null=");
    clear();
    result(SafeArrayRedim(NULL, &bound));
    flush();
    result(SafeArrayRedim(array, NULL));
    finish();
}

static void empty_data(void) {
    SAFEARRAY *array;
    BOUND bound = {2, 0};
    void *data = &bound;
    long at = 0;
    long value = 1;
    SafeArrayAllocDescriptorEx(3, 1, &array);
    array->bounds[0].count = 2;
    add_text("e.nodata=");
    clear();
    result(SafeArrayPtrOfIndex(array, &at, &data));
    add_text(data == NULL ? "null " : data == &bound ? "kept " : "other ");
    result(SafeArrayAccessData(array, &data));
    add_text(data == NULL ? "null " : data == &bound ? "kept " : "other ");
    result(SafeArrayUnaccessData(array));
    bound.count = 3;
    result(SafeArrayRedim(array, &bound));
    show(array);
    add_text(" ");
    result(SafeArrayPutElement(array, &at, &value));
    flush();
    result(SafeArrayDestroy(array));
    finish();
}

/* 錠の数が上限の配列の、添字 `index` の読み書き。 */
static void full(long index) {
    SAFEARRAY *array = filled_array(3, 1, 3, 0);
    void *place = &index;
    long value = 1;
    name("m.full.", (DWORD)index);
    clear();
    array->locks = 0xFFFF;
    result(SafeArrayPutElement(array, &index, &value));
    add_number(array->locks);
    add_text(" ");
    array->locks = 0xFFFF;
    result(SafeArrayGetElement(array, &index, &value));
    add_number(array->locks);
    add_text(" ");
    array->locks = 0xFFFF;
    result(SafeArrayPtrOfIndex(array, &index, &place));
    add_number(array->locks);
    finish();
    array->locks = 0;
    SafeArrayDestroy(array);
}

/* データの無い配列の、`old` 個から `count` 個への作り直し。 */
static void nothing(DWORD element, DWORD old, DWORD count) {
    SAFEARRAY *array;
    BOUND bound = {0, 7};
    bound.count = count;
    SafeArrayAllocDescriptorEx(3, 1, &array);
    array->element = element;
    array->bounds[0].count = old;
    name("m.nothing.", element);
    add_number(old);
    add_text(",");
    add_number(count);
    add_text(" ");
    clear();
    result(SafeArrayRedim(array, &bound));
    show(array);
    finish();
    array->data = NULL;
    SafeArrayDestroyDescriptor(array);
}

/* 端の組み合わせ: データの無い配列、錠の数の上限、作り直した後の作り直し。 */
static void corners(void) {
    SAFEARRAY *array;
    BOUND bound = {2, 0};
    void *place = &bound;
    long at = 9;
    long value = 1;
    SafeArrayAllocDescriptorEx(3, 1, &array);
    array->element = 4;
    array->bounds[0].count = 2;
    add_text("m.nodata=");
    clear();
    result(SafeArrayPtrOfIndex(array, &at, &place));
    result(SafeArrayPutElement(array, &at, &value));
    at = 0;
    result(SafeArrayPutElement(array, &at, &value));
    result(SafeArrayGetElement(array, &at, &value));
    result(SafeArrayDestroyData(array));
    show(array);
    add_text(" ");
    result(SafeArrayRedim(array, &bound));
    show(array);
    add_text(" ");
    bound.count = 3;
    result(SafeArrayRedim(array, &bound));
    show(array);
    add_text(" ");
    clear();
    result(SafeArrayDestroyDescriptor(array));
    finish();
    full(1);
    full(9);
    array = SafeArrayCreateVector(3, 0, 5);
    array->data[16] = 9;
    add_text("m.again=");
    bound.count = 2;
    clear();
    result(SafeArrayRedim(array, &bound));
    bound.count = 4;
    result(SafeArrayRedim(array, &bound));
    show(array);
    add_text(" ");
    bound.count = 5;
    result(SafeArrayRedim(array, &bound));
    show(array);
    finish();
    SafeArrayDestroy(array);
    array = SafeArrayCreateVector(3, 0, 5);
    add_text("m.huge=");
    bound.count = 0x40000001;
    clear();
    result(SafeArrayRedim(array, &bound));
    bound.count = 0x20000000;
    clear();
    result(SafeArrayRedim(array, &bound));
    show(array);
    finish();
    SafeArrayDestroy(array);
    nothing(4, 0, 0);
    nothing(4, 0, 2);
    nothing(4, 2, 0);
    nothing(4, 2, 1);
    nothing(4, 2, 3);
    nothing(0, 2, 3);
    add_text("m.both=");
    clear();
    result(SafeArrayAllocDescriptor(0, NULL));
    result(SafeArrayAllocDescriptorEx(3, 0, NULL));
    result(SafeArrayAllocDescriptorEx(3, 0, &array));
    result(SafeArrayAllocDescriptorEx(3, 0x10000, &array));
    finish();
}

void entry(void) {
    static const VARTYPE TYPES[] = {2, 3, 5, 6, 0xB, 0xE, 0x11};
    static const unsigned short FLAGS[] = {0, 1, 2, 4, 7, 0x10, 0x12, 0x1000, 0x2000, 0x2002, 0x8000};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin();
    put("sause: start\r\n");
    getters();
    locks();
    for (i = 0; i < sizeof TYPES / sizeof TYPES[0]; i++) {
        elements(TYPES[i]);
    }
    vartypes();
    for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
        features(FLAGS[i]);
    }
    redim(0, 3, 1, 3, 0, 5, 1);
    redim(1, 3, 1, 3, 0, 2, 1);
    redim(2, 3, 1, 3, 0, 0, 1);
    redim(3, 3, 1, 3, 0, 3, 9);
    redim(4, 3, 2, 2, 3, 5, 1);
    redim(5, 3, 2, 2, 3, 2, 1);
    redim(6, 3, 2, 2, 3, 0, 1);
    redim(7, 0x11, 1, 3, 0, 0xFFFFFFF0, 0);
    redim(8, 3, 1, 3, 0, 0x40000001, 0);
    redim(9, 0x11, 1, 3, 0, 5, -7);
    redim(0xA, 3, 1, 0, 0, 2, 0);
    redim(0xB, 3, 2, 0, 3, 2, 0);
    vector_redim(0);
    vector_redim(2);
    vector_redim(3);
    vector_redim(5);
    locked();
    empty_data();
    corners();
    put("sause: end\r\n");
    ExitProcess(42);
}
