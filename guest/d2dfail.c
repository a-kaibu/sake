/*
 * ウィンドウの描画先と合わせた描画先の、失敗や普段と違う状態の戻り値。見えないウィンドウと無くなったウィンドウの
 * CheckWindowState と EndDraw と Resize、使い方と機能の度合いを頼む IsSupported。
 */
#include "d2dtarget.h"

#define HIDE 0
#define MINIMIZE 6
#define RESTORE 9

IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);

static void cycle(const char *name, void *target) {
    static const DWORD size[2] = {32, 16};
    line(name, SLOT(CALL0, target, TARGET_CHECK_WINDOW_STATE)(target));
    begin(target);
    line("end", end(target));
    line("resize", SLOT(CALL1, target, TARGET_RESIZE)(target, (DWORD)size));
    begin(target);
    line("end.resized", end(target));
}

static void supported(const char *name, void *target) {
    static const DWORD kinds[] = {0, 1, 2}, usages[] = {0, 1, 2, 3}, levels[] = {0, 0x9100, 0x9300, 0xA000, 0xB000, 0x1234};
    DWORD properties[7] = {0, 0, 0, 0, 0, 0, 0}, i, j, k;
    for (i = 0; i < 3; i++) {
        for (j = 0; j < 4; j++) {
            for (k = 0; k < 6; k++) {
                properties[0] = kinds[i];
                properties[5] = usages[j];
                properties[6] = levels[k];
                words("asked", properties, 7);
                line(name, SLOT(CALL1, target, TARGET_IS_SUPPORTED)(target, (DWORD)properties));
            }
        }
    }
}

void entry(void) {
    void *target, *compatible = UNTOUCHED;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    target_start("d2dfail");
    target = target_new();
    supported("window.supported", target);
    line("compatible", SLOT(CALL5, target, TARGET_CREATE_COMPATIBLE_RENDER_TARGET)(target, 0, 0, 0, 0, (DWORD)&compatible));
    supported("compatible.supported", compatible);
    release_line("compatible.release", compatible);
    ShowWindow(window, HIDE);
    cycle("hidden", target);
    ShowWindow(window, SW_SHOW);
    ShowWindow(window, MINIMIZE);
    cycle("minimized", target);
    ShowWindow(window, RESTORE);
    cycle("restored", target);
    line("destroy", DestroyWindow(window) != 0);
    cycle("destroyed", target);
    release_line("target.release", target);
    target_end("d2dfail");
    ExitProcess(42);
}
