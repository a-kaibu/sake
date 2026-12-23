/*
 * oleaut32 の SAFEARRAY を作って放す関数を、全ての型・次元・大きさで問うゲスト。配列の書き方は guest/safearray.h。
 *
 * - c.<型>・v.<型>: SafeArrayCreate・SafeArrayCreateVector の配列と、SafeArrayGetVartype・SafeArrayDestroy の答え。
 * - x.<型>: SafeArrayCreateEx に IID を渡した配列。
 * - a.<型>: SafeArrayAllocDescriptorEx の答えと配列。
 * - d.<次元>: 次元ごとの SafeArrayCreate と SafeArrayAllocDescriptor。
 * - n.<番号>: 大きさの端 (0 個、あふれる数、大きすぎる数) の範囲。
 * - p.<番号>: SafeArrayAllocData。
 * - z.*: NULL の引数。
 */
#include "safearray.h"

static const unsigned char IID[16] = {0x10, 0x32, 0x54, 0x76, 0x98, 0xBA, 0xDC, 0xFE, 0x01, 0x23, 0x45, 0x67, 0x89, 0xAB, 0xCD, 0xEF};

static void done(SAFEARRAY *array) {
    VARTYPE type = 0x5555;
    show(array);
    if (array != NULL) {
        add_text(" vt ");
        SetLastError(MARK);
        result(SafeArrayGetVartype(array, &type));
        add_number(type);
        add_text(" free ");
        SetLastError(MARK);
        result(SafeArrayDestroy(array));
    }
    finish();
    SetLastError(MARK);
}

static void types(VARTYPE type) {
    BOUND bound = {3, 5};
    SAFEARRAY *array;
    HRESULT got;
    name("c.", type);
    array = SafeArrayCreate(type, 1, &bound);
    add_error(GetLastError());
    done(array);
    name("v.", type);
    array = SafeArrayCreateVector(type, 5, 3);
    add_error(GetLastError());
    done(array);
    name("x.", type);
    array = SafeArrayCreateEx(type, 1, &bound, type == 0x24 ? NULL : IID);
    add_error(GetLastError());
    done(array);
    name("a.", type);
    array = (SAFEARRAY *)(void *)&bound;
    got = SafeArrayAllocDescriptorEx(type, 2, &array);
    result(got);
    if (array == (SAFEARRAY *)(void *)&bound) {
        add_text("kept");
        finish();
        SetLastError(MARK);
    } else {
        done(array);
    }
}

static void dims(UINT count) {
    static BOUND bounds[70];
    SAFEARRAY *array;
    UINT i;
    for (i = 0; i < 70; i++) {
        bounds[i].count = i < 4 ? i + 1 : 1;
        bounds[i].low = (long)i - 1;
    }
    if (count <= 70) {
        name("d.create.", count);
        array = SafeArrayCreate(3, count, bounds);
        add_error(GetLastError());
        done(array);
    }
    name("d.alloc.", count);
    array = (SAFEARRAY *)(void *)bounds;
    result(SafeArrayAllocDescriptor(count, &array));
    if (array == (SAFEARRAY *)(void *)bounds) {
        add_text("kept");
        finish();
        SetLastError(MARK);
    } else {
        done(array);
    }
}

static void sizes(DWORD number, VARTYPE type, UINT count, DWORD first, long low, DWORD second) {
    BOUND bounds[2];
    bounds[0].count = first;
    bounds[0].low = low;
    bounds[1].count = second;
    bounds[1].low = 0;
    name("n.", number);
    {
        SAFEARRAY *array = SafeArrayCreate(type, count, bounds);
        add_error(GetLastError());
        done(array);
    }
    if (count == 1) {
        SAFEARRAY *array;
        name("nv.", number);
        array = SafeArrayCreateVector(type, low, first);
        add_error(GetLastError());
        done(array);
    }
}

/* 0 個の次元と、掛けるとあふれる次元の順番。 */
static void triple(DWORD number, DWORD first, DWORD second, DWORD third) {
    BOUND bounds[3] = {{0, 0}, {0, 0}, {0, 0}};
    SAFEARRAY *array;
    bounds[0].count = first;
    bounds[1].count = second;
    bounds[2].count = third;
    name("n3.", number);
    array = SafeArrayCreate(3, 3, bounds);
    add_error(GetLastError());
    done(array);
}

static void data(DWORD number, UINT count, DWORD element, DWORD first, DWORD second, unsigned short features, DWORD locks) {
    SAFEARRAY *array = NULL;
    SafeArrayAllocDescriptor(count, &array);
    array->element = element;
    array->features |= features;
    array->bounds[0].count = first;
    if (count == 2) {
        array->bounds[1].count = second;
    }
    array->locks = locks;
    name("p.", number);
    SetLastError(MARK);
    result(SafeArrayAllocData(array));
    array->locks = 0;
    done(array);
}

