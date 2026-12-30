/*
 * shlwapi の小さい関数を問うゲスト: SHSearchMapInt、FDSA_* (大きさの決まった要素の動く配列)、IsOS、SHStrDupA・SHStrDupW、
 * 共有メモリ (SHAllocShared・SHLockShared・SHUnlockShared・SHFreeShared)、DllGetVersion (shlwapi と comctl32)。
 *
 * SHUnlockShared(NULL) は Windows 自身がアクセス違反で落ちるので呼ばない (日本語版 Windows 11 の shcore.dll で 2 回測った)。
 * どの呼び出しも最後のエラーを 1234 にしてから行い、答えの後に書く。番地は「静的」「確保」「0」の別だけを書く。
 */
#include "out.h"

typedef unsigned short U;
typedef struct {
    int count;
    unsigned char *items;
    int capacity;
    unsigned char grow;
    unsigned char size;
    unsigned char flags;
    unsigned char rest;
} FDSA;

IMPORT int WINAPI SHSearchMapInt(const int *keys, const int *values, int count, int key);
IMPORT BOOL WINAPI FDSA_Initialize(int size, int grow, FDSA *array, void *items, int count);
IMPORT BOOL WINAPI FDSA_Destroy(FDSA *array);
IMPORT int WINAPI FDSA_InsertItem(FDSA *array, int index, const void *item);
IMPORT BOOL WINAPI FDSA_DeleteItem(FDSA *array, int index);
IMPORT BOOL WINAPI IsOS(DWORD kind);
IMPORT LONG WINAPI SHStrDupA(const char *text, U **copy);
IMPORT LONG WINAPI SHStrDupW(const U *text, U **copy);
IMPORT HANDLE WINAPI SHAllocShared(const void *data, DWORD size, DWORD process);
IMPORT void *WINAPI SHLockShared(HANDLE shared, DWORD process);
IMPORT BOOL WINAPI SHUnlockShared(void *data);
IMPORT BOOL WINAPI SHFreeShared(HANDLE shared, DWORD process);
IMPORT void WINAPI CoTaskMemFree(void *block);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT HANDLE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, const char *name);

#define MARK 1234u

static unsigned char items[64];
static FDSA array;

static void value(const char *name, DWORD number) {
    put(" ");
    put(name);
    put("=");
    put_hex(number);
}

static void ends(DWORD answer) {
    DWORD error = GetLastError();
    value("answer", answer);
    value("error", error);
    put("\r\n");
}

static void bytes(const unsigned char *at, DWORD count) {
    static const char HEX[] = "0123456789abcdef";
    char two[3];
    DWORD i;
    two[2] = 0;
    for (i = 0; i < count; i++) {
        two[0] = HEX[at[i] >> 4];
        two[1] = HEX[at[i] & 15];
        put(two);
    }
}

static void show(void) {
    put("  count=");
    put_hex((DWORD)array.count);
    put(" items=");
    put(array.items == NULL ? "0" : array.items == items ? "static" : "heap");
    value("capacity", (DWORD)array.capacity);
    value("grow", array.grow);
    value("size", array.size);
    value("flags", array.flags);
    value("rest", array.rest);
    put(" bytes=");
    if (array.items != NULL && array.count >= 0 && array.count < 40) {
        bytes(array.items, (DWORD)array.count * array.size);
    }
    put(" room=");
    if (array.items != NULL && array.capacity > 0 && array.capacity < 20) {
        bytes(array.items, (DWORD)array.capacity * array.size);
    }
    put("\r\n");
}

static void insert(int index, DWORD item) {
    int answer;
    SetLastError(MARK);
    answer = FDSA_InsertItem(&array, index, &item);
    put(" insert");
    value("index", (DWORD)index);
    ends((DWORD)answer);
    show();
}

static void delete(int index) {
    BOOL answer;
    SetLastError(MARK);
    answer = FDSA_DeleteItem(&array, index);
    put(" delete");
    value("index", (DWORD)index);
    ends((DWORD)answer);
    show();
}

static void start(int size, int grow, void *at, int count, DWORD fill) {
    BOOL answer;
    DWORD i;
    for (i = 0; i < sizeof array; i++) {
        ((unsigned char *)&array)[i] = (unsigned char)fill;
    }
    for (i = 0; i < sizeof items; i++) {
        items[i] = 0xCC;
    }
    SetLastError(MARK);
    answer = FDSA_Initialize(size, grow, &array, at, count);
    put("fdsa");
    value("size", (DWORD)size);
    value("grow", (DWORD)grow);
    value("static", at != NULL);
    value("count", (DWORD)count);
    value("fill", fill);
    ends((DWORD)answer);
    show();
    put("  static=");
    bytes(items, sizeof items);
    put("\r\n");
}

