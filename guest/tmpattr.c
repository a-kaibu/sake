/*
 * 一時ファイルの属性で作るファイルの縦断シナリオ (kernel32 の CreateFileA・GetFileAttributesA)。古い体験版は
 * GetTempFileNameA の名前を GENERIC_WRITE・CREATE_ALWAYS・FILE_ATTRIBUTE_TEMPORARY で作る。
 *
 * - <名前>.create: 作った答えが INVALID_HANDLE_VALUE か、最後のエラー (前に 1234 にする)。
 * - <名前>.open_attrs・closed_attrs: 開いている間と閉じた後の GetFileAttributesA。
 * - <名前>.again: 同じ名前をもう一度 CREATE_ALWAYS で作った答えと最後のエラー (あるファイルは ERROR_ALREADY_EXISTS)。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);

#define MARK 1234u
#define INVALID ((HANDLE)0xFFFFFFFFu)

static void row(const char *name, const char *what, DWORD value, DWORD error) {
    put(name);
    put(".");
    put(what);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void make(const char *name, const char *path, DWORD attributes) {
    HANDLE file;
    DWORD written = 0;
    SetLastError(MARK);
    file = CreateFileA(path, 0x40000000u, 0, NULL, 2, attributes, NULL);
    row(name, "create", file == INVALID, GetLastError());
    WriteFile(file, "sake", 4, &written, NULL);
    SetLastError(MARK);
    row(name, "open_attrs", GetFileAttributesA(path), GetLastError());
    CloseHandle(file);
    SetLastError(MARK);
    row(name, "closed_attrs", GetFileAttributesA(path), GetLastError());
    SetLastError(MARK);
    file = CreateFileA(path, 0x40000000u, 0, NULL, 2, attributes, NULL);
    row(name, "again", file == INVALID, GetLastError());
    CloseHandle(file);
    SetLastError(MARK);
    row(name, "delete", DeleteFileA(path), GetLastError());
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("tmpattr: start\r\n");
    make("temporary", "sake_tmpattr1.tmp", 0x100);
    make("temporary_normal", "sake_tmpattr2.tmp", 0x180);
    make("temporary_archive", "sake_tmpattr3.tmp", 0x120);
    put("tmpattr: exit\r\n");
    ExitProcess(42);
}
