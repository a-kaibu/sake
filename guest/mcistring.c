/*
 * MCI の文字列の命令の縦断シナリオ (winmm の mciSendStringA)。NScripter は起動で開いていない別名の動画を
 * "stop myavi" と "close myavi" で止めて閉じる。
 *
 * - 開いていない別名への stop・close・status (wait あり・なし)、別の別名 (nscrwave)。
 * 答えの入れ物は 'Z' で埋めてから渡し、答えと最後のエラーと入れ物の初めの 8 バイトを書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef unsigned int UINT;

IMPORT DWORD WINAPI mciSendStringA(const char *command, char *answer, UINT size, HANDLE callback);

#define MARK 1234u

static void send(const char *name, const char *command, int with_answer) {
    char answer[16];
    DWORD result;
    int i;
    for (i = 0; i < 16; i++) {
        answer[i] = 'Z';
    }
    SetLastError(MARK);
    result = mciSendStringA(command, with_answer ? answer : NULL, with_answer ? 16 : 0, NULL);
    put(name);
    put("=");
    put_hex(result);
    put(" error=");
    put_hex(GetLastError());
    put(" answer=");
    for (i = 0; i < 8; i++) {
        put_hex((unsigned char)answer[i]);
        put(i < 7 ? "," : "\r\n");
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mcistring: start\r\n");
    send("stop", "stop myavi", 0);
    send("close", "close myavi", 0);
    send("stop.wait", "stop myavi wait", 0);
    send("close.wait", "close myavi wait", 0);
    send("stop.answer", "stop myavi", 1);
    send("status", "status myavi mode wait", 1);
    send("wave.stop", "stop nscrwave", 0);
    send("wave.close", "close nscrwave", 0);
    put("mcistring: end\r\n");
    ExitProcess(42);
}
