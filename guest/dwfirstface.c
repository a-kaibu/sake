/*
 * DirectWrite の書体の方法が、最後のエラーを 0 にするのはどの呼び出しか。CI の Windows では、プロセスで初めて使う部分だけが 0 にする。
 *
 * 集まり・家族・書体・実体・字の番号・寸法・表・輪郭・情報の文字列の順で、同じ呼び出しを二度ずつ行い、最後のエラーを書く。
 * 初めの GetDesignGlyphMetrics・TryGetFontTable・GetGlyphRunOutline の順は、名前の終わりが違うゲスト (dwfirsttable・dwfirstoutline) で入れ替える。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfirstface.h"

void entry(void) {
    begin_first("dwfirstface");
    twice("design", design);
    twice("table", table);
    twice("outline", outline);
    end_first("dwfirstface");
    ExitProcess(42);
}
