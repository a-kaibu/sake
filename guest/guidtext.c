/*
 * ole32 の GUID と文字列 (StringFromGUID2・StringFromCLSID・StringFromIID・IIDFromString・IsEqualGUID) と、COM のヒープの
 * CoTaskMemRealloc。COM を初期化しないまま呼ぶ。
 *
 * - guid2.<大きさ>: 入れ物の大きさ (字の数) ごとの StringFromGUID2 の答えと、先に `#` で埋めた 44 字の入れ物。
 * - clsid・iid: StringFromCLSID・StringFromIID の答えと文字列と、置いたブロックの大きさ (IMalloc::GetSize)。
 * - from.*: IIDFromString の答えと書いた 16 バイト (先に 0xAA で埋める)。形は guest/clsidprog.c と同じ並びに、波括弧の
 *   無い GUID・ProgID・長い文字列を足す。
 * - equal.*: IsEqualGUID を、同じ GUID と、16 バイトの一つだけが違う GUID に呼ぶ。
 * - realloc.*・malloc.realloc.*: CoTaskMemRealloc と IMalloc::Realloc の NULL・伸ばす・縮める・大きさ 0・大きすぎる大きさ。
 * - alloc.huge・malloc.alloc.huge: CoTaskMemAlloc と IMalloc::Alloc の大きすぎる大きさ。
 *
 * 各呼び出しの前に最後のエラーを 1234 にし、その後の値を error= に書く。
 */
#include "out.h"

typedef long HRESULT;
typedef unsigned short WCHAR;

typedef union {
    unsigned char bytes[16];
    DWORD words[4];
} ID;

typedef struct IMalloc IMalloc;
typedef struct {
    HRESULT(WINAPI *QueryInterface)(IMalloc *self, const void *iid, void **object);
    DWORD(WINAPI *AddRef)(IMalloc *self);
    DWORD(WINAPI *Release)(IMalloc *self);
    void *(WINAPI *Alloc)(IMalloc *self, SIZE_T size);
    void *(WINAPI *Realloc)(IMalloc *self, void *block, SIZE_T size);
    void(WINAPI *Free)(IMalloc *self, void *block);
    SIZE_T(WINAPI *GetSize)(IMalloc *self, void *block);
} IMallocVtbl;
struct IMalloc {
    const IMallocVtbl *lpVtbl;
};

IMPORT int WINAPI StringFromGUID2(const ID *id, WCHAR *text, int capacity);
IMPORT HRESULT WINAPI StringFromCLSID(const ID *id, WCHAR **text);
IMPORT HRESULT WINAPI StringFromIID(const ID *id, WCHAR **text);
IMPORT HRESULT WINAPI IIDFromString(const WCHAR *text, ID *id);
IMPORT BOOL WINAPI IsEqualGUID(const ID *left, const ID *right);
IMPORT void *WINAPI CoTaskMemAlloc(SIZE_T size);
IMPORT void *WINAPI CoTaskMemRealloc(void *block, SIZE_T size);
IMPORT void WINAPI CoTaskMemFree(void *block);
IMPORT HRESULT WINAPI CoGetMalloc(DWORD context, IMalloc **allocator);

#define MARK 1234u
#define ROOM 44

static const ID BROWSER = {{0x61, 0xF9, 0x56, 0x88, 0x0A, 0x34, 0xD0, 0x11, 0xA9, 0x6B, 0x00, 0xC0, 0x4F, 0xD7, 0x05, 0xA2}};
static const ID COUNTED = {{0x67, 0x45, 0x23, 0x01, 0xAB, 0x89, 0xEF, 0xCD, 0x01, 0x23, 0x45, 0x67, 0x89, 0xAB, 0xCD, 0xEF}};
static const ID NOTHING = {{0}};
static IMalloc *heap;

static void put_wide(const WCHAR *text, int count) {
    char narrow[2];
    int i;
    narrow[1] = 0;
    for (i = 0; i < count; i++) {
        if (text[i] == 0) {
            put("~");
        } else if (text[i] < 0x7F) {
            narrow[0] = (char)text[i];
            put(narrow);
        } else {
            put("?");
        }
    }
}

