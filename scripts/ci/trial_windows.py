#!/usr/bin/env python3
"""体験版の台本 (docs/trial-scenes/<sha>/plan.txt、書き方は scripts/ci/trial_scenes.py) を Windows 実機で動かし、着いた画面を記録する。

.github/workflows/trial-windows.yml が使い捨ての CI の Windows (windows-2025) で動かす。使う人の PC では動かさない (マウスと
キーボードを奪う)。

  trial_windows.py setup                         実機の用意: 画面の大きさ、日本の時間帯、exe の隣の manifest を読ませる設定
  trial_windows.py record <リポジトリ> <出力> <sha…>   体験版を取って展開し、台本を動かす。<出力>/<sha>/ に windows.txt (最後まで着いた
                                                 ときだけ)、log.txt (手順ごとの時刻と終わり方)、film.txt (変わった画面の時刻・大きさ・升の色) を書く。
                                                 成果物は公開なので、画面の絵は書かない

英語版の Windows で日本語のゲームを動かすため、exe の隣に activeCodePage ja-JP (コードページ 932) の manifest を置く。元の manifest の
他の設定は残す。着いた画面の上にゲームのダイアログの窓 (エラーの知らせなど) が出ていれば記録しない。
"""

import ctypes
import os
import re
import shutil
import struct
import subprocess
import sys
import tarfile
import tempfile
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import trial_install  # noqa: E402
import trial_scenes  # noqa: E402
import trial_store  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SCENES = os.path.join(ROOT, "docs", "trial-scenes")
# ボタンとキーを押している時間 (sake の側の crates/sake-host-native/src/scenes.rs と同じ)、画面を見る間隔。
HOLD, POLL = 0.08, 0.1
FILM_MOST = 160
SETTINGS = "http://schemas.microsoft.com/SMI/2019/WindowsSettings"


def with_codepage(xml):
    """manifest のテキスト (無ければ None) に、コードページ 932 の設定を足したもの。"""
    page = f'<activeCodePage xmlns="{SETTINGS}">ja-JP</activeCodePage>'
    block = f'<application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>{page}</windowsSettings></application>'
    if not xml or "<assembly" not in xml:
        return f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">\n{block}\n</assembly>\n'
    xml = re.sub(r"<(\w+:)?activeCodePage\b[^>]*>[^<]*</(\w+:)?activeCodePage>", "", xml)
    found = re.search(r"<(\w+:)?windowsSettings\b[^>/]*>", xml)
    if found:
        return xml[:found.end()] + page + xml[found.end():]
    end = xml.rindex("</")
    return xml[:end] + block + "\n" + xml[end:]


class Arrival:
    """前の操作の前の画面 `before` と違う画面が出て、still 秒の間 動かなくなったかを、届いた画面から順に決める。"""

    def __init__(self, before, still):
        self.before, self.still = before, still
        self.moved = before is None
        self.since, self.held = None, None

    def see(self, now, grid):
        """時刻 now の画面 grid (窓が無ければ None)。着いたら真。"""
        if grid is None or trial_scenes.blank(grid):
            self.moved = self.moved or grid is not None
            self.since = None
            return False
        self.moved = self.moved or not trial_scenes.same(self.before, grid)
        if not self.moved:
            return False
        if self.since is None or not trial_scenes.same(self.held, grid):
            self.since, self.held = now, grid
        return now - self.since >= self.still


