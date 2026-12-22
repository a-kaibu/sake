/*
 * DirectWrite のシステムの書体の集まり (IDWriteFactory::GetSystemFontCollection) の全ての家族と書体。
 *
 * - family.N 地域="名前"...: 家族の順の名前。
 * - font.N.M w= st= sy= sim= sym= m=...: 家族の書体の太さ・幅・傾き・模倣・記号か・寸法 (設計の単位の 10 語)。
 * - face.N.M 地域="名前"...: 書体の名前。
 * - file.N.M type= index= glyphs= path=: 書体のファイル。配布物 (WINDOWSAPPS) の中のファイルは、版で変わる置き場所を除いた名前。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwall.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwfonts");
    put_collection();
    put("dwfonts: done\r\n");
    ExitProcess(42);
}