static int wide_length(const WCHAR *text) {
    int n = 0;
    while (text[n] != 0) {
        n++;
    }
    return n;
}

static void put_error(void) {
    DWORD error = GetLastError();
    put(" error=");
    put_hex(error);
}

static void guid2(const char *label, const ID *id, int capacity) {
    WCHAR text[ROOM];
    int got;
    int i;
    for (i = 0; i < ROOM; i++) {
        text[i] = '#';
    }
    SetLastError(MARK);
    got = StringFromGUID2(id, text, capacity);
    put("guid2.");
    put(label);
    put("=");
    put_hex((DWORD)got);
    put_error();
    put(" ");
    put_wide(text, ROOM);
    put("\r\n");
}

static void allocated(const char *label, HRESULT(WINAPI *make)(const ID *, WCHAR **), const ID *id) {
    WCHAR *text = NULL;
    HRESULT got;
    SetLastError(MARK);
    got = make(id, &text);
    put(label);
    put("=");
    put_hex((DWORD)got);
    put_error();
    if (text != NULL) {
        put(" ");
        put_wide(text, wide_length(text));
        put(" size=");
        put_hex(heap->lpVtbl->GetSize(heap, text));
        CoTaskMemFree(text);
    }
    put("\r\n");
}

static void from(const char *label, const WCHAR *text) {
    ID id;
    HRESULT got;
    int i;
    for (i = 0; i < 16; i++) {
        id.bytes[i] = 0xAA;
    }
    SetLastError(MARK);
    got = IIDFromString(text, &id);
    put("from.");
    put(label);
    put("=");
    put_hex((DWORD)got);
    put_error();
    for (i = 0; i < 4; i++) {
        put(" ");
        put_hex(id.words[i]);
    }
    put("\r\n");
}

static void equal(void) {
    int i;
    SetLastError(MARK);
    put("equal.same=");
    put_hex((DWORD)IsEqualGUID(&BROWSER, &BROWSER));
    put_error();
    put("\r\nequal.copy=");
    {
        ID copy = BROWSER;
        put_hex((DWORD)IsEqualGUID(&BROWSER, &copy));
    }
    put("\r\nequal.one_byte=");
    for (i = 0; i < 16; i++) {
        ID other = BROWSER;
        other.bytes[i] ^= 0x80;
        put(IsEqualGUID(&BROWSER, &other) ? "1" : "0");
    }
    put("\r\n");
}

static void block(const char *label, unsigned char *bytes, int kept) {
    int i;
    int same = 1;
    put_error();
    put(" ");
    put(label);
    put("=");
    put_hex(bytes != NULL);
    if (bytes != NULL) {
        put(" size=");
        put_hex(heap->lpVtbl->GetSize(heap, bytes));
        for (i = 0; i < kept; i++) {
            if (bytes[i] != (unsigned char)(i + 1)) {
                same = 0;
            }
        }
        put(" kept=");
        put_hex((DWORD)same);
    }
    put("\r\n");
}

typedef void *(*REALLOC)(void *block, SIZE_T size);
typedef void *(*ALLOC)(SIZE_T size);

static void *task_realloc(void *block, SIZE_T size) {
    return CoTaskMemRealloc(block, size);
}

static void *malloc_realloc(void *block, SIZE_T size) {
    return heap->lpVtbl->Realloc(heap, block, size);
}

static void *task_alloc(SIZE_T size) {
    return CoTaskMemAlloc(size);
}

static void *malloc_alloc(SIZE_T size) {
    return heap->lpVtbl->Alloc(heap, size);
}

static void name(const char *family, const char *what) {
    put(family);
    put(what);
    SetLastError(MARK);
}

