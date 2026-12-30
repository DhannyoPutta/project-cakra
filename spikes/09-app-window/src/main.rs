//! The board in a window of its own. Throwaway, see README.md.
//!
//! `app-window FOLDER [--terminal]` starts `cakrawala board` and shows its page.
//! With the words that the page tests give to Chrome, it says where it listens, as Chrome does.
//! With `--automation` it waits for WebKitWebDriver.
#![windows_subsystem = "windows"]

use std::env;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use tao::dpi::{LogicalPosition, LogicalSize};
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use wry::{NewWindowResponse, PageLoadEvent, WebContext, WebViewBuilder};

enum Said {
    Loaded,
}

fn main() {
    let start = Instant::now();
    let words: Vec<String> = env::args().skip(1).collect();
    let has = |word: &str| words.iter().any(|w| w == word);
    let after = |word: &str| words.iter().find_map(|w| w.strip_prefix(word)).map(str::to_owned);
    let is_chrome = has("--remote-debugging-port=0");
    let is_tested = is_chrome || has("--automation");
    // A real board, driven by a test.
    let is_driven = env::var_os("APP_DRIVEN").is_some();
    // Where the owner of the computer does not see it and it takes no focus.
    let is_away = (is_tested || is_driven) && env::var_os("APP_SEEN").is_none();

    let (address, mut board) = if is_tested {
        ("about:blank".to_owned(), None)
    } else {
        let (address, board) = serve(&words);
        (address, Some(board))
    };
    // Without the key.
    let ours = address.split('#').next().unwrap_or_default().to_owned();

    let events = EventLoopBuilder::<Said>::with_user_event().build();
    let teller = events.create_proxy();
    let mut window = WindowBuilder::new()
        .with_title("Cakrawala")
        .with_inner_size(LogicalSize::new(1440.0, 900.0))
        .with_focused(!is_away);
    if is_away && cfg!(windows) {
        window = window.with_position(LogicalPosition::new(-20000.0, 0.0));
        #[cfg(windows)]
        {
            use tao::platform::windows::WindowBuilderExtWindows;
            window = window.with_skip_taskbar(true);
        }
    }
    let window = window.build(&events).expect("a window");

    let data = after("--user-data-dir=").map_or_else(|| home().join("window"), PathBuf::from);
    let mut context = WebContext::new(Some(data.clone()));
    if is_tested && !is_chrome {
        context.set_allows_automation(true);
    }
    let mut view = WebViewBuilder::new_with_web_context(&mut context)
        .with_url(&address)
        .with_focused(!is_away)
        .with_navigation_handler(move |to| {
            // A file that the page made to be saved. WebKitGTK asks about it too.
            let to = to.strip_prefix("blob:").unwrap_or(&to).to_owned();
            let is_ours = if is_tested {
                to.starts_with("about:") || to.starts_with("http://127.0.0.1:")
            } else {
                to.starts_with(&ours) || to == "about:blank"
            };
            if !is_ours {
                outside(&to);
            }
            is_ours
        })
        .with_new_window_req_handler(|to, _| {
            outside(&to);
            NewWindowResponse::Deny
        })
        .with_download_started_handler(|_, place| {
            let name = place.file_name().map_or_else(|| "file".into(), |name| name.to_owned());
            *place = downloads().join(name);
            true
        })
        .with_download_completed_handler(|_, place, is_done| {
            eprintln!("saved {place:?}: {is_done}");
        })
        .with_on_page_load_handler(move |event, _| {
            if matches!(event, PageLoadEvent::Finished) {
                let _ = teller.send_event(Said::Loaded);
            }
        });
    #[cfg(windows)]
    {
        use wry::WebViewBuilderExtWindows;
        // The first three are what wry gives without this line.
        let mut more = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion".to_owned();
        if is_chrome || is_driven {
            more.push_str(" --remote-debugging-port=0 --disable-backgrounding-occluded-windows --disable-renderer-backgrounding");
        }
        view = view.with_additional_browser_args(more).with_browser_accelerator_keys(false);
    }
    #[cfg(not(windows))]
    {
        view = view.with_clipboard(true);
    }
    #[cfg(target_os = "linux")]
    let view = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        view.build_gtk(window.default_vbox().expect("a place")).expect("a web view")
    };
    #[cfg(target_os = "linux")]
    {
        use webkit2gtk::WebViewExt;
        use wry::WebViewExtUnix;
        view.webview().connect_web_process_terminated(|_, why| eprintln!("the page ended: {why:?}"));
    }
    #[cfg(not(target_os = "linux"))]
    let view = view.build(&window).expect("a web view");
    eprintln!("window after {} ms", start.elapsed().as_millis());

    if is_chrome || is_driven {
        thread::spawn(move || listening(&data));
    }

    events.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        let _ = (&window, &view);
        match event {
            Event::NewEvents(StartCause::Init) => {}
            Event::UserEvent(Said::Loaded) => {
                eprintln!("page after {} ms", start.elapsed().as_millis());
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                window.set_visible(false);
                if let Some(board) = &mut board {
                    end(board);
                }
                *flow = ControlFlow::Exit;
            }
            _ => {}
        }
    });
}

/// Starts the board, and waits until it says its address.
fn serve(words: &[String]) -> (String, Child) {
    let program = env::var_os("CAKRAWALA").unwrap_or_else(|| "cakrawala".into());
    let mut command = Command::new(program);
    command.args(["board", "--no-open"]).args(words).stdin(Stdio::null()).stdout(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut board = command.spawn().expect("cakrawala");
    let mut lines = BufReader::new(board.stdout.take().expect("its words")).lines();
    let address = lines
        .by_ref()
        .map_while(Result::ok)
        .find_map(|line| line.split_once("The board is at ").map(|(_, address)| address.trim().to_owned()))
        .expect("an address");
    // Or the board could wait for somebody who reads.
    thread::spawn(move || lines.for_each(drop));
    (address, board)
}

fn end(board: &mut Child) {
    #[cfg(unix)]
    {
        let _ = Command::new("kill").args(["-INT", &board.id().to_string()]).status();
        let since = Instant::now();
        while since.elapsed() < Duration::from_secs(5) {
            if matches!(board.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
    let _ = board.kill();
    let _ = board.wait();
}

/// Says where the tests find the page, with the words of Chrome.
fn listening(data: &std::path::Path) {
    let file = data.join("EBWebView").join("DevToolsActivePort");
    for _ in 0..600 {
        if let Ok(text) = fs::read_to_string(&file) {
            let mut lines = text.lines();
            if let (Some(port), Some(path)) = (lines.next(), lines.next()) {
                eprintln!("DevTools listening on ws://127.0.0.1:{port}{path}");
                return;
            }
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// In the browser that the user has.
fn outside(address: &str) {
    if !address.starts_with("https://") && !address.starts_with("http://") {
        return;
    }
    eprintln!("outside: {address}");
    if env::var_os("APP_QUIET").is_some() {
        return;
    }
    let _ = if cfg!(windows) {
        Command::new("rundll32").args(["url.dll,FileProtocolHandler", address]).spawn()
    } else {
        Command::new("xdg-open").arg(address).spawn()
    };
}

fn home() -> PathBuf {
    let name = if cfg!(windows) { "LOCALAPPDATA" } else { "HOME" };
    PathBuf::from(env::var_os(name).expect("a home")).join("cakrawala-app-trial")
}

fn downloads() -> PathBuf {
    let place = env::var_os("APP_DOWNLOADS").map_or_else(|| home().join("saved"), PathBuf::from);
    let _ = fs::create_dir_all(&place);
    place
}
