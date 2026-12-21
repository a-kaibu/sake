/*
 * プロセスの一覧の写し (kernel32 の CreateToolhelp32Snapshot・Process32First・Process32Next) の縦断シナリオ。体験版 0b71。
 *
 * TH32CS_SNAPPROCESS の写しを作り、最初 (番号 0 の [System Process])・次 (番号 4 の System)・自分の項目の欄、
 * 書かれない所 (名前の終わりの 0 の後)、終わりとその後の答え、最初へ戻すこと、写しが後から作ったスレッドで
 * 変わらないこと、PROCESSENTRY32 の大きさごとの答え、写しでないハンドル、旗の組、写しのハンドルを待つ・閉じるの
 * 答えを書く。番号・スレッドの数・他のプロセスの名前は実行ごとに違うので、比べた結果だけを出す。
 * 各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

#define MARK 1234u
#define TH32CS_SNAPPROCESS 2u
#define TH32CS_INHERIT 0x80000000u
#define ENTRY_SIZE 296u
#define CREATE_SUSPENDED 4u
#define FILL 0xCCu

typedef struct {
    DWORD size;
    DWORD usage;
    DWORD process;
    DWORD heap;
    DWORD module;
    DWORD threads;
    DWORD parent;
    LONG priority;
    DWORD flags;
    unsigned char name[260];
    unsigned char after[16];
} ENTRY;

IMPORT HANDLE WINAPI CreateToolhelp32Snapshot(DWORD flags, DWORD process);
IMPORT BOOL WINAPI Process32First(HANDLE snapshot, ENTRY *item);
IMPORT BOOL WINAPI Process32Next(HANDLE snapshot, ENTRY *item);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT DWORD WINAPI ResumeThread(HANDLE thread);

static ENTRY item;
static ENTRY last;
static char path[260];

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void answer(const char *label, DWORD result) {
    DWORD error = GetLastError();
    put(label);
    put_value(" result", result);
    put_value(" error", error);
    put("\r\n");
}

static void clear(DWORD size) {
    unsigned char *bytes = (unsigned char *)&item;
    DWORD i;
    for (i = 0; i < sizeof item; i++) {
        *(volatile unsigned char *)&bytes[i] = FILL;
    }
    item.size = size;
    SetLastError(MARK);
}

/* 前と変わったバイトの数 (大きさの欄を除く)。 */
static DWORD changed(void) {
    const unsigned char *bytes = (const unsigned char *)&item;
    DWORD i;
    DWORD count = 0;
    for (i = 4; i < sizeof item; i++) {
        count += bytes[i] != FILL;
    }
    return count;
}

/* 名前の終わりの 0 の後の、0 のバイトと、書かれていないバイトの数。 */
static void tail(const char *label) {
    DWORD i = 0;
    DWORD zeros = 0;
    DWORD kept = 0;
    while (i < 260 && item.name[i] != 0) {
        i++;
    }
    for (i++; i < 260; i++) {
        zeros += item.name[i] == 0;
        kept += item.name[i] == FILL;
    }
    put(label);
    put_value(" zeros", zeros);
    put_value(" kept", kept);
    put_value(" after", item.after[0] == FILL && item.after[15] == FILL);
    put("\r\n");
}

static void show(const char *label) {
    put(label);
    put_value(" size", item.size);
    put_value(" usage", item.usage);
    put_value(" heap", item.heap);
    put_value(" module", item.module);
    put_value(" threads", item.threads != 0);
    put_value(" priority", (DWORD)item.priority);
    put_value(" flags", item.flags);
    put("\r\n");
}

/* 項目を写す。 */
static void copy(ENTRY *to, const ENTRY *from) {
    DWORD i;
    for (i = 0; i < sizeof item; i++) {
        ((volatile unsigned char *)to)[i] = ((const unsigned char *)from)[i];
    }
}

static BOOL same_name(const char *want) {
    DWORD i = 0;
    while (want[i] != 0 && (unsigned char)want[i] == item.name[i]) {
        i++;
    }
    return want[i] == 0 && item.name[i] == 0;
}

