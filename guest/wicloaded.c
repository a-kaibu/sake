/*
 * 最後の CoUninitialize が windowscodecs と oleaut32 を降ろすか、降ろした後で「プロセスで初めて」の最後のエラーがもう一度残るかの測定。
 *
 * 一巡 (round) は、工場を作り、PNG と GIF を二度ずつ開き、名前で覚え書きを探し、全て放して CoUninitialize する。巡りの間で、
 * windowscodecs と oleaut32 を名前で読み込む。kept は工場を放さずに CoUninitialize する。終わりの二巡は CMYK への変換と、XMP の塊と "/" で始まらない名前の尋ねも
 * する。手順は wicloaded.h。
 */
#include "wicloaded.h"

static void round(const char *name, int release, int cmyk) {
    put("round ");
    put(name);
    put("\r\n");
    loaded();
    wic = factory();
    opened(3);
    opened(3);
    opened(2);
    opened(2);
    if (cmyk) {
        ink();
        ink();
        noted("/iTXt/xmp");
        noted("none");
    }
    loaded();
    if (release) {
        line("released", RELEASE(wic));
    }
    SetLastError(MARK);
    CoUninitialize();
    line("uninitialized", GetLastError());
    loaded();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    round("first", 1, 0);
    round("second", 1, 0);
    round("kept", 0, 0);
    round("after kept", 1, 0);
    LoadLibraryA("oleaut32.dll");
    round("oleaut32", 1, 0);
    LoadLibraryA("windowscodecs.dll");
    round("windowscodecs", 1, 0);
    round("ink", 1, 1);
    round("after ink", 1, 1);
    put("wicloaded: end\r\n");
    ExitProcess(42);
}
