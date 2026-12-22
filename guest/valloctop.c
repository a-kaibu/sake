/*
 * 上から取る確保の縦断シナリオ (kernel32 の VirtualAlloc の MEM_TOP_DOWN)。体験版 47d8 (BGI) は 96 MiB を
 * MEM_COMMIT | MEM_TOP_DOWN で取る。番地は実行ごとに変わるので、上下の順と領域の欄だけを書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef struct {
    DWORD base;
    DWORD allocation_base;
    DWORD allocation_protect;
    DWORD size;
    DWORD state;
    DWORD protect;
    DWORD type;
} REGION;

IMPORT SIZE_T WINAPI VirtualQuery(const void *address, REGION *region, SIZE_T size);

#define MARK 1234u
#define MEM_TOP_DOWN 0x100000u

static DWORD ask(const char *name, DWORD at, DWORD size, DWORD type) {
    DWORD got;
    DWORD error;
    REGION region;
    SetLastError(MARK);
    got = (DWORD)VirtualAlloc((LPVOID)at, size, type, PAGE_READWRITE);
    error = GetLastError();
    put(name);
    put(" made=");
    put_hex(got != 0);
    put(" error=");
    put_hex(error);
    if (got != 0) {
        VirtualQuery((const void *)got, &region, sizeof(region));
        put(" aligned=");
        put_hex((got & 0xFFFFu) == 0);
        put(" at_asked=");
        put_hex(got == at);
        put(" own_base=");
        put_hex(region.allocation_base == got);
        put(" size=");
        put_hex(region.size);
        put(" state=");
        put_hex(region.state);
        put(" protect=");
        put_hex(region.protect);
        put(" allocated=");
        put_hex(region.allocation_protect);
        put(" type=");
        put_hex(region.type);
        if (region.state == MEM_COMMIT) {
            volatile DWORD *words = (volatile DWORD *)got;
            put(" zero=");
            put_hex((words[0] | words[size / 4u - 1u]) == 0);
        }
    }
    put("\r\n");
    return got;
}

void entry(void) {
    DWORD bottom, top, second, reserved;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("valloctop: start\r\n");
    bottom = ask("bottom", 0, 0x100000u, MEM_COMMIT | MEM_RESERVE);
    top = ask("top", 0, 0x100000u, MEM_COMMIT | MEM_RESERVE | MEM_TOP_DOWN);
    second = ask("second", 0, 0x100000u, MEM_COMMIT | MEM_RESERVE | MEM_TOP_DOWN);
    line("top.above_bottom", top > bottom);
    line("second.below_top", second < top);
    line("second.above_bottom", second > bottom);
    ask("commit_only", 0, 0x6000000u, MEM_COMMIT | MEM_TOP_DOWN);
    reserved = ask("reserve", 0, 0x30000u, MEM_RESERVE | MEM_TOP_DOWN);
    ask("reserve.commit", reserved + 0x10000u, 0x1000u, MEM_COMMIT | MEM_TOP_DOWN);
    line("reserve.free", (DWORD)VirtualFree((LPVOID)reserved, 0, MEM_RELEASE));
    line("top.free", (DWORD)VirtualFree((LPVOID)top, 0, MEM_RELEASE));
    line("top.again_same", ask("again", 0, 0x100000u, MEM_COMMIT | MEM_RESERVE | MEM_TOP_DOWN) == top);
    line("bottom.free", (DWORD)VirtualFree((LPVOID)bottom, 0, MEM_RELEASE));
    ask("at", bottom, 0x10000u, MEM_COMMIT | MEM_RESERVE | MEM_TOP_DOWN);
    ask("top_down_only", 0, 0x10000u, MEM_TOP_DOWN);
    put("valloctop: exit\r\n");
    ExitProcess(42);
}
