/* oleaut32 の SAFEARRAY の宣言。 */
#ifndef SAKE_GUEST_SAFEARRAYDEF_H
#define SAKE_GUEST_SAFEARRAYDEF_H

#include "win.h"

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

#endif
