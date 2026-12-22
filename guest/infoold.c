/*
 * 古い Windows 向けの exe (サブシステムの版 4.0) の GetWindowInfo (user32) の wCreatorVersion と、様式ごとの枠の幅・ウィンドウの長方形。
 */
#include "wintree.h"

IMPORT BOOL WINAPI GetWindowInfo(HWND hwnd, DWORD *info);

void entry(void) {
    static const DWORD styles[] = {WS_POPUP, 0x80800000u, 0x80400000u, 0x80040000u, 0x80C80000u, 0x00CF0000u, 0x00CA0000u};
    int i;
    int j;
    plant();
    put("infoold: start\r\n");
    for (i = 0; i < 7; i++) {
        DWORD fields[15];
        HWND hwnd = planted(0, styles[i], 40, 50, 300, 200, NULL);
        fields[0] = 60;
        GetWindowInfo(hwnd, fields);
        put_hex(styles[i]);
        for (j = 1; j < 14; j++) {
            put(" ");
            put_hex(fields[j]);
        }
        put(" version ");
        put_hex(fields[14] >> 16);
        put("\r\n");
    }
    put("infoold: end\r\n");
    ExitProcess(42);
}
