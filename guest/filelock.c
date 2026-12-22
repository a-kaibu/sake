/*
 * ファイルの範囲の錠 (kernel32 の LockFile・UnlockFile) と FlushFileBuffers。体験版 4025 は記録の書き出しの前後で範囲に錠を掛ける。
 * 同じファイルを二つのハンドル (a・b) で開き、a の錠を b の読み書きと錠がどう見るかを問う。
 *
 * - 答えと error: API の答えと最後のエラー (前に MARK にする)。
 * - attributes・size: CopyFileA の後の写し先の属性と長さ。
 * - count・at: 読んだか書いたバイト数と、その後のファイルの位置。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT BOOL WINAPI SetEndOfFile(HANDLE file);
IMPORT BOOL WINAPI LockFile(HANDLE file, DWORD low, DWORD high, DWORD size, DWORD size_high);
IMPORT BOOL WINAPI UnlockFile(HANDLE file, DWORD low, DWORD high, DWORD size, DWORD size_high);
IMPORT BOOL WINAPI FlushFileBuffers(HANDLE file);
IMPORT BOOL WINAPI CopyFileA(LPCSTR from, LPCSTR to, BOOL fail);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);

#define MARK 1234u
#define NAME "sake_filelock.bin"
#define COPY "sake_filelock2.bin"
#define BAD ((HANDLE)0xFFFFFFFFu)

static HANDLE open(DWORD access) {
    return CreateFileA(NAME, access, 3, NULL, 4, 0x80, NULL);
}

static void answer(const char *name, BOOL value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void lock(const char *name, HANDLE file, DWORD low, DWORD high, DWORD size, DWORD size_high) {
    SetLastError(MARK);
    answer(name, LockFile(file, low, high, size, size_high));
}

static void unlock(const char *name, HANDLE file, DWORD low, DWORD high, DWORD size, DWORD size_high) {
    SetLastError(MARK);
    answer(name, UnlockFile(file, low, high, size, size_high));
}

static void read(const char *name, HANDLE file, DWORD at, DWORD size) {
    char bytes[64];
    DWORD count = 0x5555u;
    SetFilePointer(file, (LONG)at, NULL, 0);
    SetLastError(MARK);
    answer(name, ReadFile(file, bytes, size, &count, NULL));
    line("  count", count);
    line("  at", SetFilePointer(file, 0, NULL, 1));
}

static void write(const char *name, HANDLE file, DWORD at, const char *bytes, DWORD size) {
    DWORD count = 0x5555u;
    SetFilePointer(file, (LONG)at, NULL, 0);
    SetLastError(MARK);
    answer(name, WriteFile(file, bytes, size, &count, NULL));
    line("  count", count);
    line("  at", SetFilePointer(file, 0, NULL, 1));
}

static void flush(const char *name, HANDLE file) {
    SetLastError(MARK);
    answer(name, FlushFileBuffers(file));
}

/* 写し先の属性と長さ (無ければ INVALID_FILE_ATTRIBUTES だけ)。 */
static void copied(const char *name) {
    HANDLE file;
    SetLastError(MARK);
    answer(name, CopyFileA(NAME, COPY, 0));
    line("  attributes", GetFileAttributesA(COPY));
    file = CreateFileA(COPY, 0x80000000u, 3, NULL, 3, 0x80, NULL);
    line("  size", file == INVALID_HANDLE_VALUE ? 0xFFFFFFFFu : GetFileSize(file, NULL));
    if (file != INVALID_HANDLE_VALUE) {
        CloseHandle(file);
    }
}

/* 読むか書くメモリが無いときの答え。 */
static void unreadable(const char *name, HANDLE file, DWORD at) {
    DWORD count = 0x5555u;
    SetFilePointer(file, (LONG)at, NULL, 0);
    put(name);
    SetLastError(MARK);
    answer(".read", ReadFile(file, (void *)0x10, 1, &count, NULL));
    line("  count", count);
    count = 0x5555u;
    SetLastError(MARK);
    answer("  write", WriteFile(file, (const void *)0x10, 1, &count, NULL));
    line("  count", count);
    line("  at", SetFilePointer(file, 0, NULL, 1));
}

