//! Trial build only: keeps the last pictures of the main window as the screen
//! shows them, and writes them down when one is out of place, or on F8.
use std::collections::VecDeque;
use std::io::Write;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, GetDC, ReleaseDC,
    SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ, SRCCOPY,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_F8};
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetForegroundWindow, GetWindowRect, IsIconic, IsWindowVisible};

pub static FRAMES: AtomicU32 = AtomicU32::new(0);
pub static RESIZES: AtomicU32 = AtomicU32::new(0);
pub static SAVED: AtomicU32 = AtomicU32::new(0);

/// A pixel counts as changed past this much on one channel.
const STEP: u8 = 10;
/// Changed pixels that make a picture "out of place".
const MANY: usize = 1500;
const BRIEF: Duration = Duration::from_millis(140);
const KEPT: usize = 24;
const MOST: u32 = 12;

struct Shot {
    at: Instant,
    until: Instant,
    rect: RECT,
    frames: u32,
    resizes: u32,
    mouse: (i32, i32),
    pixels: Vec<u8>,
}

pub fn spawn(hwnd: isize) {
    // How many pictures the app draws, second by second.
    std::thread::spawn(|| loop {
        std::thread::sleep(Duration::from_secs(1));
        if let Some(path) = std::env::current_exe().ok().map(|exe| exe.with_file_name("frames.txt")) {
            let file = std::fs::OpenOptions::new().create(true).append(true).open(path);
            let _ = file.and_then(|mut file| write!(file, "{} ", FRAMES.swap(0, Relaxed)));
        }
    });
    let _ = std::thread::Builder::new().name("krosm-blackbox".into()).spawn(move || run(hwnd));
}

fn same(a: &RECT, b: &RECT) -> bool {
    (a.left, a.top, a.right, a.bottom) == (b.left, b.top, b.right, b.bottom)
}

fn size(r: &RECT) -> (usize, usize) {
    ((r.right - r.left).max(0) as usize, (r.bottom - r.top).max(0) as usize)
}

fn changed(a: &Shot, b: &Shot) -> usize {
    if size(&a.rect) != size(&b.rect) {
        return usize::MAX;
    }
    let far = |x: &[u8], y: &[u8]| (0..3).any(|c| x[c].abs_diff(y[c]) > STEP);
    a.pixels.chunks_exact(4).zip(b.pixels.chunks_exact(4)).filter(|(x, y)| x != y && far(x, y)).count()
}

