/*
 * ファイルの終わりを今の位置にする縦断シナリオ (kernel32 の SetEndOfFile)。RealLive の体験版 (c02c) は保存のファイルを
 * SetFilePointer で 0xade00 へ動かして SetEndOfFile を呼ぶ。
 *
 * 書いて読めるファイルに 10 バイト書き、位置 4 で縮め (shrink)、同じ大きさでもう一度 (same)、位置 0x20 で伸ばし (grow)、
 * それぞれの答え・最後のエラー・大きさ・後の位置を書く。伸ばした後の中身の全てのバイトを書く。読むだけのハンドル
 * (readonly)、閉じたハンドルと値 0x1234 (bad) の答えと最後のエラーも書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

IMPORT BOOL WINAPI SetEndOfFile(HANDLE file);

#define MARK 1234u
#define FILE_BEGIN 0u
#define FILE_CURRENT 1u
#define NAME "setend.tmp"

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void cut(const char *name, HANDLE file) {
    BOOL done;
    DWORD error;
    SetLastError(MARK);
    done = SetEndOfFile(file);
    error = GetLastError();
    put(name);
    put_value(" result", (DWORD)done);
    put_value(" error", error);
    put_value(" size", GetFileSize(file, NULL));
    put_value(" at", SetFilePointer(file, 0, NULL, FILE_CURRENT));
    put("\r\n");
}

void entry(void) {
    HANDLE file;
    HANDLE reader;
    DWORD done;
    DWORD i;
    unsigned char bytes[48];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("setend: start\r\n");
    file = CreateFileA(NAME, GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL, CREATE_ALWAYS, 0, NULL);
    put_value("open", file != INVALID_HANDLE_VALUE);
    WriteFile(file, "0123456789", 10, &done, NULL);
    put_value(" written", done);
    put("\r\n");
    SetFilePointer(file, 4, NULL, FILE_BEGIN);
    cut("shrink", file);
    cut("same", file);
    SetFilePointer(file, 0x20, NULL, FILE_BEGIN);
    cut("grow", file);
    SetFilePointer(file, 0, NULL, FILE_BEGIN);
    for (i = 0; i < sizeof bytes; i++) {
        bytes[i] = 0xEE;
    }
    ReadFile(file, bytes, sizeof bytes, &done, NULL);
    put_value("read", done);
    put(" bytes=");
    for (i = 0; i < done; i++) {
        put_hex(bytes[i]);
        put(i + 1 < done ? "," : "");
    }
    put("\r\n");
    reader = CreateFileA(NAME, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL, OPEN_EXISTING, 0, NULL);
    SetFilePointer(reader, 2, NULL, FILE_BEGIN);
    cut("readonly", reader);
    CloseHandle(reader);
    CloseHandle(file);
    SetLastError(MARK);
    put_value("closed result", (DWORD)SetEndOfFile(file));
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    put_value("bad result", (DWORD)SetEndOfFile((HANDLE)0x1234));
    put_value(" error", GetLastError());
    put("\r\n");
    put_value("delete", (DWORD)DeleteFileA(NAME));
    put("\r\n");
    put("setend: end\r\n");
    ExitProcess(42);
}
