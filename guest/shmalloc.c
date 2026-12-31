/*
 * シェルの割り当て器の縦断シナリオ (shell32 の SHGetMalloc と IMalloc、ole32 の CoGetMalloc)。古いゲームは
 * SHGetMalloc で IMalloc を受け取り、SHGetSpecialFolderLocation の ITEMIDLIST を SHGetPathFromIDListA で道筋にしてから
 * IMalloc::Free で返し、Release する。
 *
 * - get.*: SHGetMalloc の HRESULT・最後のエラー、二度目と CoGetMalloc(1) が同じ口か。
 * - ref.*: AddRef・Release の答え。
 * - alloc.*・size.*・did.*・realloc.*・free.*: IMalloc の各関数の答えと最後のエラー。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

/* SIZE_T。x64 は 64 ビット。 */
#ifdef _WIN64
typedef unsigned long long Size;
#else
typedef unsigned long Size;
#endif

typedef struct Malloc Malloc;
typedef struct {
    LONG(WINAPI *query_interface)(Malloc *self, const void *iid, void **out);
    DWORD(WINAPI *add_ref)(Malloc *self);
    DWORD(WINAPI *release)(Malloc *self);
    void *(WINAPI *alloc)(Malloc *self, Size size);
    void *(WINAPI *realloc)(Malloc *self, void *block, Size size);
    void(WINAPI *free)(Malloc *self, void *block);
    Size(WINAPI *get_size)(Malloc *self, void *block);
    int(WINAPI *did_alloc)(Malloc *self, void *block);
    void(WINAPI *heap_minimize)(Malloc *self);
} MallocVtbl;
struct Malloc {
    const MallocVtbl *vtbl;
};

IMPORT LONG WINAPI SHGetMalloc(Malloc **out);
IMPORT LONG WINAPI CoGetMalloc(DWORD context, Malloc **out);
IMPORT void WINAPI SetLastError(DWORD code);
IMPORT DWORD WINAPI GetLastError(void);

#define MARK 0x1234

static void note(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    SetLastError(MARK);
}

/* SIZE_T の答え。x64 は上の 32 ビットも書く。 */
static void note_size(const char *name, Size value) {
    note(name, (DWORD)value);
#ifdef _WIN64
    put(name);
    put(".above=");
    put_hex((DWORD)(value >> 32));
    put("\r\n");
#endif
}

void entry(void) {
    Malloc *malloc = NULL;
    Malloc *again = NULL;
    Malloc *co = NULL;
    unsigned char *block;
    unsigned char *zero;
    unsigned char *grown;
    unsigned char local = 0;
    DWORD i;
    int same;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("shmalloc: start\r\n");
    SetLastError(MARK);
    note("get.hr", (DWORD)SHGetMalloc(&malloc));
    note("get.nonnull", malloc != NULL);
    note("get.again_hr", (DWORD)SHGetMalloc(&again));
    note("get.again_same", again == malloc);
    note("get.co_hr", (DWORD)CoGetMalloc(1, &co));
    note("get.co_same", co == malloc);
    note("ref.add", malloc->vtbl->add_ref(malloc));
    note("ref.add2", malloc->vtbl->add_ref(malloc));
    note("ref.release", malloc->vtbl->release(malloc));
    note("ref.release2", malloc->vtbl->release(malloc));
    note("ref.release3", malloc->vtbl->release(malloc));
    block = malloc->vtbl->alloc(malloc, 16);
    note("alloc.16", block != NULL);
    note("alloc.aligned8", ((Size)block & 7) == 0);
    note_size("size.16", malloc->vtbl->get_size(malloc, block));
    note("did.block", (DWORD)malloc->vtbl->did_alloc(malloc, block));
    note("did.null", (DWORD)malloc->vtbl->did_alloc(malloc, NULL));
    note("did.local", (DWORD)malloc->vtbl->did_alloc(malloc, &local));
    for (i = 0; i < 16; i++) {
        block[i] = (unsigned char)(i + 1);
    }
    grown = malloc->vtbl->realloc(malloc, block, 64);
    note("realloc.64", grown != NULL);
    note_size("realloc.size", malloc->vtbl->get_size(malloc, grown));
    same = 1;
    for (i = 0; i < 16; i++) {
        if (grown[i] != (unsigned char)(i + 1)) {
            same = 0;
        }
    }
    note("realloc.kept", (DWORD)same);
    zero = malloc->vtbl->alloc(malloc, 0);
    note("alloc.0", zero != NULL);
    note_size("size.0", malloc->vtbl->get_size(malloc, zero));
    note_size("size.null", malloc->vtbl->get_size(malloc, NULL));
    malloc->vtbl->free(malloc, zero);
    note("free.0", 0);
    malloc->vtbl->free(malloc, grown);
    note("free.block", 0);
    malloc->vtbl->free(malloc, NULL);
    note("free.null", 0);
    note("realloc.null", malloc->vtbl->realloc(malloc, NULL, 8) != NULL);
    malloc->vtbl->heap_minimize(malloc);
    note("heap_minimize", 0);
    ExitProcess(42);
}
