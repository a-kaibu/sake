"""IME の状態の窓を出す設定 (SPI_GETSHOWIMEUI) を決める: 引数が無ければ切り、`show` なら出す。

切れていないと、フォーカスの移りで WM_IME_NOTIFY (IMN_OPENSTATUSWINDOW と IMN_CLOSESTATUSWINDOW) が届き、最後のエラーも変わる。CI の Windows は、
初めの窓のゲストを動かした後のどこかで、自分でこの設定を切る。記録はその後の状態で測ったので、選んだゲストだけを動かす run では、届くはずの
ない WM_IME_NOTIFY が届き、前のゲストの全てを動かし直していた (2026-12-22、createvis・ctlpaint・fullwin・showplain・swphide、45〜100 秒)。
"""

import ctypes
import sys

SPI_GETSHOWIMEUI = 0x006E
SPI_SETSHOWIMEUI = 0x006F


def shown(user32):
    value = ctypes.c_int(-1)
    if not user32.SystemParametersInfoW(SPI_GETSHOWIMEUI, 0, ctypes.byref(value), 0):
        raise ctypes.WinError(ctypes.get_last_error())
    return value.value


def settle(user32, wanted):
    before = shown(user32)
    if not user32.SystemParametersInfoW(SPI_SETSHOWIMEUI, int(wanted), None, 0):
        raise ctypes.WinError(ctypes.get_last_error())
    print(f"IME の状態の窓を出す設定: {before} -> {shown(user32)}")
    return shown(user32) == int(wanted)


if __name__ == "__main__":
    sys.exit(0 if settle(ctypes.WinDLL("user32", use_last_error=True), sys.argv[1:] == ["show"]) else 1)
