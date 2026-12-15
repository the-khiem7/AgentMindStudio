#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// Test binary only: asks the NVIDIA Optimus driver to run this process on the discrete GPU.
// build.rs adds /EXPORT:NvOptimusEnablement,DATA so the symbol reaches the exe export table.
#[unsafe(no_mangle)]
#[used]
pub static NvOptimusEnablement: u32 = 1;

fn main() -> Result<(), slint::PlatformError> {
    gpu_probe::run()
}
