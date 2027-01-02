# Every screen, by Direct3D and by OpenGL: scenes.py folder part
import base64, ctypes as C, ctypes.wintypes as W, io, json, os, pathlib, subprocess, sys, time
from PIL import Image, ImageChops, ImageGrab, ImageDraw
d = pathlib.Path(sys.argv[1]).resolve(); part = sys.argv[2]
u = C.windll.user32; C.windll.shcore.SetProcessDpiAwareness(2)
conf = pathlib.Path(os.environ['APPDATA']) / 'krosmorganizer'; conf.mkdir(exist_ok=True)
base = json.loads(pathlib.Path('lab/config.json').read_text()); base.update(news_seen='1.2.0')
T = [(80, 80), (180, 80), (285, 80), (387, 80), (490, 80)]; NAMES = 'Alpha Bravo Charlie Delta Echo Foxtrot Golf Hotel'.split()
def windows(pid):
    found = []
    @C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
    def visit(w, _):
        p = W.DWORD(); u.GetWindowThreadProcessId(w, C.byref(p))
        if p.value == pid and u.IsWindowVisible(w):
            r = W.RECT(); u.GetWindowRect(w, C.byref(r)); b = C.create_unicode_buffer(80); u.GetWindowTextW(w, b, 80); found.append(((r.right - r.left) * (r.bottom - r.top), w, r.left, r.top, r.right, r.bottom, b.value))
        return True
    u.EnumWindows(visit, 0); return sorted(found, reverse=True)
def go(x, y, t=.25): u.SetCursorPos(int(x), int(y)); time.sleep(.03); u.SetCursorPos(int(x) + 1, int(y)); time.sleep(t)
def click(x, y, t=.9, right=False):
    go(x, y); a, b = (8, 16) if right else (2, 4); u.mouse_event(a, 0, 0, 0, 0); time.sleep(.04); u.mouse_event(b, 0, 0, 0, 0); time.sleep(t)
def key(v, t=.6): u.keybd_event(v, 0, 0, 0); u.keybd_event(v, 0, 2, 0); time.sleep(t)
shots = {}
def run(tag, over, chars, steps, scale=100, how=''):
    c = {**base, 'ui_scale': scale, **over}; (conf / 'config.json').write_text(json.dumps(c))
    fakes = subprocess.Popen([str(d / 'Dofus Retro.exe')] + [f'{n} - Dofus Retro v1.45' for n in NAMES[:chars]]) if chars else None; time.sleep(.8)
    app = subprocess.Popen([str(d / 'app.exe')] + ([how] if how else []), cwd=d, stderr=subprocess.PIPE, text=True); time.sleep(5)
    if app.poll() is not None: print(tag, how, 'DEAD', hex(app.returncode), app.stderr.read()[-600:]); return
    ws = [w for w in windows(app.pid) if w[6] == 'KrosmOrganizer'] or windows(app.pid); _, h, x0, y0, x1, y1, _ = ws[0]; k = (x1 - x0) / 648
    u.SetForegroundWindow(h); click(x0 + 330 * k, y0 + 45 * k, .8)
    def shot(n): go(x0 + 400 * k, y0 + 44 * k, .5); shots.setdefault(f'{tag} {n}', {})[how] = ImageGrab.grab(all_screens=True).convert('RGB')
    def raw(n): shots.setdefault(f'{tag} {n}', {})[how] = ImageGrab.grab(all_screens=True).convert('RGB')
    P = lambda x, y: (x0 + x * k, y0 + y * k)
    try: steps(shot, raw, P, h, app)
    except Exception as e: print(tag, how, 'FAILED', repr(e))
    if app.poll() is not None: print(tag, how, 'DIED', hex(app.returncode), app.stderr.read()[-600:])
    app.kill(); app.wait()
    if fakes: fakes.kill(); fakes.wait()
    time.sleep(.4)
def main(s, r, P, h, a): s('main')
def tabs(s, r, P, h, a):
    s('main'); click(*P(27, 20))
    for n, t in zip(('options', 'overlay', 'dofus3', 'retro', 'about'), T): click(*P(*t)); s(n)
