/*
 * ntdll の読み書き (rg.exe は標準ライブラリを通して NtWriteFile・NtReadFile・RtlNtStatusToDosError を呼ぶ)。
 *
 * 一行は、呼び出しの名、返った NTSTATUS、IO_STATUS_BLOCK の NTSTATUS と転送量 (呼ぶ前は MARK)、最後のエラー (呼ぶ前は MARK)。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned long ULONG;
typedef __UINTPTR_TYPE__ ULONG_PTR;

typedef struct {
    ULONG_PTR status;
    ULONG_PTR information;
} IOSB;

typedef struct {
    ULONG_PTR internal[2];
    DWORD offset, high;
    HANDLE event;
} OVER;

IMPORT LONG WINAPI NtWriteFile(HANDLE file, HANDLE event, void *apc, void *context, IOSB *block, const void *buffer, ULONG length, void *offset, ULONG *key);
IMPORT LONG WINAPI NtReadFile(HANDLE file, HANDLE event, void *apc, void *context, IOSB *block, void *buffer, ULONG length, void *offset, ULONG *key);
IMPORT ULONG WINAPI RtlNtStatusToDosError(LONG status);
IMPORT HANDLE WINAPI CreateFileA(const char *name, DWORD access, DWORD share, void *security, DWORD disposition, DWORD flags, HANDLE template_file);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);
IMPORT BOOL WINAPI DeleteFileA(const char *name);
IMPORT DWORD WINAPI SetFilePointer(HANDLE file, LONG distance, LONG *high, DWORD method);
IMPORT BOOL WINAPI LockFileEx(HANDLE file, DWORD flags, DWORD reserved, DWORD low, DWORD high, OVER *overlapped);

#define MARK 1234u
#define UNMAPPED ((void *)(ULONG_PTR)1)

static char buffer[64];

static void show(const char *what, LONG status, const IOSB *block) {
    DWORD error = GetLastError();
    put(what);
    put(": ");
    put_hex((DWORD)status);
    if (status == (LONG)0xC0000054 && block != NULL && ((block->status == MARK && block->information == MARK) || ((DWORD)block->status == (DWORD)status && block->information == 0))) {
        /* 鍵で断られた読みは、実機が IO_STATUS_BLOCK を書くときと書かないときがある。他の値は違いになる。 */
        put(" block=kept-or-written");
    } else if (block != NULL) {
        put(" block=");
        put_hex((DWORD)block->status);
        put(",");
        put_hex((DWORD)block->information);
    }
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void write_to(const char *what, HANDLE file, const void *data, ULONG len) {
    IOSB block = {MARK, MARK};
    LONG status;
    SetLastError(MARK);
    status = NtWriteFile(file, NULL, NULL, NULL, &block, data, len, NULL, NULL);
    show(what, status, &block);
}

static void read_from(const char *what, HANDLE file, void *data, ULONG len) {
    IOSB block = {MARK, MARK};
    LONG status;
    DWORD i;
    SetLastError(MARK);
    status = NtReadFile(file, NULL, NULL, NULL, &block, data, len, NULL, NULL);
    show(what, status, &block);
    if (status == 0 && data != UNMAPPED) {
        put("  data=");
        for (i = 0; i < block.information && i < 16; i++) {
            put_hex(((unsigned char *)data)[i]);
            put(",");
        }
        put("\r\n");
    }
}

static HANDLE open(DWORD access, DWORD flags) {
    return CreateFileA("ntio.bin", access, 3, NULL, 4, flags, NULL);
}

void entry(void) {
    static const LONG statuses[] = {0, (LONG)0xC0000005u, (LONG)0xC0000008u, (LONG)0xC000000Du, (LONG)0xC0000011u, (LONG)0xC0000022u,
                                    (LONG)0xC0000054u, (LONG)0xC000009Au, (LONG)0xC00000E8u, (LONG)0xC0000094u};
    HANDLE file, other;
    OVER range = {{0, 0}, 0, 0, NULL};
    DWORD i;
    out = GetStdHandle((DWORD)-11);

    write_to("stdout", out, "hello\r\n", 7);
    write_to("stdout.empty", out, "", 0);

    DeleteFileA("ntio.bin");
    file = open(0xC0000000u, 0);
    write_to("file.write", file, "abcdef", 6);
    write_to("file.write.more", file, "ghi", 3);
    write_to("file.write.empty", file, buffer, 0);
    write_to("file.write.unmapped", file, UNMAPPED, 4);
    read_from("file.read.end", file, buffer, 4);
    read_from("file.read.empty", file, buffer, 0);
    SetFilePointer(file, 0, NULL, 0);
    read_from("file.read", file, buffer, 4);
    read_from("file.read.rest", file, buffer, 32);
    SetFilePointer(file, 0, NULL, 0);
    read_from("file.read.unmapped", file, UNMAPPED, 4);

    other = open(0x80000000u, 0);
    write_to("readonly.write", other, "x", 1);
    CloseHandle(other);
    other = open(0x40000000u, 0);
    read_from("writeonly.read", other, buffer, 1);
    CloseHandle(other);

    other = open(0xC0000000u, 0);
    LockFileEx(other, 3, 0, 4, 0, &range);
    SetFilePointer(file, 0, NULL, 0);
    read_from("locked.read", file, buffer, 4);
    write_to("locked.write", file, "zz", 2);
    CloseHandle(other);

    other = open(0xC0000000u, 0x40000000u);
    write_to("overlapped.write", other, "x", 1);
    read_from("overlapped.read", other, buffer, 1);
    CloseHandle(other);

    write_to("bad.write", (HANDLE)(ULONG_PTR)0x999, "x", 1);
    read_from("bad.read", (HANDLE)(ULONG_PTR)0x999, buffer, 1);

    CloseHandle(file);
    write_to("closed.write", file, "x", 1);
    DeleteFileA("ntio.bin");

    for (i = 0; i < sizeof statuses / sizeof statuses[0]; i++) {
        SetLastError(MARK);
        put_hex((DWORD)statuses[i]);
        show(" dos", (LONG)RtlNtStatusToDosError(statuses[i]), NULL);
    }
    put("ntio: end\r\n");
    ExitProcess(42);
}
