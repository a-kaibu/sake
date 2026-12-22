/*
 * 隠れたメニューつきのウィンドウを 800x600 の全画面のポップアップにする所まで (guest/fullpop.c と guest/fulldraw.c が共に使う)。
 *
 * 体験版 4025deebff58 (看護戦隊ナースレンジャー) は、SetWindowPos(HWND_NOTOPMOST、旗 0) で活性にした隠れたウィンドウ (使えない
 * 入力欄の子がある) を、ChangeDisplaySettingsA(DEVMODEA {dmSize 0x9C、dmFields DM_PELSWIDTH | DM_PELSHEIGHT、800x600},
 * CDS_FULLSCREEN) の後に SetWindowLongA(GWL_STYLE) で枠の無い 0x86000000 にし、SetWindowPos(HWND_TOPMOST、0,0,806,606、旗 0) で
 * 動かし、SetMenu(NULL) でメニューを外し、ShowWindow(SW_HIDE) の後で見せる。同じ順に呼ぶ (窓を作って置く所は guest/trialpop.h)。
 *
 * 書くものは guest/trialpop.h と同じ。替えた画面の大きさは、CDS_FULLSCREEN なのでプロセスが終わると戻る。
 *
 * 画面の大きさを替えるので CI の Windows の仮想機だけで動かす (人の使う PC では動かさない)。
 */
#ifndef SAKE_GUEST_FULLPOP_H
#define SAKE_GUEST_FULLPOP_H

#include "trialpop.h"

IMPORT LONG WINAPI ChangeDisplaySettingsA(void *mode, DWORD flags);

#define WS_FULL 0x86000000u
#define HWND_TOPMOST ((HWND)-1)
#define CDS_FULLSCREEN 4u

/* 全画面のポップアップにして、隠したままにする。 */
static void go_full(void) {
    unsigned char mode[0x9C];
    unsigned int i;
    open_popup();
    for (i = 0; i < sizeof mode; i++) {
        mode[i] = 0;
    }
    *(unsigned short *)(mode + 36) = sizeof mode;
    *(DWORD *)(mode + 40) = 0x00180000u;
    *(DWORD *)(mode + 108) = 800;
    *(DWORD *)(mode + 112) = 600;
    call("display");
    switched = 1;
    done("display", (DWORD)ChangeDisplaySettingsA(mode, CDS_FULLSCREEN));
    call("style");
    done("style", (DWORD)SetWindowLongA(window, GWL_STYLE, (LONG)WS_FULL));
    call("topmost");
    done("topmost", (DWORD)SetWindowPos(window, HWND_TOPMOST, 0, 0, 806, 606, 0));
    call("menu");
    done("menu", (DWORD)SetMenu(window, NULL));
    call("hide");
    done("hide", (DWORD)ShowWindow(window, SW_HIDE));
}

#endif
