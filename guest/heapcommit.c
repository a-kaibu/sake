/*
 * HeapCreate のヒープの予約と確定 (kernel32 の HeapCreate・HeapAlloc と VirtualQuery):
 * ヒープの区画のうち、作った直後と、大きなブロックを取った後に確定している長さと予約だけの長さを問う。
 * 区画の先頭 (ハンドル) から続く領域を順に二つ問い、状態 (MEM_COMMIT・MEM_RESERVE・MEM_FREE) と
 * 長さを書く。アドレスそのものは書かない。
 * 行: <場合>.<n>.state=<状態>、<場合>.<n>.size=<長さ>、<場合>.<n>.same=<同じ確保か>。
 */
#include "out.h"

typedef struct {
    DWORD base;
    DWORD allocation;
    DWORD allocation_protect;
    DWORD size;
    DWORD state;
    DWORD protect;
    DWORD type;
} Info;

IMPORT DWORD WINAPI VirtualQuery(const void *address, Info *info, DWORD length);
IMPORT HANDLE WINAPI HeapCreate(DWORD options, DWORD initial, DWORD maximum);
IMPORT LPVOID WINAPI HeapAlloc(HANDLE heap, DWORD flags, DWORD bytes);
IMPORT BOOL WINAPI HeapDestroy(HANDLE heap);

static void field(const char *name, DWORD index, const char *what, DWORD value) {
    put(name);
    put(".");
    put_hex(index);
    put(".");
    put(what);
    put("=");
    put_hex(value);
    put("\r\n");
}

/* ヒープ `heap` の区画の先頭から続く領域を二つ問うて書く。 */
static void regions(const char *name, HANDLE heap) {
    DWORD at = (DWORD)heap;
    DWORD index;
    for (index = 0; index < 2u; index++) {
        Info info;
        if (VirtualQuery((const void *)at, &info, sizeof(info)) != sizeof(info)) {
            field(name, index, "query", 0);
            return;
        }
        field(name, index, "state", info.state);
        field(name, index, "size", info.state == 0x10000u ? 0 : info.size);
        field(name, index, "same", info.allocation == (DWORD)heap);
        at = info.base + info.size;
    }
}

/* HeapCreate(0, `initial`, `maximum`) の区画を、作った直後と `bytes` のブロックを取った後に問う。 */
static void scenario(const char *name, DWORD initial, DWORD maximum, DWORD bytes) {
    HANDLE heap = HeapCreate(0, initial, maximum);
    char after[32];
    DWORD i = 0;
    line(name, heap != NULL);
    regions(name, heap);
    while (name[i] != 0 && i < 20u) {
        after[i] = name[i];
        i++;
    }
    after[i++] = '.';
    after[i++] = 'a';
    after[i++] = 'f';
    after[i++] = 't';
    after[i++] = 'e';
    after[i++] = 'r';
    after[i] = 0;
    line(after, HeapAlloc(heap, 0, bytes) != NULL);
    regions(after, heap);
    HeapDestroy(heap);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("heapcommit: start\r\n");
    scenario("grow0", 0, 0, 0x30000u);
    scenario("grow64k", 0x10000u, 0, 0x30000u);
    scenario("grow3m", 0x300000u, 0, 0x1000u);
    scenario("fixed", 0x3000u, 0x40000u, 0x20000u);
    put("heapcommit: exit\r\n");
    ExitProcess(42);
}
