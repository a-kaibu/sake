/*
 * Global と Local のメモリの縦断シナリオ (kernel32 の GlobalAlloc・GlobalReAlloc・GlobalLock・
 * GlobalUnlock・GlobalHandle・GlobalSize・GlobalFlags・GlobalFree と、Local の同じ組):
 *
 * - 動かせるブロック: 手 (8 で割って 4 余る値) の指す語が中身の指し先、その前の語が旗。鍵の数、
 *   伸長 (中身を保ち、GMEM_ZEROINIT なら伸びた所を 0 にする)、捨てる (大きさ 0)、捨てたブロックの鍵、
 *   捨てられる印 (GMEM_MODIFY で付け外す)、DDE の共有の印、鍵の数の上限。
 * - 固定のブロック: 指し先そのもの。鍵・鍵外し (Global は TRUE、Local は FALSE と ERROR_NOT_LOCKED)、
 *   縮める、GMEM_MOVEABLE で動かして伸ばす、大きさ 0。
 * - NULL の手。
 *
 * 各行の前に最後のエラーを 1234 にし、値と最後のエラーを書く。アドレスは書かず、比べた結果だけを書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned char BYTE;

IMPORT HANDLE WINAPI GlobalAlloc(DWORD flags, DWORD bytes);
IMPORT HANDLE WINAPI GlobalReAlloc(HANDLE memory, DWORD bytes, DWORD flags);
IMPORT LPVOID WINAPI GlobalLock(HANDLE memory);
IMPORT BOOL WINAPI GlobalUnlock(HANDLE memory);
IMPORT HANDLE WINAPI GlobalHandle(const void *pointer);
IMPORT DWORD WINAPI GlobalSize(HANDLE memory);
IMPORT DWORD WINAPI GlobalFlags(HANDLE memory);
IMPORT HANDLE WINAPI GlobalFree(HANDLE memory);
IMPORT HANDLE WINAPI LocalAlloc(DWORD flags, DWORD bytes);
IMPORT HANDLE WINAPI LocalReAlloc(HANDLE memory, DWORD bytes, DWORD flags);
IMPORT LPVOID WINAPI LocalLock(HANDLE memory);
IMPORT BOOL WINAPI LocalUnlock(HANDLE memory);
IMPORT HANDLE WINAPI LocalHandle(const void *pointer);
IMPORT DWORD WINAPI LocalSize(HANDLE memory);
IMPORT DWORD WINAPI LocalFlags(HANDLE memory);
IMPORT HANDLE WINAPI LocalFree(HANDLE memory);

#define MARK 1234u
#define GMEM_FIXED 0x0000u
#define GMEM_MOVEABLE 0x0002u
#define GMEM_ZEROINIT 0x0040u
#define GMEM_MODIFY 0x0080u
#define GMEM_DISCARDABLE 0x0100u
#define GMEM_DDESHARE 0x2000u
#define LMEM_FIXED 0x0000u
#define LMEM_MOVEABLE 0x0002u
#define LMEM_ZEROINIT 0x0040u
#define LMEM_DISCARDABLE 0x0F00u

static DWORD error;

/* 最後のエラーを 1234 にする。 */
static void mark(void) {
    SetLastError(MARK);
}

