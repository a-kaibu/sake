/*
 * guest/showframed.c と同じ隠れたメニューつきのウィンドウを、SW_SHOWNORMAL で見せる (7-Zip File Manager が保存した置き場で
 * 主ウィンドウを初めて見せるときの指定)。書くものは showframed と同じで、前面に出た後に取り出すメッセージは
 * カーソルの位置で変わるので取り出さない。
 */
#define SHOW_COMMAND 1
#define PEEK_LIMIT 0
#include "showframed.c"