static void destroy(void) {
    BOOL answer;
    SetLastError(MARK);
    answer = FDSA_Destroy(&array);
    put(" destroy");
    ends((DWORD)answer);
    put("  count=");
    put_hex((DWORD)array.count);
    value("items", array.items != NULL);
    value("capacity", (DWORD)array.capacity);
    value("grow", array.grow);
    value("size", array.size);
    value("flags", array.flags);
    put(" static=");
    bytes(items, 16);
    put("\r\n");
}

static void fdsa(void) {
    int i;
    start(4, 2, items, 3, 0xFF);
    insert(0, 0x11111111u);
    insert(0, 0x22222222u);
    insert(99, 0x33333333u);
    insert(1, 0x44444444u);
    insert(1, 0x55555555u);
    insert(5, 0x66666666u);
    delete(0);
    delete(4);
    delete(5);
    delete(-1);
    delete(1);
    destroy();
    start(4, 2, items, 3, 0);
    insert(0, 0x11111111u);
    delete(0);
    delete(0);
    destroy();
    start(2, 0, NULL, 0, 0);
    for (i = 0; i < 4; i++) {
        insert(i, 0x0101u * (DWORD)(i + 1));
    }
    insert(-1, 0x7777u);
    destroy();
    start(4, 2, items, 2, 0);
    insert(0, 0x11111111u);
    insert(1, 0x22222222u);
    insert(2, 0x33333333u);
    insert(0, 0x44444444u);
    insert(9, 0x55555555u);
    delete(4);
    delete(1);
    delete(0);
    delete(1);
    delete(0);
    delete(0);
    insert(3, 0x66666666u);
    destroy();
    start(4, 2, items, 2, 0);
    insert(0, 0x11111111u);
    insert(1, 0x22222222u);
    delete(0);
    delete(0);
    insert(0, 0x33333333u);
    destroy();
    start(1, 300, items, 4, 0);
    destroy();
    start(300, 5, items, 0, 0);
    destroy();
    start(3, 1, items, 1, 0);
    insert(0, 0x00AABBCCu);
    insert(1, 0x00DDEEFFu);
    destroy();
    start(4, 256, NULL, 0, 0);
    insert(0, 1);
    destroy();
    start(0, 1, items, 2, 0);
    destroy();
}

/*
 * 初めの配列の大きさと FDSA_Initialize の答え。一行は要素の大きさ、一桁は初めの配列の要素の数 (-1 から 40)。初めの
 * 配列のバイト数が負になる組は、Windows 自身が配列の外を 0 で埋めて落ちるので呼ばず `x` と書く。
 */
static void starts(void) {
    static const int SIZES[] = {-1, 0, 1, 2, 3, 4, 5, 8, 16, 100, 255, 256, 257};
    static const int GROWS[] = {-1, 0, 1, 2, 3, 40, 256};
    static unsigned char wide[257 * 40];
    DWORD s;
    DWORD g;
    DWORD at;
    int count;
    for (at = 0; at < 2; at++) {
        for (g = 0; g < sizeof GROWS / sizeof GROWS[0]; g++) {
            for (s = 0; s < sizeof SIZES / sizeof SIZES[0]; s++) {
                put("start");
                value("static", at);
                value("grow", (DWORD)GROWS[g]);
                value("size", (DWORD)SIZES[s]);
                put(" ");
                for (count = -1; count <= 40; count++) {
                    if (at != 0 && SIZES[s] * count < 0) {
                        put("x");
                    } else {
                        put(FDSA_Initialize(SIZES[s], GROWS[g], &array, at ? wide : NULL, count) ? "1" : "0");
                    }
                }
                put("\r\n");
            }
        }
    }
}

static void search(int count, int key) {
    static const int KEYS[] = {5, 7, 5, -1, 0};
    static const int VALUES[] = {50, 70, 51, 9, 90};
    int answer;
    SetLastError(MARK);
    answer = SHSearchMapInt(KEYS, VALUES, count, key);
    put("search");
    value("count", (DWORD)count);
    value("key", (DWORD)key);
    ends((DWORD)answer);
}

static U *const KEEP = (U *)(void *)items;

static void duplicated(const char *name, LONG answer, U *copy) {
    DWORD error = GetLastError();
    DWORD i = 0;
    put(name);
    put(copy == NULL ? " copy=0" : copy == KEEP ? " copy=kept" : " copy=new");
    value("answer", (DWORD)answer);
    value("error", error);
    put(" text=");
    if (copy != NULL && copy != KEEP) {
        do {
            put_hex(copy[i]);
            put(",");
            i++;
        } while (copy[i - 1] != 0);
        CoTaskMemFree(copy);
    }
    put("\r\n");
}

