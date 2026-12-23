/*
 * プロセスで初めの GetFileTitleW が NULL の道筋のときの最後のエラーと、その次の空の道筋の最後のエラーを問うゲスト。空の道筋が
 * 初めのときは guest/filetitle.h の `first` の行が問う。
 */
#include "out.h"

IMPORT short WINAPI GetFileTitleW(const unsigned short *file, unsigned short *title, unsigned short size);

static unsigned short title[16];

static void ask(const char *name, const unsigned short *file) {
    int answer;
    DWORD error;
    SetLastError(1234);
    answer = GetFileTitleW(file, title, 16);
    error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)answer);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

void entry(void) {
    static const unsigned short empty[1] = {0};
    static const unsigned short name[2] = {'a', 0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    ask("null.first", 0);
    ask("null.again", 0);
    ask("empty.first", empty);
    ask("empty.again", empty);
    ask("name", name);
    ask("empty.after", empty);
    ExitProcess(42);
}