if os.name == "nt":
    from ctypes import wintypes as W

    user32, gdi32 = ctypes.WinDLL("user32", use_last_error=True), ctypes.WinDLL("gdi32")
    kernel32, psapi = ctypes.WinDLL("kernel32", use_last_error=True), ctypes.WinDLL("psapi")
    user32.SetProcessDPIAware()
    ENUM = ctypes.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
    H, INT, P = W.HANDLE, ctypes.c_int, ctypes.POINTER
    for function, args, result in (
        (user32.EnumWindows, [ENUM, W.LPARAM], W.BOOL), (user32.EnumChildWindows, [W.HWND, ENUM, W.LPARAM], W.BOOL),
        (user32.GetWindowThreadProcessId, [W.HWND, P(W.DWORD)], W.DWORD), (user32.IsWindowVisible, [W.HWND], W.BOOL), (user32.IsIconic, [W.HWND], W.BOOL),
        (user32.GetClientRect, [W.HWND, P(W.RECT)], W.BOOL), (user32.ClientToScreen, [W.HWND, P(W.POINT)], W.BOOL),
        (user32.GetWindowTextW, [W.HWND, W.LPWSTR, INT], INT), (user32.GetClassNameW, [W.HWND, W.LPWSTR, INT], INT),
        (user32.GetDC, [W.HWND], H), (user32.ReleaseDC, [W.HWND, H], INT), (user32.GetForegroundWindow, [], W.HWND), (user32.SetForegroundWindow, [W.HWND], W.BOOL),
        (user32.SetCursorPos, [INT, INT], W.BOOL), (user32.PrintWindow, [W.HWND, H, W.UINT], W.BOOL), (user32.SystemParametersInfoW, [W.UINT, W.UINT, ctypes.c_void_p, W.UINT], W.BOOL),
        (gdi32.CreateCompatibleDC, [H], H), (gdi32.CreateDIBSection, [H, ctypes.c_void_p, W.UINT, P(ctypes.c_void_p), H, W.DWORD], H),
        (gdi32.SelectObject, [H, H], H), (gdi32.BitBlt, [H, INT, INT, INT, INT, H, INT, INT, W.DWORD], W.BOOL), (gdi32.DeleteObject, [H], W.BOOL), (gdi32.DeleteDC, [H], W.BOOL),
        (kernel32.OpenProcess, [W.DWORD, W.BOOL, W.DWORD], H), (kernel32.CloseHandle, [H], W.BOOL), (kernel32.QueryFullProcessImageNameW, [H, W.DWORD, W.LPWSTR, P(W.DWORD)], W.BOOL),
        (kernel32.LoadLibraryExW, [W.LPCWSTR, H, W.DWORD], H), (kernel32.FreeLibrary, [H], W.BOOL), (kernel32.FindResourceW, [H, ctypes.c_void_p, ctypes.c_void_p], H),
        (kernel32.LoadResource, [H, H], H), (kernel32.LockResource, [H], ctypes.c_void_p), (kernel32.SizeofResource, [H, H], W.DWORD),
        (psapi.EnumProcesses, [P(W.DWORD), W.DWORD, P(W.DWORD)], W.BOOL),
    ):
        function.argtypes, function.restype = args, result

    class MouseInput(ctypes.Structure):
        _fields_ = [("dx", W.LONG), ("dy", W.LONG), ("data", W.DWORD), ("flags", W.DWORD), ("time", W.DWORD), ("extra", ctypes.c_size_t)]

    class KeyInput(ctypes.Structure):
        _fields_ = [("vk", W.WORD), ("scan", W.WORD), ("flags", W.DWORD), ("time", W.DWORD), ("extra", ctypes.c_size_t)]

    class InputUnion(ctypes.Union):
        _fields_ = [("mouse", MouseInput), ("key", KeyInput)]

    class InputRecord(ctypes.Structure):
        _fields_ = [("type", W.DWORD), ("u", InputUnion)]

    user32.SendInput.argtypes, user32.SendInput.restype = [W.UINT, P(InputRecord), INT], W.UINT


def send_mouse(flags):
    record = InputRecord(type=0)
    record.u.mouse = MouseInput(0, 0, 0, flags, 0, 0)
    user32.SendInput(1, ctypes.byref(record), ctypes.sizeof(record))


def send_key(vk, scan, up):
    record = InputRecord(type=1)
    record.u.key = KeyInput(vk, scan, 2 if up else 0, 0, 0)
    user32.SendInput(1, ctypes.byref(record), ctypes.sizeof(record))


def embedded_manifest(exe):
    """exe の中の manifest のテキスト (無ければ None)。"""
    module = kernel32.LoadLibraryExW(exe, None, 0x2 | 0x20)
    if not module:
        return None
    try:
        for number in (1, 2, 3):
            found = kernel32.FindResourceW(module, ctypes.c_void_p(number), ctypes.c_void_p(24))
            if found:
                data = ctypes.string_at(kernel32.LockResource(kernel32.LoadResource(module, found)), kernel32.SizeofResource(module, found))
                for encoding in ("utf-8-sig", "utf-16"):
                    try:
                        return data.decode(encoding)
                    except UnicodeDecodeError:
                        continue
        return None
    finally:
        kernel32.FreeLibrary(module)


