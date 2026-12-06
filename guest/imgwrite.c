/*
 * 実行ファイルのイメージの書き込める節を問う縦断シナリオ (kernel32 の VirtualQuery):
 *
 * - 初期値のあるデータ (.data) と 0 で始まるデータ (.bss) のページは、書くまで PAGE_WRITECOPY か。
 * - ゲストが書いたページ、同じ値を書き戻したページ、関数 (GetModuleFileNameA) が書いたページは
 *   その後 PAGE_READWRITE か。
 * - 並び (RegionSize) は、書いたページと書いていないページの境で切れるか。
 *
 * 問うページは 4096 バイトに揃えた配列の中だけにする (配列の中には再配置の要る値が無い)。配列の
 * 最後のページは最初に書いておき、書いていないページの並びがそこで切れるようにする。先頭はそのページと
 * の差、確保の先頭はイメージの基底との差を書く。各行の前に最後のエラーを 1234 にする。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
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
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT DWORD WINAPI GetModuleFileNameA(HANDLE module, char *name, DWORD size);

#define MARK 1234u
#define PAGE 4096u

/* 初期値のあるデータ: 0 は .data に置かせるための値。 */
__attribute__((aligned(4096))) static char data_pages[6 * PAGE] = {1};
/* 0 で始まるデータ。 */
__attribute__((aligned(4096))) static char zero_pages[3 * PAGE];

static void field(const char *name, const char *what, DWORD value) {
    put(name);
    put(".");
    put(what);
    put("=");
    put_hex(value);
    put("\r\n");
}

static void query(const char *name, const char *at) {
    DWORD module = (DWORD)GetModuleHandleA(NULL);
    Info info;
    DWORD got;
    SetLastError(MARK);
    got = VirtualQuery(at, &info, sizeof info);
    field(name, "ret", got);
    field(name, "error", GetLastError());
    if (got == 0) {
        return;
    }
    field(name, "base", info.base - (DWORD)at);
    field(name, "allocation", info.allocation - module);
    field(name, "allocation_protect", info.allocation_protect);
    field(name, "size", info.size);
    field(name, "state", info.state);
    field(name, "protect", info.protect);
    field(name, "type", info.type);
}

static void poke(char *at, char value) {
    *(volatile char *)at = value;
}

void entry(void) {
    volatile char *same;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("imgwrite: start\r\n");
    poke(&data_pages[5 * PAGE], 2);
    poke(&zero_pages[2 * PAGE], 2);
    query("data.before", &data_pages[0]);
    query("data.before_middle", &data_pages[2 * PAGE + 100]);
    query("zero.before", &zero_pages[0]);
    query("data.guard", &data_pages[5 * PAGE]);

    poke(&data_pages[1 * PAGE + 7], 3);
    same = &data_pages[4 * PAGE];
    *same = *same;
    SetLastError(MARK);
    line("api.len", GetModuleFileNameA(NULL, &data_pages[3 * PAGE], 8) != 0);
    poke(&zero_pages[1 * PAGE + 4095], 4);

    query("data.untouched", &data_pages[0]);
    query("data.written", &data_pages[1 * PAGE]);
    query("data.between", &data_pages[2 * PAGE]);
    query("data.by_api", &data_pages[3 * PAGE]);
    query("data.same_value", &data_pages[4 * PAGE]);
    query("zero.untouched", &zero_pages[0]);
    query("zero.written", &zero_pages[1 * PAGE]);
    put("imgwrite: exit\r\n");
    ExitProcess(42);
}