static void reallocs(const char *family, REALLOC resize) {
    unsigned char *bytes;
    unsigned char *next;
    int i;
    name(family, ".null");
    bytes = resize(NULL, 10);
    block("block", bytes, 0);
    for (i = 0; i < 10; i++) {
        bytes[i] = (unsigned char)(i + 1);
    }
    name(family, ".grow");
    bytes = resize(bytes, 1000);
    block("block", bytes, 10);
    name(family, ".shrink");
    bytes = resize(bytes, 4);
    block("block", bytes, 4);
    name(family, ".huge");
    next = resize(bytes, 0x7FFF0000u);
    block("block", next, 0);
    name(family, ".after_huge");
    block("block", bytes, 4);
    name(family, ".zero");
    next = resize(bytes, 0);
    block("block", next, 0);
    name(family, ".null_huge");
    next = resize(NULL, 0x7FFF0000u);
    block("block", next, 0);
    name(family, ".null_zero");
    next = resize(NULL, 0);
    block("block", next, 0);
    if (next != NULL) {
        CoTaskMemFree(next);
    }
}

static void huge(const char *family, ALLOC allocate) {
    name(family, ".huge");
    block("block", allocate(0x7FFF0000u), 0);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("guidtext: start\r\n");
    CoGetMalloc(1, &heap);
    guid2("39", &BROWSER, 39);
    guid2("44", &BROWSER, 44);
    guid2("38", &BROWSER, 38);
    guid2("1", &BROWSER, 1);
    guid2("0", &BROWSER, 0);
    guid2("minus", &BROWSER, -1);
    guid2("least", &BROWSER, (int)0x80000000u);
    guid2("counted", &COUNTED, 39);
    guid2("zero", &NOTHING, 39);
    allocated("clsid", StringFromCLSID, &BROWSER);
    allocated("clsid.zero", StringFromCLSID, &NOTHING);
    allocated("iid", StringFromIID, &COUNTED);
    from("guid", L"{8856F961-340A-11D0-A96B-00C04FD705A2}");
    from("lower", L"{8856f961-340a-11d0-a96b-00c04fd705a2}");
    from("short", L"{8856F961-340A-11D0-A96B-00C04FD705A}");
    from("long", L"{8856F961-340A-11D0-A96B-00C04FD705A2}x");
    from("space", L"{8856F961-340A-11D0-A96B-00C04FD705A2} ");
    from("unclosed", L"{8856F961-340A-11D0-A96B-00C04FD705A2");
    from("wrong_close", L"{8856F961-340A-11D0-A96B-00C04FD705A2)");
    from("brace", L"{");
    from("bare", L"8856F961-340A-11D0-A96B-00C04FD705A2");
    from("bare38", L"8856F961-340A-11D0-A96B-00C04FD705A2xx");
    from("other_open", L"(8856F961-340A-11D0-A96B-00C04FD705A2}");
    from("data1.first", L"{G856F961-340A-11D0-A96B-00C04FD705A2}");
    from("data1.middle", L"{8856G961-340A-11D0-A96B-00C04FD705A2}");
    from("data1.end", L"{8856F961+340A-11D0-A96B-00C04FD705A2}");
    from("data2.middle", L"{8856F961-34GA-11D0-A96B-00C04FD705A2}");
    from("data2.end", L"{8856F961-340A+11D0-A96B-00C04FD705A2}");
    from("data3.middle", L"{8856F961-340A-11G0-A96B-00C04FD705A2}");
    from("data3.end", L"{8856F961-340A-11D0+A96B-00C04FD705A2}");
    from("byte0", L"{8856F961-340A-11D0-AG6B-00C04FD705A2}");
    from("byte1", L"{8856F961-340A-11D0-A9G6-00C04FD705A2}");
    from("byte1.end", L"{8856F961-340A-11D0-A96B+00C04FD705A2}");
    from("byte2", L"{8856F961-340A-11D0-A96B-0GC04FD705A2}");
    from("byte7", L"{8856F961-340A-11D0-A96B-00C04FD705G2}");
    from("empty", L"");
    from("null", NULL);
    from("progid", L"Shell.Explorer");
    from("progid38", L"Shell.Explorer.Shell.Explorer.Shell.Ex");
    from("space_only", L" ");
    equal();
    reallocs("realloc", task_realloc);
    reallocs("malloc.realloc", malloc_realloc);
    huge("alloc", task_alloc);
    huge("malloc.alloc", malloc_alloc);
    put("guidtext: end\r\n");
    ExitProcess(42);
}
