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
IMPORT LPVOID WINAPI LocalReAlloc(LPVOID block, SIZE_T size, DWORD flags);
IMPORT SIZE_T WINAPI LocalSize(LPVOID block);
IMPORT SIZE_T WINAPI GlobalSize(LPVOID block);

#define MARK 1234u
#define NO_SERIALIZE 1u
/* 低断片化ヒープ (16 KiB までの大きさを錠なしで扱う) に入らない大きさ。 */
#define BIG 20000u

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
static LPVOID prepared;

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
        LocalAlloc(0, BIG);
        break;
    case 10:
        GlobalAlloc(0, BIG);
        break;
    case 12:
        LocalFree(prepared);
        break;
    case 13:
        GlobalFree(prepared);
        break;
    case 14:
        LocalReAlloc(prepared, 2 * BIG, 2);
        break;
    case 15:
        GlobalReAlloc(prepared, 2 * BIG, 2);
        break;
    case 16:
        LocalSize(prepared);
        break;
    case 17:
        GlobalSize(prepared);
        break;
    case 18:
        HeapSize(shared, 0, prepared);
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
    prepared = what >= 13 && (what & 1) != 0 ? GlobalAlloc(0, BIG) : LocalAlloc(0, BIG);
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

/* 名前を付けたブロック (b は解放したもの)。 */
static LPVOID named_a;
static LPVOID named_b;
static LPVOID named_c;

/* 見出しと区画の中の詰め方はヒープの作りで違うので書かず、どの実装でも同じになる欄だけを書く: 領域の番地と予約の長さ、
 * 使っているブロック、a と c の間 (解放した b の所) の空いた範囲、確定していない範囲の終わり。 */
static void entry_line(HANDLE heap, const ENTRY *entry) {
    SIZE_T base = (SIZE_T)heap;
    if (entry->flags & 1) {
        put("region flags=");
        put_hex(entry->flags);
        put(" index=");
        put_hex(entry->region);
        put(" at=");
        put_hex((DWORD)((SIZE_T)entry->data - base));
        put(" reserved=");
        put_hex(entry->rest[0] + entry->rest[1]);
        put(" last=");
        put_hex(entry->rest[3] - (DWORD)base);
        put("\r\n");
    } else if (entry->flags & 2) {
        put("uncommitted flags=");
        put_hex(entry->flags);
        put(" end=");
        put_hex((DWORD)((SIZE_T)entry->data - base) + entry->size);
        put("\r\n");
    } else if (entry->flags != 0) {
        put("busy flags=");
        put_hex(entry->flags);
        put(" size=");
        put_hex(entry->size);
        put(" region=");
        put_hex(entry->region);
        put(entry->data == named_a ? " a" : entry->data == named_c ? " c" : " other");
        put("\r\n");
    } else if (named_b != NULL && (SIZE_T)entry->data > (SIZE_T)named_a && (SIZE_T)entry->data < (SIZE_T)named_c) {
        put("free.between\r\n");
    }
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
    blocks("local.free", GetProcessHeap(), 12);
    blocks("global.free", GetProcessHeap(), 13);
    blocks("local.realloc", GetProcessHeap(), 14);
    blocks("global.realloc", GetProcessHeap(), 15);
    blocks("local.size", GetProcessHeap(), 16);
    blocks("global.size", GetProcessHeap(), 17);
    blocks("process.size", GetProcessHeap(), 18);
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
    named_a = HeapAlloc(heap, 0, 100);
    named_b = HeapAlloc(heap, 0, 200);
    named_c = HeapAlloc(heap, 0, 300);
    HeapFree(heap, 0, named_b);
    walk("three", heap);
    put("heaplock: end\r\n");
    ExitProcess(42);
}
