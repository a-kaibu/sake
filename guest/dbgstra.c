/*
 * OutputDebugStringA (kernel32) の縦断シナリオ。guest/dbgstrw.c と同じことを、バイトの文字列で行う。
 */
#define PRINT OutputDebugStringA
#define NAME "dbgstra"
#define TEXT(text) text
typedef char UNIT;
/* ちょうど 2 ページ。最後の単位の次は読めない。 */
#define UNITS 0x2000u
#define JAPANESE "\x82\xb3\x82\xaf\n"
#include "dbgstrw.c"