def two(s, r, P, h, a): s('main'); click(*P(27, 20)); s('options'); click(*P(*T[3])); s('retro')
def tips(s, r, P, h, a):
    go(*P(624, 59), 1.2); r('tip refresh'); go(*P(330, 125), 1.2); r('tip autofocus'); click(*P(465, 20)); r('languages'); key(27)
    bar = [w for w in windows(a.pid) if w[1] != h and w[0] > 400]
    print('windows', bar)
    if bar: _, _, l, t, rr, b, _ = bar[0]; click(l + 40, (t + b) / 2, 1, True); r('overlay menu'); key(27)
def life(s, r, P, h, a):
    u.ShowWindow(h, 6); time.sleep(1); u.ShowWindow(h, 9); time.sleep(1); s('restored')
    u.ShowWindow(h, 0); time.sleep(1); u.ShowWindow(h, 5); u.SetForegroundWindow(h); time.sleep(1); s('shown again')
    for i in range(12): u.ShowWindow(h, 6); time.sleep(.15); u.ShowWindow(h, 9); time.sleep(.15)
    time.sleep(1); s('12 times'); go(*P(300, 20)); u.mouse_event(2, 0, 0, 0, 0); [go(P(300, 20)[0] + i * 4, P(300, 20)[1] + i, .02) for i in range(20)]; u.mouse_event(4, 0, 0, 0, 0); time.sleep(.5); r('moved')
def sizes(s, r, P, h, a):
    click(*P(27, 20)); 
    for i in range(3): click(*P(617, 427), .7)
    r('bigger'); print('size', windows(a.pid)[0][2:6])
def banner(s, r, P, h, a): click(*P(128, 78), 1); r('mode on'); time.sleep(3); r('mode after')
parts = {
 'a': [('dark3', {}, 3, tabs), ('light0', {'theme': 'Light'}, 0, tabs), ('black8', {'theme': 'Black'}, 8, two), ('tips', {}, 3, tips), ('life', {}, 3, life), ('banner', {}, 3, banner)],
 'b': [(f'scale{z}', {}, 3, two, z) for z in (50, 75, 125, 150)] + [('en', {'lang': 'En'}, 3, tabs), ('es', {'lang': 'Es'}, 3, tabs), ('welcome', {'welcome_seen': False}, 0, main), ('news', {'news_seen': ''}, 2, main), ('ask', {'update_check': None}, 2, main), ('vertical', {'overlay_layout': 'Vertical', 'overlay_display': 'Initials'}, 5, main), ('sizes', {}, 3, sizes), ('still', {'no_animations': True}, 3, two)],
}
for p in parts[part]:
    for how in ('', '--opengl'): run(*p, how=how)
rows = []
for n, s in shots.items():
    if len(s) < 2: print('ONLY', n, list(s)); continue
    a, b = s[''], s['--opengl']; df = ImageChops.difference(a, b).convert('L'); hist = df.histogram(); t = a.width * a.height
    print(f'{n:22} mean {sum(i * v for i, v in enumerate(hist)) / t:6.3f}  over12 {sum(hist[13:])*100/t:6.3f}%  over48 {sum(hist[49:])*100/t:6.3f}%  box {df.point(lambda v: 255 if v > 48 else 0).getbbox()}')
    rows.append((n, a, b, df.point(lambda v: min(255, v * 4)).convert('RGB')))
for i in range(0, len(rows), 9):
    sheet = Image.new('RGB', (3 * 1010, 3 * 780))
    for j, (n, a, b, _) in enumerate(rows[i:i + 9]):
        im = a.copy(); im.thumbnail((1000, 760)); ImageDraw.Draw(im).text((4, 4), n, fill='red'); sheet.paste(im, (j % 3 * 1010, j // 3 * 780))
    o = io.BytesIO(); sheet.save(o, 'JPEG', quality=62); t = base64.b64encode(o.getvalue()).decode()
    for q in range(0, len(t), 4000): print('IMG', f'dx-{part}{i // 9}', t[q:q + 4000])
worst = sorted(rows, key=lambda r: -sum(r[3].convert('L').histogram()[120:]))[:4]; sheet = Image.new('RGB', (3 * 1010, 4 * 780))
for j, (n, a, b, f) in enumerate(worst):
    for q, im in enumerate((a, b, f)): im = im.copy(); im.thumbnail((1000, 760)); ImageDraw.Draw(im).text((4, 4), n, fill='red'); sheet.paste(im, (q * 1010, j * 780))
o = io.BytesIO(); sheet.save(o, 'JPEG', quality=62); t = base64.b64encode(o.getvalue()).decode()
for q in range(0, len(t), 4000): print('IMG', f'worst-{part}', t[q:q + 4000])
