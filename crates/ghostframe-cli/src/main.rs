use std::io::{self, Write};
use ghostframe_core::{AffinityController, WindowManager};

fn print_header() {
    println!("\n=======================================================================");
    println!("         GHOSTFRAME (Pure Rust) - Standalone CLI Verifier");
    println!("=======================================================================");
    println!(" Tests Windows DWM capture exclusion cross-process via Rust core.");
    println!(" When cloaked, windows stay visible on monitor but vanish from OBS/Snip.");
    println!("=======================================================================\n");
}

fn main() {
    print_header();
    let win_mgr = WindowManager::new();
    let aff = AffinityController::new();

    loop {
        let windows = win_mgr.get_active_windows();
        println!("Active Windows ({}):", windows.len());
        for (i, w) in windows.iter().enumerate() {
            let status = if w.is_excluded_from_capture { "CLOAKED" } else { "VISIBLE" };
            println!(
                "  [{:>2}] [{status}] {:<24} (PID: {:<6}) - {}",
                i, w.process_name, w.process_id, w.window_title
            );
        }

        print!("\nEnter index to toggle, 'r' to restore all, or 'q' to quit: ");
        let _ = io::stdout().flush();
        let mut input = String::new();
        if io::stdin().read_line(&mut input).is_err() {
            break;
        }
        let cmd = input.trim();
        if cmd.eq_ignore_ascii_case("q") {
            break;
        } else if cmd.eq_ignore_ascii_case("r") {
            aff.restore_all_windows();
            println!("[+] Restored all windows.\n");
        } else if let Ok(idx) = cmd.parse::<usize>() {
            if let Some(w) = windows.get(idx) {
                let next = !w.is_excluded_from_capture;
                let ok = aff.set_window_excluded(w.hwnd, next);
                println!(
                    "[{}] {} -> {}\n",
                    if ok { "+" } else { "!" },
                    w.process_name,
                    if next { "CLOAKED" } else { "VISIBLE" }
                );
            }
        }
    }

    aff.restore_all_windows();
}