static const char *own_name(void) {
    DWORD i;
    DWORD start = 0;
    GetModuleFileNameA(NULL, path, sizeof path);
    for (i = 0; path[i] != 0; i++) {
        if (path[i] == '\\') {
            start = i + 1;
        }
    }
    return &path[start];
}

/* 写しの中の自分の項目を item に残し、見つけた数を返す。 */
static DWORD find_self(HANDLE snapshot, DWORD *total) {
    static ENTRY own;
    DWORD self = GetCurrentProcessId();
    DWORD found = 0;
    BOOL more;
    *total = 0;
    clear(ENTRY_SIZE);
    for (more = Process32First(snapshot, &item); more; more = Process32Next(snapshot, &item)) {
        (*total)++;
        if (item.process == self) {
            found++;
            copy(&own, &item);
        }
        clear(ENTRY_SIZE);
    }
    copy(&item, &own);
    return found;
}

static DWORD WINAPI idle(LPVOID unused) {
    (void)unused;
    return 0;
}

/* 失敗した呼び出しが書いた項目の欄。書かれていなければ 0xcccccccc。 */
static void failed(const char *label) {
    put(label);
    put_value(" size", item.size);
    put_value(" usage", item.usage);
    put_value(" process", item.process);
    put_value(" heap", item.heap);
    put_value(" module", item.module);
    put_value(" threads", item.threads);
    put_value(" parent", item.parent);
    put_value(" priority", (DWORD)item.priority);
    put_value(" flags", item.flags);
    put_value(" name", item.name[0]);
    put("\r\n");
}

/* 項目が last (最後に取り出したもの) と同じか、欄ごとに。 */
static void compared(const char *label) {
    DWORD i = 0;
    while (i < 260 && last.name[i] != 0 && last.name[i] == item.name[i]) {
        i++;
    }
    put(label);
    put_value(" process", item.process == last.process);
    put_value(" threads", item.threads == last.threads);
    put_value(" parent", item.parent == last.parent);
    put_value(" priority", item.priority == last.priority);
    put_value(" name", last.name[i] == item.name[i]);
    put_value(" zero", item.usage == 0 && item.heap == 0 && item.module == 0 && item.flags == 0);
    put("\r\n");
}

static void sized(HANDLE snapshot, const char *label, DWORD size) {
    clear(size);
    answer(label, (DWORD)Process32First(snapshot, &item));
    put_value("  size", item.size);
    put_value(" changed", changed() != 0);
    put("\r\n");
}

static void refused(const char *label, HANDLE handle) {
    put(label);
    put("\r\n");
    clear(ENTRY_SIZE);
    answer("  first", (DWORD)Process32First(handle, &item));
    clear(ENTRY_SIZE);
    answer("  next", (DWORD)Process32Next(handle, &item));
    failed("  fields");
}

static void flagged(const char *label, DWORD flags, DWORD process) {
    HANDLE snapshot;
    DWORD total;
    SetLastError(MARK);
    snapshot = CreateToolhelp32Snapshot(flags, process);
    answer(label, snapshot != INVALID_HANDLE_VALUE && snapshot != NULL);
    line("  self", find_self(snapshot, &total));
    CloseHandle(snapshot);
}

