/*
 * 画面の合成 (DWM) が枠のある窓を作った後に投函する WM_DWMNCRENDERINGCHANGED を、届くまで待つ。投函は合成のプロセスが行うので、
 * 作った直後の取り出しに間に合わない実行がある。取り出さずに待つので、後の取り出しの記録に現れる。
 */
#define WM_DWMNCRENDERINGCHANGED 0x031Fu

IMPORT void WINAPI Sleep(DWORD milliseconds);

static void composed(HWND target) {
    MSG msg;
    int i;
    for (i = 0; i < 500 && !PeekMessageA(&msg, target, WM_DWMNCRENDERINGCHANGED, WM_DWMNCRENDERINGCHANGED, 0); i++) {
        Sleep(10);
    }
}
