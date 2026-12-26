/*
 * comctl32 の PropertySheetA のシートとページと部品の位置が、ページのテンプレートの大きさと旗でどう決まるかを問うゲスト
 * (中身は guest/sheet.h)。ページの大きさ (ダイアログの単位) と旗を替えて開き、Cancel で閉じる。
 */
#include "sheet.h"

#define PSH_NOAPPLYNOW 0x80u
#define PSH_HASHELP 0x200u

static void sized(const char *name, DWORD flags, int pages_, WORD cx, WORD cy) {
    static const int cancel[] = {CANCEL, -1};
    body[7] = cx;
    body[8] = cy;
    run(name, flags, pages_, 0, cancel);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    answer = -1;
    put("sheetsize: start\r\n");
    sized("small", 0, 1, 80, 40);
    sized("wide", 0, 1, 300, 100);
    sized("tall", PSH_NOAPPLYNOW, 1, 150, 200);
    sized("help", PSH_HASHELP, 1, 200, 120);
    sized("plain", PSH_NOAPPLYNOW, 3, 200, 120);
    put("sheetsize: end\r\n");
    put_held();
    ExitProcess(42);
}
