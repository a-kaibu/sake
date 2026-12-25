/*
 * x64 の OVERLAPPED (32 バイト: Internal と InternalHigh が 8 バイトずつ、その後ろに Offset・OffsetHigh・hEvent) を渡す読み書きと錠の
 * 縦断シナリオ。SQLite はファイルを OVERLAPPED の位置で読み書きし、LockFileEx で錠を掛ける。
 *
 * - internal・high: 呼んだ後の OVERLAPPED の二つの語 (上と下の 32 ビット)。呼ぶ前は FILL で埋める。
 * - offset: Offset・OffsetHigh (呼び出しは変えない)。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef unsigned long long QWORD;

typedef struct {
    QWORD internal;
    QWORD high;
    DWORD offset;
    DWORD offset_high;
    HANDLE event;
} OVER;

IMPORT HANDLE WINAPI CreateFileW(const WCHAR *name, DWORD access, DWORD share, LPVOID security, DWORD disposition, DWORD flags, HANDLE template_file);
IMPORT BOOL WINAPI LockFileEx(HANDLE file, DWORD flags, DWORD reserved, DWORD low, DWORD high, OVER *overlapped);
IMPORT BOOL WINAPI UnlockFileEx(HANDLE file, DWORD reserved, DWORD low, DWORD high, OVER *overlapped);
IMPORT HANDLE WINAPI CreateEventW(LPVOID security, BOOL manual, BOOL initial, const WCHAR *name);

#define MARK 1234u
#define FILL 0x1111111111111111ull
#define BAD ((HANDLE)-1)

static OVER over;

static void reset(DWORD offset, HANDLE event) {
    over.internal = FILL;
    over.high = FILL;
    over.offset = offset;
    over.offset_high = 0;
    over.event = event;
    SetLastError(MARK);
}

static void show(const char *name, BOOL done) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)done);
    put(" error=");
    put_hex(error);
    put("\r\n  internal=");
    put_hex((DWORD)(over.internal >> 32));
    put(":");
    put_hex((DWORD)over.internal);
    put(" high=");
    put_hex((DWORD)(over.high >> 32));
    put(":");
    put_hex((DWORD)over.high);
    put(" offset=");
    put_hex(over.offset_high);
    put(":");
    put_hex(over.offset);
    put("\r\n");
}

static void bytes_line(const char *bytes, DWORD count) {
    DWORD i;
    put("  bytes=");
    for (i = 0; i < count; i++) {
        put_hex((DWORD)(unsigned char)bytes[i]);
        put(" ");
    }
    put("\r\n");
}

static void synchronous(void) {
    HANDLE file = CreateFileW(L"x64overlap.bin", 0xC0000000u, 3, NULL, 2, 0x80, NULL);
    DWORD count = 0x5555u;
    char bytes[8];
    BOOL done;
    line("sync.opened", file != BAD);
    reset(2, NULL);
    done = WriteFile(file, "abcdef", 6, &count, (LPVOID)&over);
    show("sync.write", done);
    line("  count", count);
    reset(4, NULL);
    count = 0x5555u;
    done = ReadFile(file, bytes, 3, &count, (LPVOID)&over);
    show("sync.read", done);
    line("  count", count);
    bytes_line(bytes, 3);
    reset(100, NULL);
    count = 0x5555u;
    done = ReadFile(file, bytes, 3, &count, (LPVOID)&over);
    show("sync.past", done);
    line("  count", count);
    reset(0, NULL);
    show("lock", LockFileEx(file, 3, 0, 1, 0, &over));
    reset(0, NULL);
    show("lock.again", LockFileEx(file, 3, 0, 1, 0, &over));
    reset(0, NULL);
    show("unlock", UnlockFileEx(file, 0, 1, 0, &over));
    reset(0, NULL);
    show("unlock.again", UnlockFileEx(file, 0, 1, 0, &over));
    CloseHandle(file);
}

static void asynchronous(void) {
    HANDLE file = CreateFileW(L"x64overlap.bin", 0x80000000u, 3, NULL, 3, 0x40000000u, NULL);
    HANDLE event = CreateEventW(NULL, 1, 0, NULL);
    DWORD count = 0x5555u;
    char bytes[8];
    BOOL done;
    line("async.opened", file != BAD);
    reset(3, event);
    done = ReadFile(file, bytes, 4, &count, (LPVOID)&over);
    show("async.read", done);
    line("  wait", WaitForSingleObject(event, 5000));
    line("  status", (DWORD)over.internal);
    line("  done", (DWORD)over.high);
    bytes_line(bytes, 4);
    CloseHandle(event);
    CloseHandle(file);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64overlap: start\r\n");
    synchronous();
    asynchronous();
    put("x64overlap: end\r\n");
    ExitProcess(42);
}
