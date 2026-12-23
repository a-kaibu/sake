/*
 * OutputDebugStringA (kernel32) の縦断シナリオ。guest/dbgstrv.c と同じことを、バイトの文字列で行う。
 */
#define PRINT OutputDebugStringA
#define NAME "dbgstrb"
#define TEXT(text) text
typedef char UNIT;
/* ちょうど 2 ページ。最後の単位の次は読めない。 */
#define UNITS 0x2000u
#include "dbgstrv.c"
