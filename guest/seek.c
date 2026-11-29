/*
 * ファイルの位置と長さの縦断シナリオ (kernel32 の SetFilePointer・GetFileSize・GetFileSizeEx・GetFileType):
 *
 * - SetFilePointer は始め・今の位置・終わりから動かし、新しい位置の下の半分を返す。成功は最後の
 *   エラーを変えない (下の半分が 0xFFFFFFFF なら 0 にする)。上の半分の指し先が NULL なら距離は符号つきの 32 ビット。
 * - 負の位置は ERROR_NEGATIVE_SEEK、知らない動かし方は ERROR_INVALID_PARAMETER で、位置は動かない。
 * - 終わりより先へ動かしてもよい。読めば 0 バイト、書けば間を 0 で埋めて長さが伸びる。
 * - 上の半分の指し先が NULL のまま 4 GiB 以上へ動かすと失敗する。
 * - 長さは同じファイルを開いた全てのハンドルで共有し、位置はハンドルごと。
 * - GetFileType はファイルに FILE_TYPE_DISK、ファイルでないハンドルに FILE_TYPE_UNKNOWN と
 *   ERROR_INVALID_HANDLE。
 */
#include "out.h"

#define FILE_BEGIN 0u
#define FILE_CURRENT 1u
#define FILE_END 2u

static unsigned char bytes[16];

/* 読んだ先頭の 4 バイト (足りない所は 0x5A のまま) を一つの値にする。 */
static DWORD read_word(HANDLE file, DWORD len) {
    DWORD count = 0xdeadbeefu, i;
    for (i = 0; i < sizeof(bytes); i++) {
        bytes[i] = 0x5Au;
    }
    if (!ReadFile(file, bytes, len, &count, NULL)) {
        return 0xFFFFFFFFu;
    }
    line("read.count", count);
    return (DWORD)bytes[0] | (DWORD)bytes[1] << 8 | (DWORD)bytes[2] << 16 | (DWORD)bytes[3] << 24;
}

static void seek(const char *name, HANDLE file, DWORD distance, DWORD method) {
    SetLastError(0x1234u);
    line(name, SetFilePointer(file, (LONG)distance, NULL, method));
    line("error", GetLastError());
}

static void size(HANDLE file) {
    DWORD high = 0xdeadbeefu;
    SetLastError(0x1234u);
    line("size.low", GetFileSize(file, &high));
    line("size.high", high);
    line("size.error", GetLastError());
}

void entry(void) {
    HANDLE file, other, event;
    DWORD written = 0, high;
    LONGLONG wide;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("seek: start\r\n");

    file = CreateFileA("seek.bin", GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL,
                       CREATE_ALWAYS, 0, NULL);
    line("open.ok", (DWORD)(file != INVALID_HANDLE_VALUE));
    line("type.file", GetFileType(file));
    size(file);
    line("write.ok", (DWORD)WriteFile(file, "abcdefgh", 8, &written, NULL));
    size(file);
    seek("current.after_write", file, 0, FILE_CURRENT);

    seek("begin.2", file, 2, FILE_BEGIN);
    line("read.at_2", read_word(file, 3));
    seek("end.minus_1", file, (DWORD)-1, FILE_END);
    line("read.at_7", read_word(file, 4));
    seek("current.minus_3", file, (DWORD)-3, FILE_CURRENT);

    seek("negative", file, (DWORD)-1, FILE_BEGIN);
    seek("negative.kept", file, 0, FILE_CURRENT);
    seek("method.3", file, 0, 3);
    seek("method.kept", file, 0, FILE_CURRENT);

    seek("past_end", file, 12, FILE_BEGIN);
    size(file);
    line("read.past_end", read_word(file, 4));
    line("write.past_end", (DWORD)WriteFile(file, "XY", 2, &written, NULL));
    size(file);
    seek("begin.8", file, 8, FILE_BEGIN);
    line("read.gap", read_word(file, 4));
    line("read.gap_end", read_word(file, 4));

    high = 0;
    SetLastError(0x1234u);
    line("high.low", SetFilePointer(file, (LONG)0xFFFFFFF0u, (LONG *)&high, FILE_BEGIN));
    line("high.high", high);
    line("high.error", GetLastError());
    seek("high.no_room", file, 0x20, FILE_CURRENT);
    high = 0;
    SetLastError(0x1234u);
    line("high.kept.low", SetFilePointer(file, 0, (LONG *)&high, FILE_CURRENT));
    line("high.kept.high", high);
    high = 1;
    SetLastError(0x1234u);
    line("high.one.low", SetFilePointer(file, 0, (LONG *)&high, FILE_BEGIN));
    line("high.one.high", high);
    line("high.one.error", GetLastError());
    high = 0xFFFFFFFFu;
    SetLastError(0x1234u);
    line("high.negative.low", SetFilePointer(file, (LONG)0xFFFFFFFFu, (LONG *)&high, FILE_CURRENT));
    line("high.negative.high", high);
    line("high.negative.error", GetLastError());
    high = 0x80000000u;
    SetLastError(0x1234u);
    line("high.sign.low", SetFilePointer(file, 0, (LONG *)&high, FILE_BEGIN));
    line("high.sign.high", high);
    line("high.sign.error", GetLastError());

    wide = -1;
    SetLastError(0x1234u);
    line("size_ex.ok", (DWORD)GetFileSizeEx(file, &wide));
    line("size_ex.low", (DWORD)wide);
    line("size_ex.high", (DWORD)(wide >> 32));
    line("size_ex.error", GetLastError());
    line("size.null_high", GetFileSize(file, NULL));

    other = CreateFileA("seek.bin", GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL, OPEN_EXISTING, 0, NULL);
    line("other.ok", (DWORD)(other != INVALID_HANDLE_VALUE));
    size(other);
    seek("other.position", other, 0, FILE_CURRENT);
    seek("end", file, 0, FILE_END);
    line("write.more", (DWORD)WriteFile(file, "Z", 1, &written, NULL));
    size(other);
    line("read.other", read_word(other, 2));
    line("other.close", (DWORD)CloseHandle(other));
    line("close", (DWORD)CloseHandle(file));

    event = CreateEventA(NULL, FALSE, FALSE, NULL);
    SetLastError(0x1234u);
    line("type.event", GetFileType(event));
    line("type.event.error", GetLastError());
    SetLastError(0);
    line("type.invalid", GetFileType((HANDLE)0x1230u));
    line("type.invalid.error", GetLastError());
    seek("event.seek", event, 0, FILE_CURRENT);
    size(event);
    SetLastError(0);
    line("event.size_ex", (DWORD)GetFileSizeEx(event, &wide));
    line("event.size_ex.error", GetLastError());
    size((HANDLE)0x1230u);
    CloseHandle(event);

    put("seek: done\r\n");
    ExitProcess(42);
}