static void duplicate(void) {
    static const char *const TEXTS[] = {NULL, "", "a", "ab\\c", "\x83\x5C\xE9", "\x83", "a\x80"};
    static const U WIDES[][4] = {{0}, {'a', 0}, {0x30BD, 0xD835, 0xFFFF, 0}};
    DWORD i;
    for (i = 0; i < sizeof TEXTS / sizeof TEXTS[0]; i++) {
        U *copy = KEEP;
        LONG answer;
        SetLastError(MARK);
        answer = SHStrDupA(TEXTS[i], &copy);
        duplicated("dup.a", answer, copy);
    }
    for (i = 0; i < 4; i++) {
        U *copy = KEEP;
        LONG answer;
        SetLastError(MARK);
        answer = SHStrDupW(i == 3 ? NULL : WIDES[i], &copy);
        duplicated("dup.w", answer, copy);
    }
}

static void shared(void) {
    static const unsigned char DATA[5] = {1, 2, 3, 4, 5};
    DWORD self = GetCurrentProcessId();
    DWORD sizes[] = {5, 0, 5000};
    DWORD i;
    HANDLE kept;
    for (i = 0; i < 4; i++) {
        DWORD size = i == 3 ? 5 : sizes[i];
        HANDLE handle;
        unsigned char *first;
        unsigned char *second;
        SetLastError(MARK);
        handle = SHAllocShared(size == 5 && i != 3 ? DATA : NULL, size, self);
        put("shared");
        value("size", size);
        value("data", size == 5 && i != 3);
        ends(handle != NULL);
        if (handle == NULL) {
            continue;
        }
        SetLastError(MARK);
        first = SHLockShared(handle, self);
        put(" lock");
        value("aligned", ((unsigned long long)first & 7u) == 0);
        ends(first != NULL);
        SetLastError(MARK);
        second = SHLockShared(handle, self);
        put(" again");
        value("same", first == second);
        ends(second != NULL);
        if (first != NULL && second != NULL) {
            put(" bytes=");
            bytes(first, size < 8 ? size : 8);
            if (size != 0) {
                first[1] = 0x77;
            }
            put(" other=");
            bytes(second, size < 8 ? size : 8);
            put("\r\n");
        }
        SetLastError(MARK);
        put(" unlock");
        ends((DWORD)SHUnlockShared(second));
        SetLastError(MARK);
        put(" free");
        ends((DWORD)SHFreeShared(handle, self));
    }
    kept = SHAllocShared(DATA, 5, self);
    SetLastError(MARK);
    put("shared.nowhere");
    ends(SHAllocShared(DATA, 5, 0) != NULL);
    SetLastError(MARK);
    put("shared.lock.nowhere");
    ends(SHLockShared(kept, 0) != NULL);
    SetLastError(MARK);
    put("shared.lock.null");
    ends(SHLockShared(NULL, self) != NULL);
    SetLastError(MARK);
    put("shared.free.null");
    ends((DWORD)SHFreeShared(NULL, self));
    SetLastError(MARK);
    put("shared.free.nowhere");
    ends((DWORD)SHFreeShared(kept, 0));
    SetLastError(MARK);
    put("shared.free");
    ends((DWORD)SHFreeShared(kept, self));
}

static void version(const char *dll, DWORD size) {
    typedef LONG(WINAPI * GetVersion)(DWORD *info);
    static DWORD info[10];
    GetVersion get = (GetVersion)GetProcAddress(LoadLibraryA(dll), "DllGetVersion");
    LONG answer;
    DWORD i;
    for (i = 0; i < 10; i++) {
        info[i] = 0xCCCCCCCCu;
    }
    info[0] = size;
    SetLastError(MARK);
    answer = get(info);
    put(dll);
    value("size", size);
    ends((DWORD)answer);
    put(" ");
    for (i = 0; i < 10; i++) {
        put(" ");
        put_hex(info[i]);
    }
    put("\r\n");
}

void entry(void) {
    static const DWORD SIZES[] = {20, 32, 0, 19, 21, 31, 33, 40};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("shlmisc: start\r\n");
    search(5, 5);
    search(5, 7);
    search(5, -1);
    search(5, 8);
    search(4, 0);
    search(0, 5);
    search(-1, 5);
    fdsa();
    starts();
    for (i = 0; i <= 140; i++) {
        BOOL answer;
        DWORD id = i <= 64 ? i : i <= 129 ? i - 65 : 1u << (i - 109);
        SetLastError(MARK);
        answer = IsOS(id);
        put("isos");
        value("id", id);
        ends((DWORD)answer);
    }
    duplicate();
    shared();
    for (i = 0; i < sizeof SIZES / sizeof SIZES[0]; i++) {
        version("shlwapi.dll", SIZES[i]);
        version("comctl32.dll", SIZES[i]);
    }
    put("shlmisc: end\r\n");
    ExitProcess(42);
}
