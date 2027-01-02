# Moves the mouse over the app for a while: drive.py folder seconds settings(0/1)
import ctypes as C, ctypes.wintypes as W, json, math, os, pathlib, random, subprocess, sys, time
from PIL import ImageGrab
u = C.windll.user32; C.windll.shcore.SetProcessDpiAwareness(2)
d = pathlib.Path(sys.argv[1]); sec = float(sys.argv[2]); tabs = sys.argv[3] == '1'
conf = pathlib.Path(os.environ['APPDATA']) / 'krosmorganizer'; conf.mkdir(exist_ok=True)
shutil_text = pathlib.Path('lab/config.json').read_text(); (conf / 'config.json').write_text(shutil_text)
app = subprocess.Popen([str(d / 'app.exe')], cwd=d); time.sleep(12)
print('running', app.poll())
h = 0; found = []
@C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
def visit(w, _):
    p = W.DWORD(); u.GetWindowThreadProcessId(w, C.byref(p))
    if p.value == app.pid and u.IsWindowVisible(w):
        r = W.RECT(); u.GetWindowRect(w, C.byref(r)); found.append((( r.right - r.left) * (r.bottom - r.top), w, r.left, r.top, r.right, r.bottom))
    return True
u.EnumWindows(visit, 0); print(found)
_, h, x0, y0, x1, y1 = max(found); wd, hg = x1 - x0, y1 - y0; k = wd / 648
def go(x, y, t=.011):
    sx, sy = u.GetSystemMetrics(0), u.GetSystemMetrics(1)
    u.mouse_event(0x8001, int((x0 + x) * 65536 / sx) + 1, int((y0 + y) * 65536 / sy) + 1, 0, 0); time.sleep(t)
def click(x, y): go(x, y, .15); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.03); u.mouse_event(4, 0, 0, 0, 0); time.sleep(.6)
u.SetForegroundWindow(h); click(200 * k, hg * .3)
print('front', u.GetForegroundWindow() == h)
ImageGrab.grab().save(d / 'start.png')
random.seed(7); end = time.time() + sec; pos = (200, 150); n = 0; opened = False
while time.time() < end:
    n += 1
    if tabs and n % 12 == 0:
        if opened and random.random() < .25: u.keybd_event(27, 0, 0, 0); u.keybd_event(27, 0, 2, 0); time.sleep(.5); opened = False
        else:
            if not opened: click(27 * k, 20 * k); opened = True
            click(random.choice([145, 235, 330, 385, 440, 385]) * k, 80 * k)
    to = (random.randint(8, wd - 8), random.randint(int(60 * k), hg - 8)); m = max(4, int(math.dist(pos, to) / random.choice([5, 9, 18])))
    for i in range(1, m + 1): go(pos[0] + (to[0] - pos[0]) * i / m, pos[1] + (to[1] - pos[1]) * i / m)
    pos = to; time.sleep(random.choice([0, 0, .05, .15, .4]))
ImageGrab.grab().save(d / 'end.png'); print('moves', n, 'alive', app.poll() is None); app.kill()
for f in sorted((d / 'sauts').glob('*.txt')) if (d / 'sauts').exists() else []: print('==', f.name); print(f.read_text())
