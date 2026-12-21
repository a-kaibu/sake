/*
 * スレッドの望みの CPU と利用者の言語の縦断シナリオ (kernel32 の SetThreadIdealProcessor・GetUserDefaultLangID)。古い体験版 (113f) は、CPU の数
 * だけ作ったスレッドを 0 から順の CPU に、音のスレッドを最後の CPU に寄せ、GetUserDefaultLangID で言語を見る。
 *
 * スレッドの始めの望みの CPU は Windows が順に割り当てて実行ごとに変わるので、CPU の数より小さいかだけを書く。機械の CPU の数で
 * 答えが変わる番号は、プロセスのマスクから数えた CPU の数 (limit) を渡して問う。言語は機械の設定で変わるので、GetSystemDefaultLangID と同じかだけを書く。各行の前に最後のエラーを 1234 にする。
 */
#include "out.h"

IMPORT DWORD WINAPI SetThreadIdealProcessor(HANDLE thread, DWORD processor);
IMPORT DWORD WINAPI SetThreadAffinityMask(HANDLE thread, DWORD mask);
IMPORT BOOL WINAPI GetProcessAffinityMask(HANDLE process, DWORD *process_mask, DWORD *system_mask);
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
    DWORD mask = 0;
    DWORD system = 0;
    DWORD limit = 0;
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
    ideal("ask.65", thread, 65);
    ideal("ask.7fffffff", thread, 0x7FFFFFFFu);
    ideal("ask.80000000", thread, 0x80000000u);
    ideal("ask.fffffffe", thread, 0xFFFFFFFEu);
    GetProcessAffinityMask(GetCurrentProcess(), &mask, &system);
    while (limit < 32 && (mask >> limit) & 1u) {
        limit++;
    }
    ideal("set.limit", thread, limit);
    ideal("set.limit.after", thread, 32);
    ideal("set.31", thread, 31);
    SetLastError(MARK);
    answer("affinity.0", SetThreadAffinityMask(thread, 1) != 0);
    ideal("affinity.0.ask", thread, 32);
    ideal("affinity.0.set.2", thread, 2);
    ideal("affinity.0.after", thread, 32);
    SetLastError(MARK);
    answer("affinity.whole", SetThreadAffinityMask(thread, mask));
    ideal("affinity.whole.ask", thread, 32);
    ideal("affinity.whole.set.3", thread, 3);
    SetLastError(MARK);
    answer("affinity.8", SetThreadAffinityMask(thread, 8) == mask);
    ideal("affinity.8.ask", thread, 32);
    SetLastError(MARK);
    answer("affinity.6", SetThreadAffinityMask(thread, 6));
    ideal("affinity.6.ask", thread, 32);
    ideal("affinity.6.set.0", thread, 0);
    ideal("affinity.6.set.1", thread, 1);
    ideal("affinity.6.set.3", thread, 3);
    ideal("affinity.6.set.2", thread, 2);
    ideal("affinity.6.after", thread, 32);
    SetLastError(MARK);
    answer("current.small", SetThreadIdealProcessor(GetCurrentThread(), 1) < 32);
    ideal("current.again", GetCurrentThread(), 0);
    ideal("null", NULL, 0);
    ideal("process", GetCurrentProcess(), 0);
    ideal("null.33", NULL, 33);
    ResumeThread(thread);
    line("worker.wait", WaitForSingleObject(thread, INFINITE));
    ideal("ended.ask", thread, 32);
    ideal("ended.set.1", thread, 1);
    ideal("ended.after", thread, 32);
    ideal("ended.minus", thread, 0xFFFFFFFFu);
    SetLastError(MARK);
    answer("language.is_system", GetUserDefaultLangID() == GetSystemDefaultLangID());
    put("idealproc: end\r\n");
    ExitProcess(42);
}
