/*
 * 単方向の並び (kernel32 の InitializeSListHead・InterlockedPushEntrySList・InterlockedPopEntrySList・
 * InterlockedFlushSList・QueryDepthSList) の縦断シナリオ。体験版 35b2 (Unity 5.6) の本体が使う。
 *
 * 頭の 8 バイトを 0xCC で埋めてから始め、操作のたびに頭の二つの語 (先頭の要素は番号で、残りはそのまま)・戻り値の要素の番号・
 * 最後のエラー (前に 1234) と、入れた要素の次の要素の番号を書く。要素の番号は 0 (NULL)、1 から 4。
 */
#include "out.h"

typedef struct Entry {
    struct Entry *next;
    DWORD body;
} Entry;

typedef struct __attribute__((aligned(8))) {
    Entry *next;
    DWORD rest;
} Head;

IMPORT void WINAPI InitializeSListHead(Head *head);
IMPORT Entry *WINAPI InterlockedPushEntrySList(Head *head, Entry *entry);
IMPORT Entry *WINAPI InterlockedPopEntrySList(Head *head);
IMPORT Entry *WINAPI InterlockedFlushSList(Head *head);
IMPORT unsigned short WINAPI QueryDepthSList(Head *head);

#define MARK 1234u

static Head list;
static Entry entries[4] __attribute__((aligned(8)));

static DWORD number(const Entry *entry) {
    DWORD i;
    if (entry == NULL) {
        return 0;
    }
    for (i = 0; i < 4; i++) {
        if (entry == &entries[i]) {
            return i + 1;
        }
    }
    return 0xFFFFFFFFu;
}

static void show(const char *name, const Entry *got) {
    DWORD error = GetLastError();
    put(name);
    put(" got=");
    put_hex(number(got));
    put(" error=");
    put_hex(error);
    put(" first=");
    put_hex(number(list.next));
    put(" rest=");
    put_hex(list.rest);
    put(" depth=");
    put_hex(QueryDepthSList(&list));
    put("\r\n");
}

static void push(const char *name, DWORD which) {
    Entry *before;
    entries[which].next = (Entry *)0xCCCCCCCCu;
    entries[which].body = which;
    SetLastError(MARK);
    before = InterlockedPushEntrySList(&list, &entries[which]);
    show(name, before);
    line("  next", number(entries[which].next));
}

static void pop(const char *name) {
    Entry *got;
    SetLastError(MARK);
    got = InterlockedPopEntrySList(&list);
    show(name, got);
    if (got != NULL) {
        line("  next", number(got->next));
    }
}

void entry(void) {
    Entry *got;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("slist: start\r\n");
    list.next = (Entry *)0xCCCCCCCCu;
    list.rest = 0xCCCCCCCCu;
    SetLastError(MARK);
    InitializeSListHead(&list);
    show("init", NULL);
    pop("pop.empty");
    push("push.1", 0);
    push("push.2", 1);
    push("push.3", 2);
    pop("pop.3");
    push("push.4", 3);
    SetLastError(MARK);
    got = InterlockedFlushSList(&list);
    show("flush", got);
    SetLastError(MARK);
    got = InterlockedFlushSList(&list);
    show("flush.empty", got);
    push("push.again", 0);
    pop("pop.last");
    pop("pop.none");
    line("body.1", entries[0].body);
    line("body.4", entries[3].body);
    put("slist: end\r\n");
    ExitProcess(42);
}
