/*
 * 標準入力とコマンド行を読むゲストの本体 (guest/stdinpipe.c はパイプ、guest/stdinnul.c は NUL を標準入力に渡されて動く)。
 */
#ifndef SAKE_GUEST_STDIN_H
#define SAKE_GUEST_STDIN_H

#include "out.h"

#define STD_INPUT_HANDLE ((DWORD)-10)
#define SENTINEL 0x1234u

IMPORT BOOL WINAPI PeekNamedPipe(HANDLE pipe, void *buffer, DWORD size, DWORD *read, DWORD *available, DWORD *left);
IMPORT BOOL WINAPI SetEndOfFile(HANDLE file);
IMPORT BOOL WINAPI FlushFileBuffers(HANDLE file);

static void put_answer(const char *name, DWORD answer, DWORD count) {
    DWORD error = GetLastError();
    line(name, answer);
    line(" count", count);
    line(" error", error);
}

/* 実行ファイルの名前の後だけを書く (置き場所は実行のたびに違う)。 */
static void put_arguments(void) {
    const char *text = GetCommandLineA();
    if (*text == '"') {
        text++;
        while (*text != 0 && *text != '"') {
            text++;
        }
        if (*text == '"') {
            text++;
        }
    } else {
        while (*text != 0 && *text != ' ') {
            text++;
        }
    }
    put("arguments=[");
    put(text);
    put("]\r\n");
}

__declspec(noreturn) static void read_all(void) {
    HANDLE in = GetStdHandle(STD_INPUT_HANDLE);
    LONGLONG size = 0x77;
    DWORD count = 0x77;
    DWORD available = 0x77;
    DWORD answer;
    int rounds;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put_arguments();
    SetLastError(SENTINEL);
    answer = GetFileType(in);
    put_answer("type", answer, 0);
    SetLastError(SENTINEL);
    answer = GetFileSize(in, &count);
    put_answer("size", answer, count);
    SetLastError(SENTINEL);
    answer = (DWORD)GetFileSizeEx(in, &size);
    put_answer("sizeex", answer, (DWORD)size);
    SetLastError(SENTINEL);
    answer = SetFilePointer(in, 0, NULL, 1);
    put_answer("seek.current", answer, 0);
    SetLastError(SENTINEL);
    answer = SetFilePointer(in, 5, NULL, 0);
    put_answer("seek.begin", answer, 0);
    SetLastError(SENTINEL);
    answer = SetFilePointer(in, 0, NULL, 2);
    put_answer("seek.end", answer, 0);
    SetLastError(SENTINEL);
    answer = (DWORD)SetEndOfFile(in);
    put_answer("setend", answer, 0);
    SetLastError(SENTINEL);
    answer = (DWORD)FlushFileBuffers(in);
    put_answer("flush", answer, 0);
    count = 0x77;
    SetLastError(SENTINEL);
    answer = (DWORD)WriteFile(in, "x", 1, &count, NULL);
    put_answer("write", answer, count);
    for (rounds = 0; rounds < 8; rounds++) {
        char text[6];
        count = 0x77;
        SetLastError(SENTINEL);
        answer = (DWORD)ReadFile(in, text, 5, &count, NULL);
        put_answer("read", answer, count);
        if (answer == 0 || count == 0 || count > 5) {
            break;
        }
        text[count] = 0;
        put(" [");
        put(text);
        put("]\r\n");
    }
    count = 0x77;
    SetLastError(SENTINEL);
    answer = (DWORD)ReadFile(in, NULL, 0, &count, NULL);
    put_answer("read.nothing", answer, count);
    SetLastError(SENTINEL);
    count = 0x77;
    answer = (DWORD)PeekNamedPipe(in, NULL, 0, &count, &available, NULL);
    put_answer("peek", answer, count);
    line(" available", available);
    ExitProcess(42);
}

#endif
