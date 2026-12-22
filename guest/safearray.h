/* oleaut32 の SAFEARRAY のゲストの、宣言と、配列の中身を書く一行。 */
#ifndef SAKE_GUEST_SAFEARRAY_H
#define SAKE_GUEST_SAFEARRAY_H

#include "row.h"

typedef long HRESULT;
typedef unsigned short VARTYPE;
typedef unsigned int UINT;

typedef struct {
    DWORD count;
    long low;
} BOUND;

typedef struct {
    unsigned short dims;
    unsigned short features;
    DWORD element;
    DWORD locks;
    unsigned char *data;
    BOUND bounds[1];
} SAFEARRAY;

typedef struct IMalloc IMalloc;
typedef struct {
    HRESULT(WINAPI *QueryInterface)(IMalloc *self, const void *iid, void **object);
    DWORD(WINAPI *AddRef)(IMalloc *self);
    DWORD(WINAPI *Release)(IMalloc *self);
    void *(WINAPI *Alloc)(IMalloc *self, SIZE_T size);
    void *(WINAPI *Realloc)(IMalloc *self, void *block, SIZE_T size);
    void(WINAPI *Free)(IMalloc *self, void *block);
    SIZE_T(WINAPI *GetSize)(IMalloc *self, void *block);
    int(WINAPI *DidAlloc)(IMalloc *self, void *block);
} IMallocVtbl;
struct IMalloc {
    const IMallocVtbl *lpVtbl;
};

IMPORT HRESULT WINAPI CoGetMalloc(DWORD context, IMalloc **allocator);
IMPORT SAFEARRAY *WINAPI SafeArrayCreate(VARTYPE type, UINT dims, BOUND *bounds);
IMPORT SAFEARRAY *WINAPI SafeArrayCreateEx(VARTYPE type, UINT dims, BOUND *bounds, const void *extra);
IMPORT SAFEARRAY *WINAPI SafeArrayCreateVector(VARTYPE type, long low, DWORD count);
IMPORT HRESULT WINAPI SafeArrayAllocDescriptor(UINT dims, SAFEARRAY **array);
IMPORT HRESULT WINAPI SafeArrayAllocDescriptorEx(VARTYPE type, UINT dims, SAFEARRAY **array);
IMPORT HRESULT WINAPI SafeArrayAllocData(SAFEARRAY *array);
IMPORT HRESULT WINAPI SafeArrayDestroy(SAFEARRAY *array);
IMPORT HRESULT WINAPI SafeArrayDestroyData(SAFEARRAY *array);
IMPORT HRESULT WINAPI SafeArrayDestroyDescriptor(SAFEARRAY *array);
IMPORT UINT WINAPI SafeArrayGetDim(SAFEARRAY *array);
IMPORT UINT WINAPI SafeArrayGetElemsize(SAFEARRAY *array);
IMPORT HRESULT WINAPI SafeArrayGetLBound(SAFEARRAY *array, UINT dim, long *bound);
IMPORT HRESULT WINAPI SafeArrayGetUBound(SAFEARRAY *array, UINT dim, long *bound);
IMPORT HRESULT WINAPI SafeArrayGetVartype(SAFEARRAY *array, VARTYPE *type);
IMPORT HRESULT WINAPI SafeArrayLock(SAFEARRAY *array);
IMPORT HRESULT WINAPI SafeArrayUnlock(SAFEARRAY *array);
IMPORT HRESULT WINAPI SafeArrayAccessData(SAFEARRAY *array, void **data);
IMPORT HRESULT WINAPI SafeArrayUnaccessData(SAFEARRAY *array);
IMPORT HRESULT WINAPI SafeArrayPtrOfIndex(SAFEARRAY *array, const long *indices, void **place);
IMPORT HRESULT WINAPI SafeArrayPutElement(SAFEARRAY *array, const long *indices, const void *value);
IMPORT HRESULT WINAPI SafeArrayGetElement(SAFEARRAY *array, const long *indices, void *value);
IMPORT HRESULT WINAPI SafeArrayRedim(SAFEARRAY *array, BOUND *bound);

/* 配列の記述の前にある、型か IID の置き場所。 */
#define HIDDEN 16u

static IMalloc *heap;

static void name(const char *label, DWORD number) {
    add_text(label);
    add_number(number);
    add_text("=");
}

static void result(HRESULT got) {
    add_number((DWORD)got);
    add_error(GetLastError());
    add_text(" ");
}

/*
 * 配列の中身: `<次元>/<旗>/<要素の大きさ>/<錠の数> <記述の前> <データ> <範囲>...`。
 * - 記述の前: IID が在る旗 (0x40) なら 16 バイト、型が在る旗 (0x80) なら `t<型>`、どちらも無ければ `-`。記述のブロックの大きさを `@` の後に書く。
 * - データ: NULL は `null`、記述と同じブロックの中は `+<記述からの位置>`、別のブロックは `h<ブロックの大きさ>`。どれかのバイトが 0 でなければ `*`。
 * - 範囲: 置いてある順に `<数>:<下限>`。
 */
static void show(SAFEARRAY *array) {
    unsigned char *base = (unsigned char *)array;
    unsigned char *end;
    DWORD block, i, bytes;
    int own;
    if (array == NULL) {
        add_text("null");
        return;
    }
    block = heap->lpVtbl->DidAlloc(heap, base - HIDDEN) == 1 ? heap->lpVtbl->GetSize(heap, base - HIDDEN) : 0;
    add_number(array->dims);
    add_text("/");
    add_number(array->features);
    add_text("/");
    add_number(array->element);
    add_text("/");
    add_number(array->locks);
    add_text(" ");
    if ((array->features & 0x40) != 0) {
        for (i = 0; i < 16; i++) {
            add_hex((base - HIDDEN)[i], 2);
        }
    } else if ((array->features & 0x80) != 0) {
        add_text("t");
        add_number(((DWORD *)(void *)array)[-1]);
    } else {
        add_text("-");
    }
    add_text("@");
    add_number(block);
    add_text(" ");
    /* 0 バイトのデータは、記述のブロックの終わりか、そこから始まる別のブロック。 */
    end = base - HIDDEN + block;
    own = heap->lpVtbl->DidAlloc(heap, array->data) == 1;
    if (array->data == NULL) {
        add_text("null");
        bytes = 0;
    } else if (array->data > base && (array->data < end || (array->data == end && !own))) {
        add_text("+");
        add_number((DWORD)(array->data - base));
        bytes = (DWORD)(end - array->data);
    } else {
        bytes = own ? heap->lpVtbl->GetSize(heap, array->data) : 0;
        add_text("h");
        add_number(bytes);
    }
    for (i = 0; i < bytes && i < 256; i++) {
        if (array->data[i] != 0) {
            add_text("*");
            break;
        }
    }
    for (i = 0; i < array->dims && i < 4; i++) {
        add_text(" ");
        add_number(array->bounds[i].count);
        add_text(":");
        add_number((DWORD)array->bounds[i].low);
    }
}

static void begin(void) {
    CoGetMalloc(1, &heap);
    SetLastError(MARK);
}

#endif
