/*
 * 補助の鍵の設定を読んで変えるゲスト (user32 の SystemParametersInfoA)。Direct3D 9 の枠組み (DXUT) は起動で SPI_GETSTICKYKEYS・
 * SPI_GETTOGGLEKEYS・SPI_GETFILTERKEYS を読み、窓を作った後に、入っていない設定の近道の鍵 (HOTKEYACTIVE・CONFIRMHOTKEY) を消した旗を
 * SPI_SETSTICKYKEYS・SPI_SETTOGGLEKEYS・SPI_SETFILTERKEYS で渡す。
 *
 * 設定ごとに、読んだ値、変えた後に読んだ値、uiParam と cbSize が違うとき・出力先が NULL のとき・測っていない旗を渡したときの答えと、
 * 元に戻した後の値を書く。最初の設定がどの値でも比べられるように、始めに既定の値にして最後に元に戻す。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI SystemParametersInfoA(UINT action, UINT param, void *data, UINT ini);
IMPORT int WINAPI GetSystemMetrics(int index);

#define MARK 1234u

static DWORD words[8];

static void show(const char *name, UINT action, UINT param, DWORD size, void *data, int count) {
    BOOL done;
    DWORD error;
    int i;
    words[0] = size;
    SetLastError(MARK);
    done = SystemParametersInfoA(action, param, data, 0);
    error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)done);
    put(" error=");
    put_hex(error);
    for (i = 0; i < count; i++) {
        put(i == 0 ? " " : ",");
        put_hex(words[i]);
    }
    put("\r\n");
}

static void fill(DWORD value) {
    int i;
    for (i = 0; i < 8; i++) {
        words[i] = value;
    }
}

static void keys(const char *name, UINT get, UINT set, DWORD size, DWORD usual, DWORD quiet) {
    DWORD saved[8];
    int count = (int)size / 4;
    int i;
    put(name);
    put("\r\n");
    fill(0xCCCCCCCCu);
    words[0] = size;
    SystemParametersInfoA(get, size, words, 0);
    for (i = 0; i < 8; i++) {
        saved[i] = words[i];
    }
    words[1] = usual;
    if (count == 6) {
        words[2] = 1000;
        words[3] = 1000;
        words[4] = 500;
        words[5] = 0;
    }
    show(" usual", set, size, size, words, 0);
    fill(0xCCCCCCCCu);
    show(" get", get, size, size, words, count + 1);
    fill(0xCCCCCCCCu);
    show(" get.param0", get, 0, size, words, count + 1);
    fill(0xCCCCCCCCu);
    show(" get.param4", get, 4, size, words, count + 1);
    fill(0xCCCCCCCCu);
    show(" get.size4", get, size, 4, words, count + 1);
    show(" get.null", get, size, size, NULL, 0);
    fill(0xCCCCCCCCu);
    words[0] = size;
    SystemParametersInfoA(get, size, words, 0);
    words[1] = quiet;
    show(" set", set, size, size, words, 0);
    fill(0xCCCCCCCCu);
    show(" set.get", get, size, size, words, count + 1);
    words[1] = usual;
    show(" set.param0", set, 0, size, words, 0);
    fill(0xCCCCCCCCu);
    show(" set.param0.get", get, size, size, words, count + 1);
    words[1] = quiet;
    show(" set.size4", set, size, 4, words, 0);
    fill(0xCCCCCCCCu);
    show(" set.size4.get", get, size, size, words, count + 1);
    show(" set.null", set, size, size, NULL, 0);
    for (i = 0; i < 8; i++) {
        words[i] = saved[i];
    }
    show(" restore", set, size, size, words, 0);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("spikeys: start\r\n");
    GetSystemMetrics(0);
    keys("sticky", 0x3Au, 0x3Bu, 8, 0x1FA, 0x1F2);
    keys("toggle", 0x34u, 0x35u, 8, 0x3E, 0x32);
    keys("filter", 0x32u, 0x33u, 0x18, 0x7E, 0x72);
    put("spikeys: end\r\n");
    ExitProcess(42);
}
