//! Opens the browser of the user.

use std::process::{Command, Stdio};

/// Whether something was started that opens the address.
pub fn open(address: &str) -> bool {
    // Windows opens an address without a shell this way, also from WSL, where the browser
    // of the user is usually the one of Windows.
    const ON_WINDOWS: (&str, &[&str]) = ("rundll32.exe", &["url.dll,FileProtocolHandler"]);
    let ways: &[(&str, &[&str])] = if cfg!(windows) {
        &[ON_WINDOWS]
    } else if cfg!(target_os = "macos") {
        &[("open", &[])]
    } else if is_wsl() {
        &[ON_WINDOWS, ("xdg-open", &[])]
    } else {
        &[("xdg-open", &[])]
    };
    ways.iter().any(|(program, words)| {
        let mut command = Command::new(program);
        command.args(*words).arg(address);
        command.stdin(Stdio::null());
        command.stdout(Stdio::null()).stderr(Stdio::null());
        let Ok(mut child) = command.spawn() else {
            return false;
        };
        // It ends soon, and nobody else would notice that.
        std::thread::spawn(move || child.wait());
        true
    })
}

fn is_wsl() -> bool {
    let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease");
    kernel.is_ok_and(|kernel| kernel.to_lowercase().contains("microsoft"))
}
