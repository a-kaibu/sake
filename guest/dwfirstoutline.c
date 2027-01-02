/*
 * DirectWrite の書体の方法が最後のエラーを 0 にする呼び出し: dwfirstface と同じ準備の後、輪郭・寸法・表・ファイルの順。
 *
 * 輪郭・寸法・表の初めの呼び出しが最後のエラーを 0 にするかは、書体の貯えの係 (FontCache) がそのデータを持つかで変わる
 * (docs/measured/dwrite.md)。その三つの初めの呼び出しの値は、0 か据えた値のままなら `?` と書いて比べない。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfirstface.h"

/* 初めの呼び出しの最後のエラーは FontCache しだい。二度目は変わらない。 */
static void twice_cached(const char *name, HRESULT (*body)(void)) {
    HRESULT hr;
    DWORD error;
    SetLastError(MARK);
    hr = body();
    error = GetLastError();
    if (error == 0 || error == MARK) {
        put(name);
        put("=");
        put_hex((DWORD)hr);
        put(" error=?\r\n");
    } else {
        SetLastError(error);
        result(name, hr);
    }
    SetLastError(MARK);
    hr = body();
    result(name, hr);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_first("dwfirstoutline");
    twice_cached("outline", outline);
    twice_cached("design", design);
    twice_cached("table", table);
    twice("files", files);
    twice("loader", loaded);
    twice("analyze", analyzed);
    end_first("dwfirstoutline");
    ExitProcess(42);
}
