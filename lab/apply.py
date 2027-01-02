# Adds the recorder to the sources in the folder given.
import sys, pathlib, shutil
d = pathlib.Path(sys.argv[1]); w = d / 'src/platform/win32'
shutil.copy('lab/blackbox.rs', w / 'blackbox.rs')
def sub(p, a, b):
    s = p.read_text(encoding='utf-8'); assert a in s, (p, a); p.write_text(s.replace(a, b, 1), encoding='utf-8', newline='\n')
sub(w / 'mod.rs', 'mod autostart;\n', 'mod autostart;\npub mod blackbox;\n')
sub(w / 'main_window.rs', '    let _ = MAIN_HWND.set(window);\n', '    let _ = MAIN_HWND.set(window);\n    super::blackbox::spawn(window.0);\n')
sub(d / 'src/app.rs', '        let ctx = ui.ctx().clone();\n        let ctx = &ctx;\n', '        crate::platform::blackbox::FRAMES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);\n        let ctx = ui.ctx().clone();\n        let ctx = &ctx;\n')