void entry(void) {
    HANDLE snapshot;
    HANDLE later;
    HANDLE thread;
    HANDLE event;
    DWORD total;
    DWORD again;
    DWORD threads;
    BOOL more;
    out = GetStdHandle(STD_OUTPUT_HANDLE);

    SetLastError(MARK);
    snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    answer("create", snapshot != INVALID_HANDLE_VALUE && snapshot != NULL);

    clear(ENTRY_SIZE);
    answer("first", (DWORD)Process32First(snapshot, &item));
    show("first.entry");
    line("first.process", item.process);
    line("first.parent", item.parent);
    line("first.name", (DWORD)same_name("[System Process]"));
    tail("first.tail");

    clear(ENTRY_SIZE);
    answer("second", (DWORD)Process32Next(snapshot, &item));
    show("second.entry");
    line("second.process", item.process);
    line("second.parent", item.parent);
    line("second.name", (DWORD)same_name("System"));
    tail("second.tail");

    line("self.found", find_self(snapshot, &total));
    line("self.total_over_three", total > 3);
    show("self.entry");
    line("self.parent", item.parent != 0 && item.parent != GetCurrentProcessId());
    line("self.name", (DWORD)same_name(own_name()));
    tail("self.tail");
    threads = item.threads;

    /* 終わりは、最後の項目を取り出した続きでも、間に最初の項目を取り出した後でも同じ欄を書くか。 */
    clear(ENTRY_SIZE);
    for (more = Process32First(snapshot, &item); more; more = Process32Next(snapshot, &item)) {
        copy(&last, &item);
        clear(ENTRY_SIZE);
    }
    answer("end", (DWORD)more);
    compared("end.like_last");
    clear(ENTRY_SIZE);
    answer("end.after", (DWORD)Process32Next(snapshot, &item));
    compared("end.after.like_last");
    later = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    clear(ENTRY_SIZE);
    Process32First(later, &item);
    CloseHandle(later);
    clear(ENTRY_SIZE);
    answer("end.other", (DWORD)Process32Next(snapshot, &item));
    compared("end.other.like_last");
    clear(ENTRY_SIZE);
    answer("end.again", (DWORD)Process32Next(snapshot, &item));
    clear(0);
    answer("end.small", (DWORD)Process32Next(snapshot, &item));
    clear(ENTRY_SIZE);
    answer("rewind", (DWORD)Process32First(snapshot, &item));
    line("rewind.process", item.process);
    clear(ENTRY_SIZE);
    answer("rewind.next", (DWORD)Process32Next(snapshot, &item));
    line("rewind.next.process", item.process);

    sized(snapshot, "size.zero", 0);
    sized(snapshot, "size.less", ENTRY_SIZE - 1);
    sized(snapshot, "size.more", ENTRY_SIZE + 1);
    sized(snapshot, "size.much_more", sizeof item);
    /* 大きさの誤りは次の位置を進めない。 */
    clear(ENTRY_SIZE);
    Process32First(snapshot, &item);
    clear(0);
    answer("size.next", (DWORD)Process32Next(snapshot, &item));
    clear(ENTRY_SIZE);
    Process32Next(snapshot, &item);
    line("size.next.process", item.process);

    /* 写しは作ったときのもの。後の写しは止めて作ったスレッドも数える。 */
    thread = CreateThread(NULL, 0, idle, NULL, CREATE_SUSPENDED, NULL);
    find_self(snapshot, &again);
    line("frozen.threads", item.threads == threads);
    line("frozen.total", again == total);
    later = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    find_self(later, &again);
    line("later.more_threads", item.threads > threads);
    ResumeThread(thread);
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);

    /* 二つの写しの位置は別々。 */
    clear(ENTRY_SIZE);
    Process32First(snapshot, &item);
    clear(ENTRY_SIZE);
    Process32First(later, &item);
    clear(ENTRY_SIZE);
    Process32Next(later, &item);
    clear(ENTRY_SIZE);
    Process32Next(snapshot, &item);
    line("apart.process", item.process);
    CloseHandle(later);

    /* 作ったばかりの写しに Next から始める。 */
    later = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    clear(ENTRY_SIZE);
    answer("fresh.next", (DWORD)Process32Next(later, &item));
    line("fresh.next.process", item.process);
    CloseHandle(later);

    event = CreateEventA(NULL, TRUE, FALSE, NULL);
    refused("null", NULL);
    refused("invalid", INVALID_HANDLE_VALUE);
    refused("closed", later);
    refused("event", event);
    CloseHandle(event);

    flagged("flags.process_ignored", TH32CS_SNAPPROCESS, 0xDEAD0u);
    flagged("flags.inherit", TH32CS_SNAPPROCESS | TH32CS_INHERIT, 0);

    SetLastError(MARK);
    answer("wait", WaitForSingleObject(snapshot, 0));
    SetLastError(MARK);
    answer("close", (DWORD)CloseHandle(snapshot));
    SetLastError(MARK);
    answer("close.again", (DWORD)CloseHandle(snapshot));
    ExitProcess(42);
}
