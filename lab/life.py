# Memory and processor over time, or the graphics card going away: life.py folder exe-args minutes | lost
import ctypes as C, json, os, pathlib, random, subprocess, sys, time
d = pathlib.Path(sys.argv[1]).resolve(); what = sys.argv[2]; u = C.windll.user32; C.windll.shcore.SetProcessDpiAwareness(2)
conf = pathlib.Path(os.environ['APPDATA']) / 'krosmorganizer'; conf.mkdir(exist_ok=True); (conf / 'config.json').write_text(pathlib.Path('lab/config.json').read_text())
ps = lambda c: subprocess.run(['powershell', '-c', c], capture_output=True, text=True).stdout.strip()
def info(pid): return ps(f'$p=Get-Process -Id {pid}; "{{0:n0}} MB, private {{1:n0}} MB, cpu {{2:n1}} s, handles {{3}}, threads {{4}}" -f ($p.WorkingSet64/1MB),($p.PrivateMemorySize64/1MB),$p.CPU,$p.HandleCount,$p.Threads.Count')
fakes = subprocess.Popen([str(d / 'Dofus Retro.exe')] + [f'{n} - Dofus Retro v1.45' for n in ('Alpha', 'Bravo', 'Charlie')])
if what == 'lost':
    for turn in (1, 2, 3):
        (d / 'kill.txt').unlink(missing_ok=True)
        if turn == 1: subprocess.Popen([str(d / 'app.exe')], cwd=d)
        time.sleep(75 if turn == 2 else 10)
        print(turn, 'before', ps('Get-CimInstance Win32_Process -Filter "name=\'app.exe\'" | % { "$($_.ProcessId) $($_.CommandLine)" }'), flush=True)
        (d / 'kill.txt').write_text('x'); time.sleep(.5)
        for i in range(8): u.SetCursorPos(200 + i * 30, 200); time.sleep(1)
        print(turn, 'after ', ps('Get-CimInstance Win32_Process -Filter "name=\'app.exe\'" | % { "$($_.ProcessId) $($_.CommandLine)" }'), flush=True)
    from PIL import ImageGrab; import base64, io
    o = io.BytesIO(); ImageGrab.grab().convert('RGB').save(o, 'JPEG', quality=60); t = base64.b64encode(o.getvalue()).decode()
    for q in range(0, len(t), 4000): print('IMG', 'lost', t[q:q + 4000])
else:
    arg = [] if what == 'dx' else ['--opengl'] if what == 'gl' else []
    p = subprocess.Popen([str(d / 'app.exe')] + arg, cwd=d); time.sleep(10); print('start', info(p.pid), flush=True); time.sleep(40); print('40 s still', info(p.pid), flush=True)
    random.seed(3); end = time.time() + 60 * float(sys.argv[3]); n = 0; at = time.time() + 60; u.SetCursorPos(390, 64); u.mouse_event(2, 0, 0, 0, 0); u.mouse_event(4, 0, 0, 0, 0)
    while time.time() < end:
        n += 1
        if n % 90 == 0: x, y = random.choice([(87, 40), (140, 100), (240, 100), (345, 100), (447, 100), (550, 100)]); u.SetCursorPos(x, y); time.sleep(.15); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.03); u.mouse_event(4, 0, 0, 0, 0)
        u.SetCursorPos(75 + n * 7 % 610, 140 + n * 3 % 420); time.sleep(.016)
        if time.time() > at: at += 60; print('moving', info(p.pid), flush=True)
    u.SetCursorPos(900, 700); time.sleep(5); a = info(p.pid); time.sleep(30); print('still', a, '->', info(p.pid)); print('alive', p.poll() is None); p.kill()
fakes.kill()
