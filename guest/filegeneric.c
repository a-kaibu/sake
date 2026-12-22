/*
 * 開いた後の権利 (FILE_GENERIC_READ | FILE_GENERIC_WRITE、0x12019F、FILE_GENERIC_WRITE だけの 0x120116) を直に渡して開くファイルのゲスト。体験版 35b2 の Unity が
 * 利用の記録のファイルを、共有 0・OPEN_ALWAYS で作る。
 *
 * GENERIC_READ | GENERIC_WRITE で開いた同じ場合と並べ、読み書き・大きさ・共有の衝突・二度目に開く答えを比べる。
 */
#include "out.h"

IMPORT BOOL WINAPI DeleteFileA(const char *name);
IMPORT DWORD WINAPI GetFileSize(HANDLE file, DWORD *high);
IMPORT DWORD WINAPI SetFilePointer(HANDLE file, LONG distance, LONG *high, DWORD method);

#define INVALID ((HANDLE)(~0u))
#define OPEN_ALWAYS 4u

static const char NAME[] = "filegeneric.dat";

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(1234u);
}

static HANDLE open(const char *name, DWORD access, DWORD share, DWORD how) {
    HANDLE made;
    SetLastError(1234u);
    made = CreateFileA(NAME, access, share, NULL, how, 0, NULL);
    result(name, made != INVALID);
    return made;
}

static void all(const char *name, DWORD access) {
    char text[8] = "ZZZZZZZ";
    DWORD many = 0;
    HANDLE made;
    line(name, access);
    made = open("  create", access, 0, OPEN_ALWAYS);
    open("  again", access, 0, OPEN_ALWAYS);
    open("  reader", 0x80000000u, 7, 3u);
    result("  write", (DWORD)WriteFile(made, "abcde", 5, &many, NULL));
    result("  size", GetFileSize(made, NULL));
    result("  seek", SetFilePointer(made, 1, NULL, 0));
    result("  read", (DWORD)ReadFile(made, text, 7, &many, NULL));
    line("  many", many);
    text[many] = 0;
    put(text);
    put("\r\n");
    CloseHandle(made);
    made = open("  exists", access, 7, OPEN_ALWAYS);
    result("  kept", GetFileSize(made, NULL));
    CloseHandle(made);
    DeleteFileA(NAME);
}

void entry(void) {
    DWORD many = 0;
    HANDLE made;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("filegeneric: start\r\n");
    all("generic", 0xC0000000u);
    all("specific", 0x0012019Fu);
    all("generic.write", 0x40000000u);
    all("specific.write", 0x00120116u);
    made = open("over", 0x00120116u, 0, 2u);
    result("over.write", (DWORD)WriteFile(made, "abc", 3, &many, NULL));
    CloseHandle(made);
    made = open("over.again", 0x00120116u, 0, 2u);
    result("over.size", GetFileSize(made, NULL));
    CloseHandle(made);
    DeleteFileA(NAME);
    put("filegeneric: end\r\n");
    ExitProcess(42);
}