void entry(void) {
    static const VARTYPE ODD[] = {0x100, 0x1003, 0x2003, 0x2008, 0x4003, 0x6003, 0x400C, 0x8003, 0xFFF, 0xFFFF};
    static const UINT DIMS[] = {0, 1, 2, 3, 4, 64, 65, 0xFFFF, 0x10000, 0xFFFFFFFF};
    BOUND bound = {3, 5};
    SAFEARRAY *array;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin();
    put("samake: start\r\n");
    for (i = 0; i < 0x4A; i++) {
        types((VARTYPE)i);
    }
    for (i = 0; i < sizeof ODD / sizeof ODD[0]; i++) {
        types(ODD[i]);
    }
    for (i = 0; i < sizeof DIMS / sizeof DIMS[0]; i++) {
        dims(DIMS[i]);
    }
    sizes(0, 3, 1, 0, 0, 0);
    sizes(1, 0x11, 1, 0, 7, 0);
    sizes(2, 3, 2, 0, 0, 5);
    sizes(3, 3, 2, 5, 0, 0);
    sizes(4, 3, 2, 0x10000, 0, 0x10000);
    sizes(5, 3, 1, 0x40000000, 0, 0);
    sizes(6, 3, 1, 0x40000001, 0, 0);
    sizes(7, 0x11, 1, 0xFFFFFFFF, 0, 0);
    sizes(8, 0x11, 1, 0x7FFFFFFF, 0, 0);
    sizes(9, 5, 1, 0x20000000, 0, 0);
    sizes(0xA, 3, 1, 3, 0x7FFFFFFF, 0);
    sizes(0xB, 3, 1, 3, 0x7FFFFFFD, 0);
    sizes(0xC, 3, 1, 3, (long)0x80000000, 0);
    sizes(0xD, 0x11, 1, 0xFFFFFFF0, 0, 0);
    sizes(0xE, 0x11, 1, 1, 0, 0);
    sizes(0xF, 0x11, 1, 0x7FFFFFE8, 0, 0);
    sizes(0x12, 0x11, 1, 0x7FFFFFE7, 0, 0);
    sizes(0x10, 0x11, 1, 0x7FFFFFD7, 0, 0);
    sizes(0x11, 0x11, 1, 0x7FFFFFD8, 0, 0);
    triple(0, 0x10000, 0x10000, 0);
    triple(1, 0, 0x10000, 0x10000);
    triple(2, 0x10000, 0, 0x10000);
    triple(3, 1, 0, 0x40000001);
    triple(4, 0x40000001, 0, 1);
    data(0, 1, 4, 3, 0, 0, 0);
    data(1, 2, 4, 3, 2, 0, 0);
    data(2, 1, 4, 0, 0, 0, 0);
    data(3, 1, 0, 3, 0, 0, 0);
    data(4, 1, 5, 3, 0, 0, 0);
    data(5, 1, 4, 0x40000001, 0, 0, 0);
    data(6, 1, 4, 3, 0, 0, 2);
    data(7, 1, 4, 3, 0, 0x10, 0);
    data(8, 1, 4, 3, 0, 0x2, 0);
    data(9, 1, 1, 0xFFFFFFF0, 0, 0, 0);
    name("z.create.", 0);
    array = SafeArrayCreate(3, 1, NULL);
    add_error(GetLastError());
    done(array);
    name("z.createex.", 0);
    array = SafeArrayCreateEx(3, 1, NULL, NULL);
    add_error(GetLastError());
    done(array);
    name("z.createex.", 9);
    array = SafeArrayCreateEx(9, 1, &bound, NULL);
    add_error(GetLastError());
    done(array);
    name("z.createex.", 0xD);
    array = SafeArrayCreateEx(0xD, 1, &bound, NULL);
    add_error(GetLastError());
    done(array);
    name("z.alloc.", 0);
    result(SafeArrayAllocDescriptor(1, NULL));
    SetLastError(MARK);
    result(SafeArrayAllocDescriptorEx(3, 1, NULL));
    SetLastError(MARK);
    result(SafeArrayAllocData(NULL));
    SetLastError(MARK);
    result(SafeArrayDestroy(NULL));
    SetLastError(MARK);
    result(SafeArrayDestroyData(NULL));
    SetLastError(MARK);
    result(SafeArrayDestroyDescriptor(NULL));
    finish();
    put("samake: end\r\n");
    ExitProcess(42);
}
