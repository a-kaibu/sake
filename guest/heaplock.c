/*
 * HeapLock・HeapUnlock・HeapWalk の縦断シナリオ。錠を持つ間、他のスレッドのどのヒープの関数が待つかと、
 * HeapWalk が使っているブロックをどう並べるかを見る。
 * 各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef unsigned char BYTE;
typedef unsigned short WORD;

typedef struct {
    LPVOID data;
    DWORD size;
    BYTE overhead;
    BYTE region;
    WORD flags;
    DWORD rest[4];
} ENTRY;

IMPORT HANDLE WINAPI GetProcessHeap(void);
IMPORT HANDLE WINAPI HeapCreate(DWORD options, SIZE_T initial, SIZE_T maximum);
IMPORT BOOL WINAPI HeapDestroy(HANDLE heap);
IMPORT LPVOID WINAPI HeapAlloc(HANDLE heap, DWORD flags, SIZE_T size);
IMPORT LPVOID WINAPI HeapReAlloc(HANDLE heap, DWORD flags, LPVOID block, SIZE_T size);
IMPORT SIZE_T WINAPI HeapSize(HANDLE heap, DWORD flags, const void *block);
IMPORT BOOL WINAPI HeapValidate(HANDLE heap, DWORD flags, const void *block);
IMPORT BOOL WINAPI HeapFree(HANDLE heap, DWORD flags, LPVOID block);
IMPORT SIZE_T WINAPI HeapCompact(HANDLE heap, DWORD flags);
IMPORT BOOL WINAPI HeapLock(HANDLE heap);
IMPORT BOOL WINAPI HeapUnlock(HANDLE heap);
IMPORT BOOL WINAPI HeapWalk(HANDLE heap, ENTRY *entry);
IMPORT LPVOID WINAPI LocalAlloc(DWORD flags, SIZE_T size);
IMPORT LPVOID WINAPI LocalFree(LPVOID block);
IMPORT LPVOID WINAPI GlobalAlloc(DWORD flags, SIZE_T size);
IMPORT LPVOID WINAPI GlobalReAlloc(LPVOID block, SIZE_T size, DWORD flags);
IMPORT LPVOID WINAPI GlobalFree(LPVOID block);

#define MARK 1234u
#define NO_SERIALIZE 1u

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put(" ");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

#define CALL(name, call)            \
    do {                            \
        DWORD value_;               \
        SetLastError(MARK);         \
        value_ = (DWORD)(call);     \
        result(name, value_);       \
    } while (0)

static HANDLE shared;
static HANDLE done;
static LPVOID kept;
static volatile int operation;

static DWORD WINAPI other(LPVOID unused) {
    ENTRY entry;
    (void)unused;
    switch (operation) {
    case 0:
        HeapAlloc(shared, 0, 16);
        break;
    case 1:
        HeapSize(shared, 0, kept);
        break;
    case 2:
        HeapValidate(shared, 0, kept);
        break;
    case 3:
        HeapCompact(shared, 0);
        break;
    case 4:
        entry.data = NULL;
        HeapWalk(shared, &entry);
        break;
    case 5:
        HeapLock(shared);
        HeapUnlock(shared);
        break;
    case 6:
        HeapAlloc(shared, NO_SERIALIZE, 16);
        break;
    case 7:
        HeapFree(shared, 0, HeapAlloc(shared, NO_SERIALIZE, 16));
        break;
    case 8:
        HeapReAlloc(shared, 0, kept, 64);
        break;
    case 9:
        LocalFree(LocalAlloc(0, 16));
        break;
    case 10:
        GlobalFree(GlobalAlloc(0, 16));
        break;
    case 11:
        HeapFree(shared, NO_SERIALIZE, HeapAlloc(shared, NO_SERIALIZE, 16));
        HeapValidate(shared, NO_SERIALIZE, NULL);
        HeapCompact(shared, NO_SERIALIZE);
        HeapFree(shared, NO_SERIALIZE, HeapReAlloc(shared, NO_SERIALIZE, HeapAlloc(shared, NO_SERIALIZE, 16), 64));
        break;
    default:
        break;
    }
    SetEvent(done);
    return 0;
}

static void blocks(const char *name, HANDLE heap, int what) {
    HANDLE thread;
    DWORD first;
    DWORD second;
    shared = heap;
    operation = what;
    done = CreateEventA(NULL, TRUE, FALSE, NULL);
    HeapLock(heap);
    thread = CreateThread(NULL, 0, other, NULL, 0, NULL);
    first = WaitForSingleObject(done, 300);
    HeapUnlock(heap);
    second = WaitForSingleObject(done, INFINITE);
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
    CloseHandle(done);
    put(name);
    put(" held=");
    put_hex(first);
    put(" released=");
    put_hex(second);
    put("\r\n");
}

static void entry_line(HANDLE heap, const ENTRY *entry) {
    put("entry flags=");
    put_hex(entry->flags);
    put(" size=");
    put_hex(entry->size);
    put(" overhead=");
    put_hex(entry->overhead);
    put(" region=");
    put_hex(entry->region);
    put(" at=");
    put_hex((DWORD)((SIZE_T)entry->data - (SIZE_T)heap));
    if (entry->flags & 1) {
        put(" committed=");
        put_hex(entry->rest[0]);
        put(" uncommitted=");
        put_hex(entry->rest[1]);
        put(" first=");
        put_hex(entry->rest[2] - (DWORD)(SIZE_T)heap);
        put(" last=");
        put_hex(entry->rest[3] - (DWORD)(SIZE_T)heap);
    }
    put("\r\n");
}

static void walk(const char *name, HANDLE heap) {
    ENTRY entry;
    int i;
    BOOL more;
    DWORD error;
    put(name);
    put("\r\n");
    entry.data = NULL;
    for (i = 0; i < 64; i++) {
        SetLastError(MARK);
        more = HeapWalk(heap, &entry);
        error = GetLastError();
        if (!more) {
            put("end error=");
            put_hex(error);
            put("\r\n");
            break;
        }
        entry_line(heap, &entry);
    }
}

__declspec(noreturn) void entry(void) {
    HANDLE heap;
    HANDLE raw;
    LPVOID a;
    LPVOID b;
    LPVOID c;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("heaplock: start\r\n");

    heap = HeapCreate(0, 0, 0);
    CALL("lock", HeapLock(heap));
    CALL("lock.again", HeapLock(heap));
    CALL("alloc.owner", HeapAlloc(heap, 0, 16) != NULL);
    CALL("unlock", HeapUnlock(heap));
    CALL("unlock.again", HeapUnlock(heap));
    CALL("process.lock", HeapLock(GetProcessHeap()));
    CALL("process.unlock", HeapUnlock(GetProcessHeap()));
    raw = HeapCreate(NO_SERIALIZE, 0, 0);
    CALL("raw.lock", HeapLock(raw));
    CALL("raw.unlock", HeapUnlock(raw));

    kept = HeapAlloc(heap, 0, 32);
    blocks("alloc", heap, 0);
    blocks("size", heap, 1);
    blocks("validate", heap, 2);
    blocks("compact", heap, 3);
    blocks("walk", heap, 4);
    blocks("lock", heap, 5);
    blocks("alloc.raw", heap, 6);
    blocks("free.raw.alloc", heap, 7);
    blocks("realloc", heap, 8);
    kept = HeapAlloc(GetProcessHeap(), 0, 32);
    blocks("process.alloc", GetProcessHeap(), 0);

    blocks("local", GetProcessHeap(), 9);
    blocks("global", GetProcessHeap(), 10);
    blocks("flags.raw", heap, 11);
    blocks("made.raw", raw, 0);

    /* 二回入ったら、二回出るまで他のスレッドは待つ。 */
    shared = heap;
    operation = 0;
    done = CreateEventA(NULL, TRUE, FALSE, NULL);
    HeapLock(heap);
    HeapLock(heap);
    {
        HANDLE thread = CreateThread(NULL, 0, other, NULL, 0, NULL);
        line("depth.two", WaitForSingleObject(done, 300));
        HeapUnlock(heap);
        line("depth.one", WaitForSingleObject(done, 300));
        HeapUnlock(heap);
        line("depth.none", WaitForSingleObject(done, INFINITE));
        WaitForSingleObject(thread, INFINITE);
        CloseHandle(thread);
        CloseHandle(done);
    }
    HeapLock(raw);
    CALL("destroy.locked", HeapDestroy(raw));
    raw = HeapCreate(NO_SERIALIZE, 0, 0);

    heap = HeapCreate(0, 0, 0x10000);
    walk("fresh", heap);
    a = HeapAlloc(heap, 0, 100);
    b = HeapAlloc(heap, 0, 200);
    c = HeapAlloc(heap, 0, 300);
    HeapFree(heap, 0, b);
    put("a=");
    put_hex((DWORD)((SIZE_T)a - (SIZE_T)heap));
    put(" b=");
    put_hex((DWORD)((SIZE_T)b - (SIZE_T)heap));
    put(" c=");
    put_hex((DWORD)((SIZE_T)c - (SIZE_T)heap));
    put("\r\n");
    walk("three", heap);
    walk("raw", raw);

    put("heaplock: end\r\n");
    ExitProcess(0);
}
