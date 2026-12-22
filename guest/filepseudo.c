/*
 * 疑似ハンドル (現在のプロセス -1 = INVALID_HANDLE_VALUE、現在のスレッド -2) と NULL を渡した
 * ReadFile・WriteFile・SetEndOfFile (kernel32)。体験版 2037 (Softpal) は、開けなかったファイルの INVALID_HANDLE_VALUE で
 * ReadFile を呼ぶ。答えと最後のエラー、転送量の出力先、バッファの中身が変わらないかを書く。
 */
#include "out.h"

IMPORT BOOL WINAPI SetEndOfFile(HANDLE file);

#define MARK 1234u
#define FILL 0xCCCCCCCCu

static void result(const char *name, HANDLE handle, BOOL got, DWORD count, DWORD word) {
    DWORD error = GetLastError();
    put(name);
    put(" handle=");
    put_hex((DWORD)handle);
    put(" got=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(error);
    put(" count=");
    put_hex(count);
    put(" word=");
    put_hex(word);
    put("\r\n");
}

void entry(void) {
    static const DWORD handles[] = {0xFFFFFFFFu, 0xFFFFFFFEu, 0u};
    DWORD i, count, word;
    BOOL got;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("filepseudo: start\r\n");
    for (i = 0; i < sizeof handles / sizeof handles[0]; i++) {
        HANDLE handle = (HANDLE)handles[i];
        count = FILL;
        word = FILL;
        SetLastError(MARK);
        got = ReadFile(handle, &word, 4, &count, NULL);
        result("read", handle, got, count, word);
        count = FILL;
        SetLastError(MARK);
        got = ReadFile(handle, &word, 0, &count, NULL);
        result("read.zero", handle, got, count, word);
        count = FILL;
        SetLastError(MARK);
        got = ReadFile(handle, NULL, 4, &count, NULL);
        result("read.null", handle, got, count, word);
        count = FILL;
        SetLastError(MARK);
        got = WriteFile(handle, &word, 4, &count, NULL);
        result("write", handle, got, count, word);
        count = FILL;
        SetLastError(MARK);
        got = WriteFile(handle, &word, 0, &count, NULL);
        result("write.zero", handle, got, count, word);
        SetLastError(MARK);
        got = SetEndOfFile(handle);
        result("end", handle, got, FILL, word);
    }
    put("filepseudo: end\r\n");
    ExitProcess(42);
}
