/*
 * CreateFileA の FILE_FLAG_WRITE_THROUGH (0x80000000、体験版 4025 は記録の書き出しに OPEN_ALWAYS と共に渡す)。旗の無い開き方と同じ順に、
 * 無いファイルを作り、書き、位置を戻して書き直し、閉じてから開き直して読む。
 *
 * - opened・error: 開けたかと、開いた後の最後のエラー (前に MARK にする)。
 * - wrote・read: WriteFile・ReadFile の答えと、書いたか読んだバイト数。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

#define MARK 1234u
#define NAME "sake_writethru.bin"
#define BAD ((HANDLE)0xFFFFFFFFu)

static HANDLE open(const char *name, DWORD access, DWORD how, DWORD flags) {
    HANDLE file;
    SetLastError(MARK);
    file = CreateFileA(NAME, access, 0, NULL, how, flags, NULL);
    put(name);
    put(".opened=");
    put_hex(file != BAD);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    return file;
}

static void write(const char *name, HANDLE file, const char *bytes, DWORD size) {
    DWORD written = 0x5555u;
    BOOL done;
    SetLastError(MARK);
    done = WriteFile(file, bytes, size, &written, NULL);
    put(name);
    put(".wrote=");
    put_hex((DWORD)done);
    put(",");
    put_hex(written);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void contents(const char *name) {
    char bytes[32];
    DWORD count = 0;
    DWORD i;
    HANDLE file = open(name, 0x80000000u, 3, 0x80);
    if (file == BAD) {
        return;
    }
    line("  size", GetFileSize(file, NULL));
    line("  read", (DWORD)ReadFile(file, bytes, sizeof bytes - 1, &count, NULL));
    for (i = count; i < sizeof bytes; i++) {
        ((volatile char *)bytes)[i] = 0;
    }
    put("  bytes=[");
    put(bytes);
    put("]\r\n");
    CloseHandle(file);
}

static void round(DWORD flags) {
    HANDLE file;
    line("flags", flags);
    DeleteFileA(NAME);
    file = open("new", 0x40000000u, 4, flags);
    write("new", file, "first line", 10);
    line("seek", SetFilePointer(file, 2, NULL, 0));
    write("over", file, "RST", 3);
    write("empty", file, "", 0);
    CloseHandle(file);
    contents("new.after");
    file = open("again", 0xC0000000u, 4, flags);
    line("end", SetFilePointer(file, 0, NULL, 2));
    write("append", file, "!", 1);
    CloseHandle(file);
    contents("again.after");
    file = open("truncate", 0x40000000u, 2, flags);
    write("truncate", file, "x", 1);
    CloseHandle(file);
    contents("truncate.after");
    DeleteFileA(NAME);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("writethru: start\r\n");
    round(0x80);
    round(0x80000080u);
    round(0x80000000u);
    put("writethru: exit\r\n");
    ExitProcess(42);
}
