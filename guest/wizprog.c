/*
 * 見えるウィザードの「インストール中」のページの、進み具合の棒 (msctls_progress32 を元にしたクラス) の縦断シナリオ。体験版 c02c の Inno Setup は、
 * 見えないページに 487x19 の棒を作り、範囲を 0〜65535 にして、写すファイルが進むごとに位置を送る。
 *
 * 棒は、位置が進むと 500 ms かけて伸び (番号 2 のタイマー)、1 秒休むごとに (番号 3 のタイマー) 光が左から右へ流れる。タイマーが届く時刻は
 * 実行ごとに違うので、棒の手続きは届いたタイマーを数えるだけで元の手続きに渡さず (held)、決まった数だけ自分で渡して、描いた絵の要約を書く。
 * 伸びる途中の幅は、GetTickCount で計った前後の時刻のどこかの、まっすぐ伸びる式の幅かだけを書く。
 * 部品は guest/wizmeter.h、資源は guest/wizprog.rc (Common-Controls 6 の manifest)。
 */
#define SCENARIO "wizbar"
#include "wizmeter.h"

static void part_info(const char *name) {
    RECT rect;
    GetClientRect(bar, &rect);
    put(name);
    put_rect(" client", &rect);
    put("\r\n");
}

void entry(void) {
    BITMAPINFO1 info = {40, WIDE, -TALL, 1, 32, 0, 0, 0, 0, 0, 0, {0}};
    WNDCLASSA class;
    HWND inner;
    HWND page;
    int i;
    (void)&focus;
    (void)&picture;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    module = GetModuleHandleA(NULL);
    activate_varies = 1;
    form = open_wizard(&inner);
    memory = CreateCompatibleDC(NULL);
    SelectObject(memory, CreateDIBSection(NULL, &info, 0, (void **)&bits, NULL, 0));
    class_info("bar.own", module, "msctls_progress32", &class);
    class_info("bar.null", NULL, "MSCTLS_PROGRESS32", &class);
    logging = 1;
    inherit("msctls_progress32", "SakeBar", bar_proc, 5, 5);
    page = window("page", 3, "SakePage", 0, WS_PAGE, "", 47, 66, WIDE, 219, inner);
    bar = window("bar", 5, "SakeBar", 0, 0x44000001u, "", 0, 39, WIDE, TALL, page);
    part_info("bar");
    held = 1;
    tell("range.first", PBM_GETRANGE, 0, 0);
    tell("range", PBM_SETRANGE, 0, (LPARAM)0xFFFF0000u);
    tell("range.again", PBM_SETRANGE, 0, (LPARAM)0xFFFF0000u);
    tell("range.low", PBM_GETRANGE, 1, 0);
    tell("range.high", PBM_GETRANGE, 0, 0);
    tell("state", PBM_GETSTATE, 0, 0);
    tell("code", WM_GETDLGCODE, 0, 0);
    tell("text", WM_GETTEXTLENGTH, 0, 0);
    tell("font.none", 0x31u, 0, 0);
    tell("app", 0xBE10u, 1, 0);
    tell("hidden", PBM_SETPOS, 0x3000, 0);
    rest("hidden.rest", 1300);
    reveal(bar);
    reveal(page);
    deliver();
    shot("shown");
    middle();
    rest("shown.rest", 1300);
    logging = 0;
    steps("shown.move", 2, 2);
    steps("shown.light", 3, 1);
    steps("shown.light.move", 2, 2);

    go("less", 0x1000);
    middle();
    go("zero", 0);
    rest("zero.rest", 1300);
    steps("zero.light", 3, 1);
    steps("zero.move", 2, 3);

    logging = 1;
    go("first", 0x4000);
    step(2);
    logging = 0;
    grow("first.grow", 0, 0x4000, 8);
    settle("first.end");
    rest("first.after", 200);
    rest("first.rest", 1300);
    steps("first.light", 3, 1);
    rest("first.lit", 200);
    for (i = 0; i < 3; i++) {
        steps("first.move", 2, 4);
        middle();
    }
    steps("first.move", 2, 14);
    rest("first.gone", 200);
    rest("first.again", 1300);

    /* 光が流れている間に伸びる。 */
    steps("second.light", 3, 1);
    steps("second.move", 2, 8);
    go("second", 0x8000);
    Sleep(600);
    steps("second.move", 2, 3);
    go("second.less", 0x6000);
    steps("second.move", 2, 2);
    go("second.same", 0x6000);
    steps("second.move", 2, 20);
    rest("second.gone", 200);

    /* 光の休みの間に、300 ms ごとに少しずつ進む。 */
    rests = 0;
    for (i = 1; i <= 6; i++) {
        SendMessageA(bar, PBM_SETPOS, 0x6000 + (DWORD)i * 0x100, 0);
        rest("third.rest", 300);
    }
    settle("third.end");
    steps("third.light", 3, 1);
    steps("third.move", 2, 4);

    /* 光が流れている間にいっぱいになる。 */
    go("full", 0xFFFF);
    Sleep(600);
    steps("full.move", 2, 60);
    rest("full.rest", 1500);
    steps("full.light", 3, 1);
    steps("full.light.move", 2, 2);
    go("over", 0x1FFFF);
    go("under", 0xFFFFFFFFu);
    tell("under.get", PBM_GETPOS, 0, 0);

    /* 休みの間にいっぱいになる。 */
    go("small", 0x1000);
    rest("small.rest", 1300);
    steps("small.light", 3, 1);
    steps("small.move", 2, 16);
    go("last", 0xFFFF);
    grow("last.grow", 0x1000, 0xFFFF, 8);
    settle("last.end");
    rest("last.rest", 1500);
    go("reset", 0);
    logging = 1;
    call_begin("destroy");
    call_end("destroy", (DWORD)DestroyWindow(bar));
    put(SCENARIO ": end\r\n");
    ExitProcess(42);
}