/* 値と、mark からの最後のエラーを書く。 */
static void result(const char *name, DWORD value) {
    error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

/* 動かせるブロックの手の前の語 (旗)。 */
static DWORD entry_flags(HANDLE handle) {
    return ((const DWORD *)handle)[-1];
}

/* 手の指す語 (中身の指し先)。 */
static DWORD entry_pointer(HANDLE handle) {
    return ((const DWORD *)handle)[0];
}

/* [from, to) が全て value か。 */
static DWORD all(const BYTE *p, DWORD from, DWORD to, BYTE value) {
    DWORD i;
    for (i = from; i < to; i++) {
        if (p[i] != value) {
            return 0;
        }
    }
    return 1;
}

static void moveable(void) {
    HANDLE g;
    BYTE *p;
    DWORD i;
    DWORD count;
    mark();
    g = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, 100);
    result("moveable.alloc", (DWORD)(g != NULL));
    line("moveable.handle_mod8", (DWORD)g & 7u);
    line("moveable.entry", entry_flags(g));
    mark();
    result("moveable.size", GlobalSize(g));
    mark();
    result("moveable.flags", GlobalFlags(g));
    mark();
    p = (BYTE *)GlobalLock(g);
    result("moveable.lock", (DWORD)(p != NULL));
    line("moveable.lock_is_entry", (DWORD)((DWORD)p == entry_pointer(g)));
    line("moveable.locked_entry", entry_flags(g));
    line("moveable.zeroed", all(p, 0, 100, 0));
    mark();
    result("moveable.locked_flags", GlobalFlags(g));
    mark();
    result("moveable.handle_of_pointer", (DWORD)(GlobalHandle(p) == g));
    mark();
    result("moveable.lock_again", (DWORD)(GlobalLock(g) == p));
    mark();
    result("moveable.twice_flags", GlobalFlags(g));
    mark();
    result("moveable.unlock.first", (DWORD)GlobalUnlock(g));
    mark();
    result("moveable.unlock.last", (DWORD)GlobalUnlock(g));
    mark();
    result("moveable.unlock.extra", (DWORD)GlobalUnlock(g));
    for (i = 0; i < 100; i++) {
        p[i] = (BYTE)(i + 1);
    }
    mark();
    result("moveable.grow", (DWORD)(GlobalReAlloc(g, 5000, GMEM_MOVEABLE | GMEM_ZEROINIT) == g));
    mark();
    result("moveable.grow.size", GlobalSize(g));
    p = (BYTE *)GlobalLock(g);
    count = 0;
    for (i = 0; i < 100; i++) {
        count += (DWORD)(p[i] == (BYTE)(i + 1));
    }
    line("moveable.grow.kept", count);
    line("moveable.grow.zeroed", all(p, 100, 5000, 0));
    mark();
    result("moveable.discard_locked", (DWORD)GlobalReAlloc(g, 0, GMEM_MOVEABLE));
    GlobalUnlock(g);
    mark();
    result("moveable.discard", (DWORD)(GlobalReAlloc(g, 0, GMEM_MOVEABLE) == g));
    line("moveable.discarded_entry", entry_flags(g));
    line("moveable.discarded_pointer", entry_pointer(g));
    mark();
    result("moveable.discarded_size", GlobalSize(g));
    mark();
    result("moveable.discarded_flags", GlobalFlags(g));
    mark();
    result("moveable.discarded_lock", (DWORD)GlobalLock(g));
    mark();
    result("moveable.revive", (DWORD)(GlobalReAlloc(g, 20, GMEM_MOVEABLE) == g));
    line("moveable.revived_entry", entry_flags(g));
    mark();
    result("moveable.revived_size", GlobalSize(g));
    mark();
    result("moveable.revived_flags", GlobalFlags(g));
    count = 0;
    for (i = 0; i < 300; i++) {
        GlobalLock(g);
    }
    mark();
    result("moveable.many_flags", GlobalFlags(g));
    line("moveable.many_entry", entry_flags(g));
    while (GlobalUnlock(g)) {
        count++;
    }
    line("moveable.many_unlocks", count);
    line("moveable.many_error", GetLastError());
    GlobalLock(g);
    mark();
    result("moveable.free_locked", (DWORD)GlobalFree(g));
}

static void discardable(void) {
    HANDLE d;
    mark();
    d = GlobalAlloc(GMEM_MOVEABLE | GMEM_DISCARDABLE, 10);
    result("discardable.alloc", (DWORD)(d != NULL));
    line("discardable.entry", entry_flags(d));
    mark();
    result("discardable.flags", GlobalFlags(d));
    mark();
    result("discardable.local_flags", LocalFlags(d));
    mark();
    result("discardable.modify_off", (DWORD)(GlobalReAlloc(d, 0, GMEM_MODIFY) == d));
    line("discardable.off_entry", entry_flags(d));
    mark();
    result("discardable.off_flags", GlobalFlags(d));
    mark();
    result("discardable.off_size", GlobalSize(d));
    mark();
    result("discardable.modify_on", (DWORD)(GlobalReAlloc(d, 0, GMEM_MODIFY | GMEM_DISCARDABLE) == d));
    mark();
    result("discardable.on_flags", GlobalFlags(d));
    mark();
    result("discardable.free", (DWORD)GlobalFree(d));

    mark();
    d = GlobalAlloc(GMEM_MOVEABLE | GMEM_DDESHARE, 0);
    result("ddeshare.alloc", (DWORD)(d != NULL));
    line("ddeshare.entry", entry_flags(d));
    mark();
    result("ddeshare.flags", GlobalFlags(d));
    mark();
    result("ddeshare.local_flags", LocalFlags(d));
    mark();
    result("ddeshare.lock", (DWORD)GlobalLock(d));
    mark();
    result("ddeshare.free", (DWORD)GlobalFree(d));

    mark();
    d = GlobalAlloc(GMEM_MOVEABLE, 0);
    result("empty.alloc", (DWORD)(d != NULL));
    line("empty.entry", entry_flags(d));
    mark();
    result("empty.size", GlobalSize(d));
    mark();
    result("empty.flags", GlobalFlags(d));
    mark();
    result("empty.free", (DWORD)GlobalFree(d));
}