/* 写し先を開いたまま、写さない所 (100 から) に錠を掛けて写す。 */
static void onto_open(void) {
    HANDLE target = CreateFileA(COPY, 0xC0000000u, 3, NULL, 2, 0x80, NULL);
    write("onto.target", target, 0, "target", 6);
    lock("onto.lock", target, 100, 0, 4, 0);
    copied("onto.copy");
    line("onto.open", GetFileSize(target, NULL));
    CloseHandle(target);
    DeleteFileA(COPY);
}

void entry(void) {
    HANDLE a;
    HANDLE b;
    HANDLE event;
    HANDLE only;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("filelock: start\r\n");
    DeleteFileA(NAME);
    DeleteFileA(COPY);
    a = open(0xC0000000u);
    b = open(0xC0000000u);
    event = CreateEventA(NULL, 0, 0, NULL);
    write("fill", a, 0, "0123456789", 10);

    lock("lock.a", a, 0, 0, 4, 0);
    lock("lock.a.again", a, 0, 0, 4, 0);
    lock("lock.a.inside", a, 1, 0, 1, 0);
    lock("lock.b.over", b, 2, 0, 4, 0);
    lock("lock.b.next", b, 4, 0, 2, 0);
    read("read.a", a, 0, 2);
    read("read.b.locked", b, 0, 2);
    read("read.b.over", b, 3, 2);
    read("read.b.own", b, 4, 2);
    read("read.b.empty", b, 1, 0);
    read("read.a.over", a, 3, 2);
    write("write.a", a, 1, "A", 1);
    write("write.b.locked", b, 1, "B", 1);
    write("write.b.over", b, 3, "BB", 2);
    write("write.b.empty", b, 1, "", 0);
    write("write.b.free", b, 8, "B", 1);
    flush("flush.locked", b);
    unreadable("nobuffer.locked", b, 0);
    unreadable("nobuffer.free", b, 8);

    unlock("unlock.a.part", a, 0, 0, 2, 0);
    unlock("unlock.a.wide", a, 0, 0, 5, 0);
    unlock("unlock.b.other", b, 0, 0, 4, 0);
    unlock("unlock.a", a, 0, 0, 4, 0);
    unlock("unlock.a.again", a, 0, 0, 4, 0);
    read("read.b.unlocked", b, 0, 2);
    unlock("unlock.b", b, 4, 0, 2, 0);

    lock("zero.a", a, 2, 0, 0, 0);
    lock("zero.a.again", a, 2, 0, 0, 0);
    read("zero.read.b", b, 0, 4);
    lock("zero.b.around", b, 1, 0, 3, 0);
    unlock("zero.b.around.off", b, 1, 0, 3, 0);
    unlock("zero.a.off", a, 2, 0, 0, 0);
    unlock("zero.a.off.again", a, 2, 0, 0, 0);
    unlock("zero.a.off.third", a, 2, 0, 0, 0);

    lock("edge.a", a, 4, 0, 0, 0);
    read("edge.read.b.before", b, 0, 4);
    read("edge.read.b.after", b, 4, 2);
    read("edge.read.b.last", b, 3, 2);
    read("edge.read.a", a, 3, 2);
    lock("edge.b.before", b, 0, 0, 4, 0);
    unlock("edge.b.before.off", b, 0, 0, 4, 0);
    lock("edge.b.after", b, 4, 0, 2, 0);
    unlock("edge.b.after.off", b, 4, 0, 2, 0);
    lock("edge.b.same", b, 4, 0, 0, 0);
    unlock("edge.b.same.off", b, 4, 0, 0, 0);
    unlock("edge.a.off", a, 4, 0, 0, 0);
    lock("inner.a", a, 4, 0, 4, 0);
    lock("inner.b.start", b, 4, 0, 0, 0);
    unlock("inner.b.start.off", b, 4, 0, 0, 0);
    lock("inner.b.middle", b, 5, 0, 0, 0);
    unlock("inner.b.middle.off", b, 5, 0, 0, 0);
    lock("inner.b.end", b, 8, 0, 0, 0);
    unlock("inner.b.end.off", b, 8, 0, 0, 0);
    unlock("inner.a.off", a, 4, 0, 4, 0);
    lock("origin.a", a, 0, 0, 0, 0);
    read("origin.read.b", b, 0, 2);
    lock("origin.b", b, 0, 0, 1, 0);
    unlock("origin.b.off", b, 0, 0, 1, 0);
    unlock("origin.a.off", a, 0, 0, 0, 0);
    lock("top.a", a, 0xFFFFFFFFu, 0xFFFFFFFFu, 0, 0);
    unlock("top.a.off", a, 0xFFFFFFFFu, 0xFFFFFFFFu, 0, 0);

    lock("end.a", a, 8, 0, 100, 0);
    read("end.read.b", b, 0, 32);
    read("end.read.b.before", b, 0, 8);
    read("end.read.b.past", b, 40, 4);
    write("end.write.b", b, 10, "Z", 1);
    unlock("end.a.off", a, 8, 0, 100, 0);
    lock("far.a", a, 0, 1, 0, 1);
    unlock("far.a.off", a, 0, 1, 0, 1);
    lock("whole.a", a, 0, 0, 0xFFFFFFFFu, 0xFFFFFFFFu);
    read("whole.read.b", b, 0, 1);
    unlock("whole.a.off", a, 0, 0, 0xFFFFFFFFu, 0xFFFFFFFFu);
    lock("last.a", a, 0xFFFFFFFFu, 0xFFFFFFFFu, 1, 0);
    unlock("last.a.off", a, 0xFFFFFFFFu, 0xFFFFFFFFu, 1, 0);
    lock("wrap.a", a, 0xFFFFFFFFu, 0xFFFFFFFFu, 2, 0);
    unlock("wrap.a.off", a, 0xFFFFFFFFu, 0xFFFFFFFFu, 2, 0);

    lock("null", NULL, 0, 0, 1, 0);
    unlock("null.off", NULL, 0, 0, 1, 0);
    flush("null.flush", NULL);
    lock("bad", BAD, 0, 0, 1, 0);
    unlock("bad.off", BAD, 0, 0, 1, 0);
    flush("bad.flush", BAD);
    lock("event", event, 0, 0, 1, 0);
    unlock("event.off", event, 0, 0, 1, 0);
    flush("event.flush", event);

    only = open(0x80000000u);
    lock("reader", only, 0, 0, 1, 0);
    unlock("reader.off", only, 0, 0, 1, 0);
    flush("reader.flush", only);
    CloseHandle(only);
    only = open(0x40000000u);
    lock("writer", only, 0, 0, 1, 0);
    unlock("writer.off", only, 0, 0, 1, 0);
    flush("writer.flush", only);
    CloseHandle(only);
    lock("null.wrap", NULL, 0xFFFFFFFFu, 0xFFFFFFFFu, 2, 0);
    unlock("null.wrap.off", NULL, 0xFFFFFFFFu, 0xFFFFFFFFu, 2, 0);

    lock("copy.a", a, 0, 0, 4, 0);
    copied("copy.first");
    unlock("copy.a.off", a, 0, 0, 4, 0);
    copied("copy.free");
    lock("copy.a.end", a, 9, 0, 1, 0);
    copied("copy.over");
    unlock("copy.a.end.off", a, 9, 0, 1, 0);
    DeleteFileA(COPY);
    lock("copy.a.past", a, 10, 0, 4, 0);
    copied("copy.past");
    unlock("copy.a.past.off", a, 10, 0, 4, 0);
    DeleteFileA(COPY);
    lock("copy.a.far", a, 0x10000000u, 0, 4, 0);
    copied("copy.far");
    unlock("copy.a.far.off", a, 0x10000000u, 0, 4, 0);

    onto_open();

    lock("truncate.a", a, 0, 0, 4, 0);
    SetLastError(MARK);
    only = CreateFileA(NAME, 0xC0000000u, 3, NULL, 2, 0x80, NULL);
    answer("truncate", only != INVALID_HANDLE_VALUE);
    line("truncate.size", GetFileSize(a, NULL));
    CloseHandle(only);
    lock("truncate.b", b, 0, 0, 1, 0);
    unlock("truncate.a.off", a, 0, 0, 4, 0);
    write("refill", a, 0, "0123456789", 10);

    lock("close.a", a, 0, 0, 4, 0);
    SetFilePointer(b, 1, NULL, 0);
    SetLastError(MARK);
    answer("cut.b", SetEndOfFile(b));
    line("cut.size", GetFileSize(a, NULL));
    CloseHandle(a);
    read("close.read.b", b, 0, 1);
    lock("close.b", b, 0, 0, 4, 0);
    CloseHandle(b);
    DeleteFileA(NAME);
    DeleteFileA(COPY);
    put("filelock: exit\r\n");
    ExitProcess(42);
}
