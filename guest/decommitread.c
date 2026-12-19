/*
 * 確定を戻した頁を読む縦断シナリオ: 同じ関数で何度も読んだ頁 (翻訳したブロックが速い経路の表に載せた頁) の
 * 確定を VirtualFree (MEM_DECOMMIT) で戻すと、同じ関数の次の読み出しは access violation になり、ハンドラの
 * 無いプロセスはその番号 (STATUS_ACCESS_VIOLATION) で終わる。後ろの行は書かれない。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

#define MEM_DECOMMIT 0x4000u
#define ROUNDS 2000u
#define WORDS 1024u

static __attribute__((noinline)) DWORD sum(volatile DWORD *page) {
    DWORD total = 0;
    DWORD i;
    for (i = 0; i < WORDS; i += 4u) {
        total += page[i];
    }
    return total;
}

void entry(void) {
    volatile DWORD *page;
    DWORD i;
    DWORD total = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    page = (volatile DWORD *)VirtualAlloc(NULL, 0x1000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
    line("alloc.ok", page != NULL);
    for (i = 0; i < WORDS; i++) {
        page[i] = i;
    }
    for (i = 0; i < ROUNDS; i++) {
        total += sum(page);
    }
    line("sum", total);
    line("decommit", (DWORD)VirtualFree((LPVOID)page, 0x1000, MEM_DECOMMIT));
    line("after", sum(page));
    ExitProcess(42);
}