/// Whether what changed is the part under the mouse lighting up.
fn lit(a: &Shot, b: &Shot) -> bool {
    let (w, h) = size(&a.rect);
    if size(&b.rect) != (w, h) {
        return false;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for (p, (x, y)) in a.pixels.chunks_exact(4).zip(b.pixels.chunks_exact(4)).enumerate() {
        if (0..3).any(|c| x[c].abs_diff(y[c]) > STEP) {
            (x0, y0, x1, y1) = (x0.min(p % w), y0.min(p / w), x1.max(p % w), y1.max(p / w));
        }
    }
    (x1.saturating_sub(x0)) * (y1.saturating_sub(y0)) < w * h / 6
}

fn run(raw: isize) {
    let hwnd = HWND(raw as *mut _);
    let start = Instant::now();
    let mut kept: VecDeque<Shot> = VecDeque::new();
    let (mut down, mut judged) = (false, Instant::now());
    let (mut taken, mut slowest, mut last) = (0u32, Duration::ZERO, Instant::now());
    // (when, why): written a little later, with what came after.
    let mut due: Option<(Instant, &'static str)> = None;
    loop {
        let _ = unsafe { DwmFlush() };
        std::thread::sleep(Duration::from_millis(1));
        let key = unsafe { GetAsyncKeyState(i32::from(VK_F8.0)) } < 0;
        if key && !down && due.is_none() {
            due = Some((Instant::now(), "F8"));
        }
        down = key;
        let mut rect = RECT::default();
        let seen = unsafe {
            IsWindowVisible(hwnd).as_bool()
                && !IsIconic(hwnd).as_bool()
                && GetForegroundWindow() == hwnd
                && GetWindowRect(hwnd, &mut rect).is_ok()
        };
        if !seen {
            // Nothing but the app itself is ever kept.
            kept.clear();
            due = None;
            last = Instant::now();
            std::thread::sleep(Duration::from_millis(100));
            continue;
        }
        let Some(pixels) = grab(&rect) else { continue };
        let now = Instant::now();
        slowest = slowest.max(now - last);
        last = now;
        taken += 1;
        let mut mouse = Default::default();
        let _ = unsafe { GetCursorPos(&mut mouse) };
        if let Some(newest) = kept.back_mut()
            && same(&newest.rect, &rect)
            && newest.pixels == pixels
        {
            newest.until = now;
        } else {
            kept.push_back(Shot {
                at: now,
                until: now,
                rect,
                frames: FRAMES.load(Relaxed),
                resizes: RESIZES.load(Relaxed),
                mouse: (mouse.x - rect.left, mouse.y - rect.top),
                pixels,
            });
            if kept.len() > KEPT {
                kept.pop_front();
            }
            // Gone and back: some picture `a` comes back in `z`, after others
            // that were far from it and did not last.
            let z = kept.len() - 1;
            if due.is_none() && now - judged > Duration::from_millis(900) {
                for a in (0..z.saturating_sub(1)).rev().take(5) {
                    if kept[z].at - kept[a + 1].at > BRIEF {
                        break;
                    }
                    let away = (a + 1..z).map(|i| changed(&kept[a], &kept[i])).max().unwrap_or(0);
                    if away > MANY && changed(&kept[a], &kept[z]) < away / 10 && !(a + 1..z).all(|i| lit(&kept[a], &kept[i])) {
                        due = Some((now, "auto"));
                        break;
                    }
                }
            }
        }
        if let Some((when, why)) = due
            && when.elapsed() > Duration::from_millis(350)
        {
            due = None;
            judged = Instant::now();
            if SAVED.load(Relaxed) < MOST {
                let note = format!("raison {why}, {taken} captures en {:.0} s, pire trou {} ms", start.elapsed().as_secs_f32(), slowest.as_millis());
                if write(&kept, start, &note).is_some() {
                    SAVED.fetch_add(1, Relaxed);
                }
            }
            last = Instant::now();
        }
    }
}

fn grab(rect: &RECT) -> Option<Vec<u8>> {
    let (width, height) = size(rect);
    if width * height == 0 {
        return None;
    }
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let mut out = None;
        if let Ok(bitmap) = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            let before = SelectObject(dc, HGDIOBJ(bitmap.0));
            if BitBlt(dc, 0, 0, width as i32, height as i32, Some(screen), rect.left, rect.top, SRCCOPY).is_ok() {
                let _ = GdiFlush();
                // SAFETY: the section holds width x height pixels of 4 bytes.
                out = Some(std::slice::from_raw_parts(bits.cast::<u8>(), width * height * 4).to_vec());
            }
            SelectObject(dc, before);
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
        }
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        out
    }
}

/// One picture with the last shots, 4 on a line, oldest first, and a text.
fn write(kept: &VecDeque<Shot>, start: Instant, note: &str) -> Option<()> {
    let dir = std::env::current_exe().ok()?.with_file_name("sauts");
    std::fs::create_dir_all(&dir).ok()?;
    let name = (1..).map(|n| format!("saut-{n}")).find(|n| !dir.join(format!("{n}.png")).exists())?;
    let shots: Vec<&Shot> = kept.iter().skip(kept.len().saturating_sub(12)).collect();
    let (w, h) = shots.iter().map(|s| size(&s.rect)).fold((0, 0), |m, s| (m.0.max(s.0), m.1.max(s.1)));
    let mut sheet = image::RgbImage::new((w * 4) as u32, (h * shots.len().div_ceil(4)) as u32);
    let mut text = format!("{note}\r\n");
    for (i, shot) in shots.iter().enumerate() {
        let (sw, _) = size(&shot.rect);
        for (p, px) in shot.pixels.chunks_exact(4).enumerate() {
            sheet.put_pixel(((i % 4) * w + p % sw) as u32, ((i / 4) * h + p / sw) as u32, image::Rgb([px[2], px[1], px[0]]));
        }
        let (r, m) = (&shot.rect, shot.mouse);
        text += &format!(
            "{} : a {:.3} s, vue {} ms, fenetre {},{} {}x{}, souris {},{}, image {}, tailles {}, change {}\r\n",
            i + 1, (shot.at - start).as_secs_f32(), (shot.until - shot.at).as_millis(), r.left, r.top,
            r.right - r.left, r.bottom - r.top, m.0, m.1, shot.frames, shot.resizes,
            if i > 0 { changed(shots[i - 1], shot).to_string() } else { "-".into() },
        );
    }
    sheet.save(dir.join(format!("{name}.png"))).ok()?;
    std::fs::File::create(dir.join(format!("{name}.txt"))).ok()?.write_all(text.as_bytes()).ok()
}
