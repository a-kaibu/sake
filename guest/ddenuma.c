/*
 * DirectDrawEnumerateA。体験版 b502b06fe9f1 (QLIE) は起動で画面のドライバーを列挙し、呼び戻しで GUID と説明と名前を控える。
 *
 * 呼び戻しの引数 (GUID が NULL か、説明、名前、文脈)、続ける答え (1) と止める答え (0) の数、最後のエラー (前に 1234)、呼び戻しの
 * 中のエラーが残るか、NULL の呼び戻しの答えを書く。説明は言語で違うので、始めの 8 バイトを 16 進で書く。
 */
#include "out.h"

typedef BOOL(WINAPI *CALLBACKA)(void *guid, char *description, char *name, void *context);
IMPORT DWORD WINAPI DirectDrawEnumerateA(CALLBACKA callback, void *context);

#define MARK 1234u

static int calls;
static BOOL answer_of;

static BOOL WINAPI each(void *guid, char *description, char *name, void *context) {
    DWORD i;
    calls++;
    line("  guid.null", guid == NULL);
    put("  description=");
    put(description);
    put("\r\n  name=");
    put(name);
    put("\r\n");
    line("  length", length(description));
    for (i = 0; i < 8 && description[i] != 0; i++) {
        line("  byte", (unsigned char)description[i]);
    }
    line("  context", (DWORD)context);
    line("  error", GetLastError());
    SetLastError(0x77);
    return answer_of;
}

static void run(const char *name, CALLBACKA callback, void *context, BOOL answer) {
    DWORD result;
    DWORD error;
    calls = 0;
    answer_of = answer;
    SetLastError(MARK);
    result = DirectDrawEnumerateA(callback, context);
    error = GetLastError();
    line(name, result);
    line("  after", error);
    line("  calls", (DWORD)calls);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddenuma: start\r\n");
    run("continue", each, (void *)0x1234567, 1);
    run("stop", each, NULL, 0);
    run("null", NULL, NULL, 0);
    put("ddenuma: exit\r\n");
    ExitProcess(42);
}
