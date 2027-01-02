# What a picture costs: cost.py folder
import ctypes as C, json, os, pathlib, subprocess, sys, time
d = pathlib.Path(sys.argv[1]).resolve(); u = C.windll.user32; C.windll.shcore.SetProcessDpiAwareness(2)
conf = pathlib.Path(os.environ['APPDATA']) / 'krosmorganizer'; conf.mkdir(exist_ok=True)
fakes = subprocess.Popen([str(d / 'Dofus Retro.exe'), 'Alpha - Dofus Retro v1.45'])
def cpu(p):
    t = [C.c_ulonglong() for _ in range(4)]; C.windll.kernel32.GetProcessTimes(C.c_void_p(int(p._handle)), *map(C.byref, t)); return (t[2].value + t[3].value) / 1e7
def frames(): return [int(x) for x in (d / 'frames.txt').read_text().split()]
for name, env, over in [('visual', {}, True), ('visual, no overlay', {}, False), ('hwnd, no overlay', {'KX_HWND': '1'}, False), ('visual, empty', {'KX_EMPTY': '1'}, False)]:
    c = json.loads(pathlib.Path('lab/config.json').read_text()); c['overlay_enabled'] = over; (conf / 'config.json').write_text(json.dumps(c))
    (d / 'frames.txt').unlink(missing_ok=True)
    p = subprocess.Popen([str(d / 'app.exe')], cwd=d, env={**os.environ, **env}, stderr=subprocess.PIPE, text=True); time.sleep(12)
    if p.poll() is not None: print(name, 'dead', p.stderr.read()); continue
    a, n = cpu(p), len(frames()); time.sleep(10); b, m = cpu(p), len(frames())
    for i in range(900): u.SetCursorPos(150 + i % 400, 150 + (i * 3) % 300); time.sleep(.011)
    e = cpu(p); f = frames(); print(f'{name}: start {a:.1f} s; still {b - a:.1f} s for {sum(f[n:m])} pictures; moving {e - b:.1f} s for {sum(f[m:])} pictures', flush=True)
    p.kill(); time.sleep(1)
fakes.kill()
