/*
 * スレッドの望みの CPU と利用者の言語の縦断シナリオ (kernel32 の SetThreadIdealProcessor・GetUserDefaultLangID)。古い体験版 (113f) は、CPU の数
 * だけ作ったスレッドを 0 から順の CPU に、音のスレッドを最後の CPU に寄せ、GetUserDefaultLangID で言語を見る。
 *
 * スレッドの始めの望みの CPU は Windows が順に割り当てて実行ごとに変わるので、CPU の数より小さいかだけを書く。4 から 31 の CPU は機械の CPU の数で
 * 答えが変わるので問わない。言語は機械の設定で変わるので、GetSystemDefaultLangID と同じかだけを書く。各行の前に最後のエラーを 1234 にする。
 */
#include "out.h"

IMPORT DWORD WINAPI SetThreadIdealProcessor(HANDLE thread, DWORD processor);
IMPORT DWORD WINAPI SetThreadAffinityMask(HANDLE thread, DWORD mask);
IMPORT HANDLE WINAPI GetCurrentThread(void);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT HANDLE WINAPI CreateThread(LPVOID security, DWORD stack, DWORD(WINAPI *start)(LPVOID), LPVOID parameter, DWORD flags,
                                  DWORD *id);
IMPORT DWORD WINAPI ResumeThread(HANDLE thread);
IMPORT unsigned short WINAPI GetUserDefaultLangID(void);
IMPORT unsigned short WINAPI GetSystemDefaultLangID(void);

#define MARK 1234u
#define CREATE_SUSPENDED 0x4u
#define INFINITE 0xFFFFFFFFu

static DWORD WINAPI worker(LPVOID parameter) {
    (void)parameter;
    return 9;
}

static void answer(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void ideal(const char *name, HANDLE thread, DWORD processor) {
    SetLastError(MARK);
    answer(name, SetThreadIdealProcessor(thread, processor));
}

void entry(void) {
    HANDLE thread;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("idealproc: start\r\n");
    thread = CreateThread(NULL, 0, worker, NULL, CREATE_SUSPENDED, NULL);
    SetLastError(MARK);
    answer("first.small", SetThreadIdealProcessor(thread, 0) < 32);
    ideal("set.1", thread, 1);
    ideal("set.2", thread, 2);
    ideal("set.3", thread, 3);
    ideal("ask.32", thread, 32);
    ideal("ask.32.again", thread, 32);
    ideal("set.33", thread, 33);
    ideal("set.64", thread, 64);
    ideal("set.minus", thread, 0xFFFFFFFFu);
    ideal("after.refused", thread, 32);
    SetLastError(MARK);
    answer("affinity.0", SetThreadAffinityMask(thread, 1) != 0);
    ideal("affinity.0.ask", thread, 32);
    ideal("affinity.0.set.2", thread, 2);
    ideal("affinity.0.after", thread, 32);
    SetLastError(MARK);
    answer("current.small", SetThreadIdealProcessor(GetCurrentThread(), 1) < 32);
    ideal("current.again", GetCurrentThread(), 0);
    ideal("null", NULL, 0);
    ideal("process", GetCurrentProcess(), 0);
    ideal("null.33", NULL, 33);
    ResumeThread(thread);
    line("worker.wait", WaitForSingleObject(thread, INFINITE));
    ideal("ended", thread, 0);
    ideal("ended.ask", thread, 32);
    SetLastError(MARK);
    answer("language.is_system", GetUserDefaultLangID() == GetSystemDefaultLangID());
    put("idealproc: end\r\n");
    ExitProcess(42);
}
