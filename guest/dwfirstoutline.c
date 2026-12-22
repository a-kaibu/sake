/*
 * DirectWrite の書体の方法が最後のエラーを 0 にする呼び出し: dwfirstface と同じ準備の後、輪郭・表・寸法の順。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfirstface.h"

void entry(void) {
    begin_first("dwfirstoutline");
    twice("outline", outline);
    twice("table", table);
    twice("design", design);
    end_first("dwfirstoutline");
    ExitProcess(42);
}
