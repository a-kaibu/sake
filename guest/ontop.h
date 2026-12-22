/*
 * WindowFromPoint で自分のウィンドウを尋ねる前に、点 (x, y) を覆う他のプロセスのウィンドウより前へ出す。
 *
 * 前面を取れない実行 (CI の Windows のコンソールの窓が前面のまま残る) では、見せたポップアップが前面のウィンドウの下に入る。覆われて
 * いなければ何もしない。
 */
IMPORT BOOL WINAPI SetWindowPos(HWND window, HWND after, int x, int y, int cx, int cy, UINT flags);

static void on_top(HWND hwnd, LONG x, LONG y) {
    POINT at;
    at.x = x;
    at.y = y;
    if (WindowFromPoint(at) != hwnd) {
        SetWindowPos(hwnd, (HWND)-1, 0, 0, 0, 0, 0x13);
    }
}