static void fixed(void) {
    HANDLE f;
    HANDLE moved;
    BYTE *p;
    DWORD i;
    DWORD count;
    mark();
    f = GlobalAlloc(GMEM_FIXED, 33);
    result("fixed.alloc", (DWORD)(f != NULL));
    line("fixed.mod8", (DWORD)f & 7u);
    mark();
    result("fixed.lock", (DWORD)(GlobalLock(f) == (LPVOID)f));
    mark();
    result("fixed.size", GlobalSize(f));
    mark();
    result("fixed.flags", GlobalFlags(f));
    mark();
    result("fixed.handle", (DWORD)(GlobalHandle(f) == f));
    mark();
    result("fixed.unlock", (DWORD)GlobalUnlock(f));
    mark();
    result("fixed.local_unlock", (DWORD)LocalUnlock(f));
    mark();
    result("fixed.modify", (DWORD)(GlobalReAlloc(f, 8, GMEM_MODIFY | GMEM_DISCARDABLE) == f));
    mark();
    result("fixed.modify_size", GlobalSize(f));
    mark();
    result("fixed.modify_flags", GlobalFlags(f));
    p = (BYTE *)f;
    for (i = 0; i < 33; i++) {
        p[i] = (BYTE)(0x80 + i);
    }
    mark();
    result("fixed.shrink", (DWORD)(GlobalReAlloc(f, 16, 0) == f));
    mark();
    result("fixed.shrink_size", GlobalSize(f));
    mark();
    moved = GlobalReAlloc(f, 100000, GMEM_MOVEABLE | GMEM_ZEROINIT);
    result("fixed.grow", (DWORD)(moved != NULL));
    mark();
    result("fixed.grow_size", GlobalSize(moved));
    p = (BYTE *)moved;
    count = 0;
    for (i = 0; i < 16; i++) {
        count += (DWORD)(p[i] == (BYTE)(0x80 + i));
    }
    line("fixed.grow_kept", count);
    line("fixed.grow_zeroed", all(p, 16, 100000, 0));
    mark();
    result("fixed.free", (DWORD)GlobalFree(moved));

    mark();
    f = GlobalAlloc(GMEM_FIXED, 0);
    result("fixed.zero_alloc", (DWORD)(f != NULL));
    mark();
    result("fixed.zero_size", GlobalSize(f));
    GlobalFree(f);
    mark();
    f = GlobalAlloc(GMEM_FIXED | GMEM_ZEROINIT, 64);
    result("fixed.zeroinit", all((const BYTE *)f, 0, 64, 0));
    GlobalFree(f);

    mark();
    result("null.free", (DWORD)GlobalFree(NULL));
    mark();
    result("null.handle", (DWORD)GlobalHandle(NULL));
    mark();
    result("null.lock", (DWORD)GlobalLock(NULL));
}

static void local(void) {
    HANDLE l;
    BYTE *p;
    mark();
    l = LocalAlloc(LMEM_FIXED, 0xFF8);
    result("local.fixed.alloc", (DWORD)(l != NULL));
    line("local.fixed.mod8", (DWORD)l & 7u);
    mark();
    result("local.fixed.size", LocalSize(l));
    mark();
    result("local.fixed.lock", (DWORD)(LocalLock(l) == (LPVOID)l));
    mark();
    result("local.fixed.unlock", (DWORD)LocalUnlock(l));
    mark();
    result("local.fixed.flags", LocalFlags(l));
    mark();
    result("local.fixed.handle", (DWORD)(LocalHandle(l) == l));
    mark();
    result("local.fixed.free", (DWORD)LocalFree(l));
    mark();
    l = LocalAlloc(LMEM_FIXED, 0);
    result("local.zero.alloc", (DWORD)(l != NULL));
    mark();
    result("local.zero.size", LocalSize(l));
    LocalFree(l);
    l = LocalAlloc(LMEM_FIXED | LMEM_ZEROINIT, 64);
    line("local.zeroinit", all((const BYTE *)l, 0, 64, 0));
    LocalFree(l);

    mark();
    l = LocalAlloc(LMEM_MOVEABLE | LMEM_ZEROINIT, 10);
    result("local.moveable.alloc", (DWORD)(l != NULL));
    line("local.moveable.mod8", (DWORD)l & 7u);
    line("local.moveable.entry", entry_flags(l));
    mark();
    result("local.moveable.size", LocalSize(l));
    mark();
    result("local.moveable.flags", LocalFlags(l));
    mark();
    p = (BYTE *)LocalLock(l);
    result("local.moveable.lock", (DWORD)(p != NULL));
    mark();
    result("local.moveable.locked_flags", LocalFlags(l));
    mark();
    result("local.moveable.handle", (DWORD)(LocalHandle(p) == l));
    mark();
    result("local.moveable.unlock", (DWORD)LocalUnlock(l));
    mark();
    result("local.moveable.grow", (DWORD)(LocalReAlloc(l, 30, LMEM_MOVEABLE) == l));
    mark();
    result("local.moveable.grow_size", LocalSize(l));
    mark();
    result("local.moveable.free", (DWORD)LocalFree(l));

    mark();
    l = LocalAlloc(LMEM_MOVEABLE | LMEM_DISCARDABLE, 4);
    result("local.discardable.alloc", (DWORD)(l != NULL));
    line("local.discardable.entry", entry_flags(l));
    mark();
    result("local.discardable.flags", LocalFlags(l));
    mark();
    result("local.discardable.global_flags", GlobalFlags(l));
    mark();
    result("local.discardable.unlock", (DWORD)LocalUnlock(l));
    mark();
    result("local.discardable.free", (DWORD)LocalFree(l));
    mark();
    result("local.null.free", (DWORD)LocalFree(NULL));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("globalmem: start\r\n");
    moveable();
    discardable();
    fixed();
    local();
    put("globalmem: exit\r\n");
    ExitProcess(42);
}
