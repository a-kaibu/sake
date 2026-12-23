/*
 * 部品の表を初めて読んだときの最後のエラーが、最後の CoUninitialize の後でまた残るかの測定。登録されていない形式への CanConvert と、
 * 登録されていない名前の覚え書きの塊も尋ねる。手順は wicloaded.h。
 */
#include "wicloaded.h"

static const GUID NOBODY = {0x12345678, 0x1234, 0x5678, {1, 2, 3, 4, 5, 6, 7, 8}};

static void leave(void) {
    loaded();
    line("released", RELEASE(wic));
    SetLastError(MARK);
    CoUninitialize();
    line("uninitialized", GetLastError());
    loaded();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    can("bgra", F_BGR24, F_BGRA);
    turns("nobody", F_BGR24, &NOBODY);
    turns("nobody", F_BGR24, &NOBODY);
    leave();
    wic = factory();
    can("bgra", F_BGR24, F_BGRA);
    can("bgra", F_BGR24, F_BGRA);
    turns("nobody", F_BGR24, &NOBODY);
    turns("nobody", F_BGR24, &NOBODY);
    asked(2, "/none");
    asked(2, "/hIST");
    leave();
    wic = factory();
    asked(2, "/none");
    asked(2, "/hIST");
    opened(3);
    can("bgra", F_BGR24, F_BGRA);
    leave();
    put("wiclisted: end\r\n");
    ExitProcess(42);
}
