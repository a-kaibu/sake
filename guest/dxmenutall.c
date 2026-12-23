/*
 * コンボボックスの高さが 21 になる書体 (MS UI Gothic 10 ポイント) の、見えるモーダルのダイアログの作り方と押下を問うゲスト (体験版 4907 の
 * 起動メニューの形)。画素は guest/comboface.c が確かめるので書かない。中身は guest/dxmenu.h。
 */
#define GUEST_NAME "dxmenutall"
#define REAL_INPUT 0
#define PIXELS 0
#define SAKE_FONT 0
#define MOVE_FLAGS 0x0001u
#include "dxmenu.h"
