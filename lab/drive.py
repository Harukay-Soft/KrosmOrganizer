# Moves the mouse over the app for a while: drive.py folder seconds settings(0/1)
import ctypes as C, ctypes.wintypes as W, json, math, os, pathlib, random, subprocess, sys, time
from PIL import ImageGrab
u = C.windll.user32; C.windll.shcore.SetProcessDpiAwareness(2)
d = pathlib.Path(sys.argv[1]); sec = float(sys.argv[2]); tabs = sys.argv[3] == '1'
conf = pathlib.Path(os.environ['APPDATA']) / 'krosmorganizer'; conf.mkdir(exist_ok=True)
shutil_text = pathlib.Path('lab/config.json').read_text(); (conf / 'config.json').write_text(shutil_text)
env = {**os.environ, 'GALLIUM_DRIVER': 'llvmpipe', 'LP_NUM_THREADS': '2', 'RUST_BACKTRACE': '1'}
fakes = subprocess.Popen([str(d / 'Dofus Retro.exe')] + [f'{n} - Dofus Retro v1.45' for n in ('Alpha', 'Bravo', 'Charlie')]) if (d / 'Dofus Retro.exe').exists() else None
app = subprocess.Popen([str(d / 'app.exe')], cwd=d, env=env, stderr=subprocess.PIPE, text=True); time.sleep(14)
if app.poll() is not None: print('dead', hex(app.returncode), app.stderr.read()); sys.exit(1)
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
import base64, io
def show(name):
    im = ImageGrab.grab(all_screens=True); im.save(d / (name + '.png')); b = io.BytesIO(); im.convert('RGB').save(b, 'JPEG', quality=60)
    t = base64.b64encode(b.getvalue()).decode()
    for i in range(0, len(t), 4000): print('IMG', name, t[i:i + 4000])
def weight():
    o = subprocess.run(['powershell', '-c', f'$p=Get-Process -Id {app.pid}; "$($p.WorkingSet64/1MB) MB, private $($p.PrivateMemorySize64/1MB) MB, cpu $($p.CPU) s"'], capture_output=True, text=True).stdout.strip(); print('weight', o)
show('start'); weight(); time.sleep(20); weight()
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
show('end'); weight(); print('moves', n, 'alive', app.poll() is None); app.kill()
print('frames', (d / 'frames.txt').read_text())
for f in sorted((d / 'sauts').glob('*.txt')) if (d / 'sauts').exists() else []: print('==', f.name); print(f.read_text())
from PIL import Image
for f in sorted((d / 'sauts').glob('*.png'))[:3] if (d / 'sauts').exists() else []:
    b = io.BytesIO(); Image.open(f).save(b, 'JPEG', quality=70); t = base64.b64encode(b.getvalue()).decode()
    for i in range(0, len(t), 4000): print('IMG', f.stem, t[i:i + 4000])
