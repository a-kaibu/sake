/*
 * CreateFile の求める権利の縦断シナリオ。属性だけの開き方が共有の条件と衝突しないこと、DELETE の権利が衝突すること、
 * 開いた権利で読み書きできるかを見る。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT BOOL WINAPI SetFileAttributesA(LPCSTR name, DWORD attributes);
IMPORT BOOL WINAPI DeleteFileA(LPCSTR name);

#define SENTINEL 0x1234u
#define BAD ((HANDLE)-1)

static const char *const NAME = "filerights.tmp";
static const DWORD rights[] = {0,        0x1,      0x2,      0x3,      0x6,      0x8,        0x10,       0x80,
                               0x100,    0x10000,  0x20000,  0x100000, 0x120089, 0x120116,   0x80000000, 0x40000000,
                               0x10000000, 0x80010000, 0x90};
#define COUNT (sizeof rights / sizeof rights[0])

static void result(const char *what, BOOL done) {
    DWORD error = GetLastError();
    put(what);
    put("=");
    put_hex((DWORD)done);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static HANDLE open(DWORD access, DWORD share) {
    SetLastError(SENTINEL);
    return CreateFileA(NAME, access, share, NULL, 3, 0x80, NULL);
}

static void try_open(const char *what, DWORD access, DWORD share) {
    HANDLE file = open(access, share);
    result(what, file != BAD);
    if (file != BAD) {
        CloseHandle(file);
    }
}

/* `held` の権利と共有で開いている間に、全ての権利で開く。 */
static void against(const char *what, DWORD access, DWORD share) {
    HANDLE held = open(access, share);
    DWORD i;
    put(what);
    put("\r\n");
    for (i = 0; i < COUNT; i++) {
        put_hex(rights[i]);
        try_open(" all", rights[i], 7);
        try_open(" none", rights[i], 0);
    }
    CloseHandle(held);
}

void entry(void) {
    HANDLE file;
    DWORD count = 0;
    DWORD i;
    char text[4];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    file = CreateFileA(NAME, GENERIC_READ | GENERIC_WRITE, 0, NULL, 2, 0x80, NULL);
    WriteFile(file, "abcdefgh", 8, &count, NULL);
    CloseHandle(file);
    against("exclusive", GENERIC_READ | GENERIC_WRITE, 0);
    against("attributes", 0x180, 0);
    against("erasing", 0x10000, 7);
    against("reading", 0x1, 3);
    /* 開いた権利で読み書きする。 */
    for (i = 0; i < COUNT; i++) {
        put_hex(rights[i]);
        put("\r\n");
        file = open(rights[i], 7);
        SetLastError(SENTINEL);
        result(" read", ReadFile(file, text, 2, &count, NULL));
        SetLastError(SENTINEL);
        result(" write", WriteFile(file, "zz", 2, &count, NULL));
        SetLastError(SENTINEL);
        line(" size", GetFileSize(file, NULL));
        CloseHandle(file);
    }
    /* 読み取り専用のファイル。 */
    SetFileAttributesA(NAME, 1);
    put("readonly\r\n");
    for (i = 0; i < COUNT; i++) {
        put_hex(rights[i]);
        try_open(" open", rights[i], 7);
    }
    SetFileAttributesA(NAME, 0x80);
    DeleteFileA(NAME);
    ExitProcess(42);
}