def shown_whole(client, screen, work):
    """クライアントの長方形 (左, 上, 幅, 高さ) が画面に全て見えるか。

    sake の画面は窓の中身の全てなので、画面からはみ出すかタスクバーの下に入る窓は、画面からは写せない。画面いっぱいの窓は
    タスクバーの上に出る。screen は画面の (幅, 高さ)、work はタスクバーを除いた (左, 上, 右, 下)。
    """
    left, top, width, height = client
    return client == (0, 0, *screen) or (left >= work[0] and top >= work[1] and left + width <= work[2] and top + height <= work[3])


def desktop():
    """今の画面の (幅, 高さ)。"""
    return user32.GetSystemMetrics(0), user32.GetSystemMetrics(1)


def work_area():
    """タスクバーを除いた画面の (左, 上, 右, 下)。"""
    rect = W.RECT()
    if not user32.SystemParametersInfoW(0x30, 0, ctypes.byref(rect), 0):
        raise OSError("SPI_GETWORKAREA を読めない")
    return rect.left, rect.top, rect.right, rect.bottom


class Game:
    """展開した所から起動した体験版。"""

    def __init__(self, work, exe):
        self.work = os.path.normcase(os.path.realpath(work)) + os.sep
        self.folder = os.path.dirname(exe)
        for name in os.listdir(self.folder):
            path = os.path.join(self.folder, name)
            if name.lower().endswith(".exe") and not os.path.exists(path + ".manifest"):
                with open(path + ".manifest", "w", encoding="utf-8") as file:
                    file.write(with_codepage(embedded_manifest(path)))
        self.process = subprocess.Popen([exe], cwd=self.folder)

    def pids(self):
        """体験版のファイルから起動した全ての処理。"""
        ids, size = (W.DWORD * 4096)(), W.DWORD()
        psapi.EnumProcesses(ids, ctypes.sizeof(ids), ctypes.byref(size))
        found = {self.process.pid} if self.process.poll() is None else set()
        for pid in ids[:size.value // 4]:
            handle = kernel32.OpenProcess(0x1000, False, pid)
            if handle:
                name, length = ctypes.create_unicode_buffer(1024), W.DWORD(1024)
                if kernel32.QueryFullProcessImageNameW(handle, 0, name, ctypes.byref(length)) and os.path.normcase(name.value).startswith(self.work):
                    found.add(pid)
                kernel32.CloseHandle(handle)
        return found

    def windows(self):
        """見えているトップレベルの窓 (面積, 窓, 画面の上のクライアントの位置と大きさ, クラス)。"""
        pids, found = self.pids(), []

        def visit(hwnd, _):
            pid = W.DWORD()
            user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
            if pid.value in pids and user32.IsWindowVisible(hwnd) and not user32.IsIconic(hwnd):
                rect, point, name = W.RECT(), W.POINT(0, 0), ctypes.create_unicode_buffer(64)
                user32.GetClientRect(hwnd, ctypes.byref(rect))
                user32.ClientToScreen(hwnd, ctypes.byref(point))
                user32.GetClassNameW(hwnd, name, 64)
                if rect.right >= trial_scenes.CELLS_X and rect.bottom >= trial_scenes.CELLS_Y:
                    found.append((rect.right * rect.bottom, hwnd, (point.x, point.y, rect.right, rect.bottom), name.value))
            return True

        user32.EnumWindows(ENUM(visit), 0)
        return sorted(found, key=lambda window: -window[0])

    def over(self):
        """一番大きい窓の上のダイアログの文 (無ければ空)。"""
        texts = []
        for _, hwnd, _, kind in self.windows()[1:]:
            if kind != "#32770":
                continue
            parts, buffer = [], ctypes.create_unicode_buffer(512)

            def child(inner, _, parts=parts, buffer=buffer):
                user32.GetWindowTextW(inner, buffer, 512)
                parts.append(buffer.value)
                return True

            user32.EnumChildWindows(hwnd, ENUM(child), 0)
            texts.append(" / ".join(part for part in parts if part))
        return texts

    def screen(self):
        """一番大きい窓のクライアントの画面 (左, 上, 幅, 高さ, 画素)。窓が無ければ None。"""
        windows = self.windows()
        if not windows:
            return None
        _, hwnd, (left, top, width, height), _ = windows[0]
        if user32.GetForegroundWindow() not in [window[1] for window in windows]:
            # 前面に出せるのは最後の入力を受けた処理だけなので、Alt を一度押す。
            send_key(0x12, 0x38, False)
            send_key(0x12, 0x38, True)
            user32.SetForegroundWindow(hwnd)
        source = user32.GetDC(None)
        memory = gdi32.CreateCompatibleDC(source)
        header = struct.pack("<IiiHHIIiiII", 40, width, -height, 1, 32, 0, 0, 0, 0, 0, 0)
        bits = ctypes.c_void_p()
        bitmap = gdi32.CreateDIBSection(memory, header, 0, ctypes.byref(bits), None, 0)
        old = gdi32.SelectObject(memory, bitmap)
        if shown_whole((left, top, width, height), desktop(), work_area()):
            done = gdi32.BitBlt(memory, 0, 0, width, height, source, left, top, 0x00CC0020 | 0x40000000)
        else:
            # PW_CLIENTONLY と PW_RENDERFULLCONTENT: 窓の中身を、隠れた所も含めて描かせる。
            done = user32.PrintWindow(hwnd, memory, 3)
        gdi32.GdiFlush()
        pixels = ctypes.string_at(bits, width * height * 4)
        gdi32.SelectObject(memory, old)
        gdi32.DeleteObject(bitmap)
        gdi32.DeleteDC(memory)
        user32.ReleaseDC(None, source)
        if not done:
            return None
        return left, top, width, height, pixels

    def kill(self):
        for pid in self.pids():
            subprocess.run(["taskkill", "/F", "/T", "/PID", str(pid)], capture_output=True, check=False)


class Player:
    """台本を動かし、着いた画面を集める。"""

    def __init__(self, game, out):
        self.game, self.out, self.start = game, out, time.time()
        self.screens, self.filmed, self.last = [], [], None
        self.log = open(os.path.join(out, "log.txt"), "w", encoding="utf-8")
        self.film = open(os.path.join(out, "film.txt"), "w", encoding="utf-8")

    def say(self, text):
        line = f"{time.time() - self.start:8.2f} {text}"
        print(line, flush=True)
        print(line, file=self.log, flush=True)

    def look(self):
        """今の画面の升。変わっていれば film.txt に升の色を足す。"""
        shot = self.game.screen()
        if shot is None:
            self.last = None
            return None
        left, top, width, height, pixels = shot
        grid = trial_scenes.cells(width, height, pixels)
        self.last = (left, top, width, height, grid)
        if len(self.filmed) < FILM_MOST and (not self.filmed or trial_scenes.difference(self.filmed[-1], grid)[0] > 8):
            self.filmed.append(grid)
            print(f"{int((time.time() - self.start) * 1000)} {width}x{height} {grid.hex()}", file=self.film, flush=True)
        return grid

    def pause(self, seconds):
        until = time.time() + seconds
        while time.time() < until:
            self.look()
            time.sleep(min(POLL, max(0, until - time.time())))

    def act(self, do):
        kind, a, b = do
        if kind == "key":
            send_key(a, b, False)
            time.sleep(HOLD)
            send_key(a, b, True)
        elif self.last:
            user32.SetCursorPos(self.last[0] + a, self.last[1] + b)
            send_mouse(0x2)
            time.sleep(HOLD)
            send_mouse(0x4)

    def arrive(self, step, before):
        """step の画面に着くまで見る (until なら操作を繰り返す)。着かなければ理由。"""
        arrival, begun, acted = Arrival(before, step["still"] / 1000), time.time(), 0.0
        while time.time() - begun < step["within"] / 1000:
            if "every" in step and time.time() - acted >= step["every"] / 1000:
                acted = time.time()
                self.act(step["do"])
            grid = self.look()
            if grid is None and not self.game.pids():
                return "ゲームが終わった"
            if arrival.see(time.time(), grid):
                over = self.game.over()
                if over:
                    return f"ダイアログが出ている: {over}"
                self.screens.append((step["name"], self.last[2], self.last[3], self.last[4]))
                return None
            time.sleep(POLL)
        return "時間までに着かない" + ("" if arrival.moved else " (画面が変わらない)")

    def play(self, steps):
        """全て終われば真。"""
        before = None
        for step in steps:
            why = None
            if step["kind"] == "wait":
                self.pause(step["ms"] / 1000)
            elif step["kind"] in ("click", "key"):
                before = self.look()
                self.act(step["do"])
            else:
                why = self.arrive(step, self.look() if step["kind"] == "until" else before)
                before = self.last[4] if self.last else None
            self.say(f"{step['line']} 行 {step['kind']} {step.get('name', '')} {why or '済み'}")
            if why:
                return False
        return True


def fetch(repository, digest, work):
    """体験版の層を取って work に展開する。名前は UTF-8 (Windows の tar は今のコードページで読むので使わない)。"""
    with tempfile.TemporaryDirectory() as scratch:
        archive, plain = os.path.join(scratch, "trial.tar.zst"), os.path.join(scratch, "trial.tar")
        trial_store.Registry(repository, "pull").fetch(digest, archive)
        subprocess.run([shutil.which("zstd"), "-q", "-d", archive, "-o", plain], check=True)
        with tarfile.open(plain, encoding="utf-8") as tar:
            tar.extractall(work, filter="data")


def record(repository, out, only):
    import trial_bench

    failed = False
    trials = {trial["sha"]: trial for trial in trial_bench.read_trials(os.path.join(ROOT, "docs", "trials.tsv"))}
    installs = trial_install.read_installs(os.path.join(ROOT, "docs", "trial-installs.tsv"))
    for sha in only:
        print(f"::group::{sha}", flush=True)
        place = os.path.join(out, sha)
        os.makedirs(place, exist_ok=True)
        work = tempfile.mkdtemp(prefix="trial-")
        fetch(repository, trials[sha]["layer"], work)
        if sha in installs:
            trial_install.install(installs[sha], work)
        plan = trial_scenes.read(os.path.join(SCENES, sha, "plan.txt"))
        size = resize(trials[sha]["screen"])
        game = Game(work, os.path.join(work, *trials[sha]["exe"].split("/")))
        player = Player(game, place)
        try:
            done = player.play(trial_scenes.parse(plan))
        finally:
            game.kill()
        if done:
            with open(os.path.join(place, "windows.txt"), "w", encoding="utf-8", newline="\n") as file:
                file.write(trial_scenes.write_record(plan, size, player.screens))
        failed = failed or not done
        shutil.rmtree(work, ignore_errors=True)
        print("::endgroup::", flush=True)
    return 1 if failed else 0


def resize(wanted):
    """画面を wanted (sake に見せるのと同じ "幅x高さ") にし、変わった後の大きさを同じ形で返す。変わらなければ止める。"""
    width, height = (int(side) for side in wanted.split("x"))
    # DEVMODEW: 220 バイト、大きさは 68、欄の印は 72、幅と高さは 172。
    mode = ctypes.create_string_buffer(220)
    struct.pack_into("<H", mode, 68, 220)
    struct.pack_into("<I", mode, 72, 0x80000 | 0x100000)
    struct.pack_into("<II", mode, 172, width, height)
    answer = user32.ChangeDisplaySettingsW(mode, 0)
    size = "{}x{}".format(*desktop())
    if size != wanted:
        raise OSError(f"画面を {wanted} にできない (答え {answer}、今は {size})")
    return size


def setup():
    import winreg

    subprocess.run(["tzutil", "/s", "Tokyo Standard Time"], check=True)
    with winreg.CreateKeyEx(winreg.HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows\CurrentVersion\SideBySide", 0, winreg.KEY_SET_VALUE | winreg.KEY_WOW64_64KEY) as key:
        winreg.SetValueEx(key, "PreferExternalManifest", 0, winreg.REG_DWORD, 1)
    print("音の装置", ctypes.WinDLL("winmm").waveOutGetNumDevs())
    return 0


def main(argv):
    if argv == ["setup"]:
        return setup()
    if len(argv) >= 4 and argv[0] == "record":
        return record(argv[1], argv[2], argv[3:])
    print(__doc__, file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
