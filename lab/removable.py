# Trial only: the file kill.txt next to the exe takes the Direct3D device away, as a driver crash does.
import pathlib
p = pathlib.Path('app/src/graphics.rs'); s = p.read_text(encoding='utf-8'); a = '    STARTED.get_or_init(|| started);\n'; assert a in s
s = s.replace(a, a + '''    let device = state.device.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(200));
        let Ok(exe) = std::env::current_exe() else { continue };
        if std::fs::remove_file(exe.with_file_name("kill.txt")).is_ok() {
            use windows62::core::Interface;
            use windows62::Win32::Graphics::Direct3D12::ID3D12Device5;
            if let Some(hal) = unsafe { device.as_hal::<wgpu::hal::api::Dx12>() } {
                unsafe { hal.raw_device().cast::<ID3D12Device5>().unwrap().RemoveDevice() };
            }
        }
    });
''', 1); p.write_text(s, encoding='utf-8', newline='\n')
p = pathlib.Path('app/Cargo.toml'); s = p.read_text(encoding='utf-8')
s = s.replace('wgpu = { version = "30"', 'windows62 = { package = "windows", version = "0.62", features = ["Win32_Graphics_Direct3D12"] }\nwgpu = { version = "30"', 1); p.write_text(s, encoding='utf-8', newline='\n')
