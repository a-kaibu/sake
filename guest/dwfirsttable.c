/*
 * DirectWrite の書体の方法が最後のエラーを 0 にする呼び出し: dwfirstface と同じ準備の後、表・輪郭・寸法の順。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfirstface.h"

void entry(void) {
    begin_first("dwfirsttable");
    twice("table", table);
    twice("outline", outline);
    twice("design", design);
    end_first("dwfirsttable");
    ExitProcess(42);
}
