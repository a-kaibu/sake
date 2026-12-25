/*
 * ディレクトリではないファイルを FILE_FLAG_BACKUP_SEMANTICS (0x02000000) で開く。SQLite はパスを調べるのに、
 * FILE_READ_ATTRIBUTES だけの権利とこの旗で開く。
 *
 * - opened・error: 開けたかと、開いた後の最後のエラー (前に MARK にする)。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT HANDLE WINAPI CreateFileW(const WCHAR *name, DWORD access, DWORD share, LPVOID security, DWORD disposition, DWORD flags, HANDLE template_file);

#define MARK 1234u
#define BACKUP 0x02000000u
#define ATTRIBUTES 0x80u
#define BAD ((HANDLE)0xFFFFFFFFu)

static HANDLE open(const char *label, const WCHAR *name, DWORD access, DWORD share) {
    HANDLE file;
    SetLastError(MARK);
    file = CreateFileW(name, access, share, NULL, 3, BACKUP, NULL);
    put(label);
    put(".opened=");
    put_hex(file != BAD);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    return file;
}

static void use(HANDLE file) {
    char byte;
    DWORD count = 0;
    if (file == BAD) {
        return;
    }
    line("  size", GetFileSize(file, NULL));
    SetLastError(MARK);
    line("  read", (DWORD)ReadFile(file, &byte, 1, &count, NULL));
    line("  read.error", GetLastError());
    CloseHandle(file);
}

void entry(void) {
    HANDLE held;
    DWORD written = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("backupsem: start\r\n");
    held = CreateFileW(L"backupsem.bin", 0x40000000u, 0, NULL, 2, 0x80, NULL);
    line("made", held != BAD);
    WriteFile(held, "abc", 3, &written, NULL);
    use(open("held", L"backupsem.bin", ATTRIBUTES, 7));
    CloseHandle(held);
    use(open("attributes", L"backupsem.bin", ATTRIBUTES, 7));
    use(open("reading", L"backupsem.bin", 0x80000000u, 1));
    open("missing", L"backupsem.none", ATTRIBUTES, 7);
    open("colon", L":memory:", ATTRIBUTES, 7);
    put("backupsem: end\r\n");
    ExitProcess(42);
}
