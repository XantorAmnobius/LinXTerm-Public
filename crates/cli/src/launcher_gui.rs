#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod launcher_shared;
fn main() -> std::process::ExitCode {
    launcher_shared::run(true)
}
