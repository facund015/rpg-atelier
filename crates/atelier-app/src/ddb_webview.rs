#[cfg(feature = "ddb-auth")]
use atelier_net::ddb_auth::{is_valid_profile_id, redact_secrets};

#[cfg(not(feature = "ddb-auth"))]
pub fn is_valid_profile_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

#[cfg(not(feature = "ddb-auth"))]
fn redact_secrets(text: &str, secrets: &[&str]) -> String {
    let mut sanitized = text.to_string();
    for &secret in secrets {
        let trimmed = secret.trim();
        if !trimmed.is_empty() {
            sanitized = sanitized.replace(trimmed, "[REDACTED]");
        }
    }
    sanitized.replace(['\r', '\n'], " ")
}

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DdbLoginOutcome {
    SignedIn,
    Cancelled,
    Error(String),
}

/// Parses `--ddb-login --profile <id>` before `eframe::run_native`.
/// Returns `Ok(None)` for normal app startup.
pub fn parse_ddb_login_args<I: IntoIterator<Item = String>>(args: I) -> Result<Option<String>, String> {
    let list: Vec<String> = args.into_iter().collect();
    if !list.iter().any(|a| a == "--ddb-login") {
        return Ok(None);
    }
    let mut profile_id: Option<String> = None;
    let mut iter = list.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--ddb-login" => {}
            "--profile" => {
                let val = iter
                    .next()
                    .ok_or_else(|| String::from("missing value after --profile"))?;
                if !is_valid_profile_id(&val) {
                    return Err(String::from("invalid profile ID for --ddb-login"));
                }
                profile_id = Some(val);
            }
            other => {
                return Err(format!("unexpected argument for --ddb-login: {other}"));
            }
        }
    }
    profile_id
        .map(Some)
        .ok_or_else(|| String::from("--ddb-login requires --profile <id>"))
}

/// Formats subprocess exit status strictly as `ok`, `cancelled`, or sanitized `error: ...`.
pub fn format_subprocess_result(outcome: &DdbLoginOutcome, secret_hints: &[&str]) -> (String, i32) {
    match outcome {
        DdbLoginOutcome::SignedIn => (String::from("ok"), 0),
        DdbLoginOutcome::Cancelled => (String::from("cancelled"), 0),
        DdbLoginOutcome::Error(msg) => (
            format!("error: {}", redact_secrets(msg, secret_hints)),
            1,
        ),
    }
}

/// Parses the parent-side stdout line emitted by the sign-in subprocess.
#[allow(dead_code)]
pub fn parse_subprocess_output(stdout: &str, success: bool) -> DdbLoginOutcome {
    let line = stdout.lines().rev().find(|l| !l.trim().is_empty()).map(str::trim);
    match line {
        Some("ok") if success => DdbLoginOutcome::SignedIn,
        Some("cancelled") => DdbLoginOutcome::Cancelled,
        Some(rest) if rest.starts_with("error:") => {
            DdbLoginOutcome::Error(rest.trim_start_matches("error:").trim().to_string())
        }
        Some(other) if !success => DdbLoginOutcome::Error(other.to_string()),
        None if !success => DdbLoginOutcome::Error(String::from("sign-in helper exited with an error")),
        _ => DdbLoginOutcome::Cancelled,
    }
}

#[allow(dead_code)]
fn is_ddb_host(host: &str) -> bool {
    let trimmed = host.trim_start_matches('.');
    trimmed.eq_ignore_ascii_case("dndbeyond.com")
        || trimmed.to_ascii_lowercase().ends_with(".dndbeyond.com")
}

#[allow(dead_code)]
fn is_ddb_cookie_domain(domain: Option<&str>) -> bool {
    domain.is_some_and(is_ddb_host)
}

#[allow(dead_code)]
fn strip_url_query(url: &str) -> &str {
    url.split(['?', '#']).next().unwrap_or(url)
}

#[allow(dead_code)]
fn url_host(url: &str) -> String {
    let without_scheme = url
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(url);
    without_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .to_string()
}

#[allow(dead_code)]
fn url_path(url: &str) -> &str {
    let stripped = strip_url_query(url);
    let without_scheme = stripped
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(stripped);
    match without_scheme.find('/') {
        Some(idx) => &without_scheme[idx..],
        None => "/",
    }
}

#[allow(dead_code)]
fn should_check_cookies_on_load(url: &str, saw_popup: bool) -> bool {
    let host = url_host(url);
    if !is_ddb_host(&host) {
        return false;
    }
    let path = url_path(url);
    saw_popup || (path != "/sign-in" && path != "/sign-in/")
}

#[allow(dead_code)]
fn pick_cobalt_cookie<'a>(
    cookies: impl IntoIterator<Item = (&'a str, &'a str, Option<&'a str>)>,
) -> Option<String> {
    let mut fallback = None;
    for (name, value, domain) in cookies {
        if name == "CobaltSession" && !value.trim().is_empty() {
            if is_ddb_cookie_domain(domain) {
                return Some(value.to_string());
            }
            if domain.is_none() && fallback.is_none() {
                fallback = Some(value.to_string());
            }
        }
    }
    fallback
}

#[allow(dead_code)]
struct TempWebContextDir {
    path: std::path::PathBuf,
}

#[allow(dead_code)]
impl TempWebContextDir {
    fn create_in(base: &std::path::Path, profile_id: &str) -> Result<Self, String> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = base.join(format!(
            "rpg_atelier_ddb_webview_{profile_id}_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("failed to create temporary WebView directory: {e}"))?;
        Ok(Self { path: dir })
    }

    fn path(&self) -> &std::path::Path {
        &self.path
    }
}

impl Drop for TempWebContextDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[cfg(feature = "ddb-webview")]
pub fn run_ddb_login_subprocess(profile_id: &str) -> (String, i32) {
    if !is_valid_profile_id(profile_id) {
        return format_subprocess_result(
            &DdbLoginOutcome::Error(String::from("invalid profile ID")),
            &[],
        );
    }
    match webview_impl::capture_and_store_cobalt(profile_id) {
        Ok(Some(secret_hint)) => {
            format_subprocess_result(&DdbLoginOutcome::SignedIn, &[&secret_hint])
        }
        Ok(None) => format_subprocess_result(&DdbLoginOutcome::Cancelled, &[]),
        Err(err) => format_subprocess_result(&DdbLoginOutcome::Error(err), &[]),
    }
}

#[cfg(not(feature = "ddb-webview"))]
pub fn run_ddb_login_subprocess(_profile_id: &str) -> (String, i32) {
    format_subprocess_result(
        &DdbLoginOutcome::Error(String::from(
            "native WebView sign-in is disabled in this build",
        )),
        &[],
    )
}

#[cfg(feature = "ddb-webview")]
mod webview_impl {
    use super::{pick_cobalt_cookie, should_check_cookies_on_load};
    #[cfg(not(target_os = "macos"))]
    use super::TempWebContextDir;
    use atelier_net::ddb_auth::{redact_secrets, CredentialStore, KeyringCredentialStore};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};
    use tao::event::{Event, WindowEvent};
    use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
    use tao::platform::run_return::EventLoopExtRunReturn;
    use tao::window::WindowBuilder;
    #[cfg(not(target_os = "macos"))]
    use wry::{NewWindowResponse, WebContext};
    use wry::{PageLoadEvent, WebView, WebViewBuilder};

    const SIGN_IN_URL: &str = "https://www.dndbeyond.com/sign-in";
    const COOKIE_FALLBACK_URL: &str = "https://www.dndbeyond.com/";

    #[derive(Debug, Clone, Copy)]
    enum UserEvent {
        CheckCookies,
    }

    #[cfg(target_os = "macos")]
    fn schedule_delayed_cookie_checks(proxy: EventLoopProxy<UserEvent>) {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1500));
            let _ = proxy.send_event(UserEvent::CheckCookies);
            std::thread::sleep(Duration::from_millis(2500));
            let _ = proxy.send_event(UserEvent::CheckCookies);
        });
    }

    #[cfg(not(target_os = "macos"))]
    fn schedule_popup_cookie_polling(proxy: EventLoopProxy<UserEvent>, stop: Arc<AtomicBool>) {
        std::thread::spawn(move || {
            for _ in 0..80 {
                std::thread::sleep(Duration::from_millis(1500));
                if stop.load(Ordering::Relaxed)
                    || proxy.send_event(UserEvent::CheckCookies).is_err()
                {
                    break;
                }
            }
        });
    }

    #[cfg(target_os = "macos")]
    mod macos_popup {
        use super::{schedule_delayed_cookie_checks, EventLoopProxy, UserEvent};
        use crate::ddb_webview::{is_ddb_host, url_host};
        use objc2::rc::Retained;
        use objc2::runtime::ProtocolObject;
        use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly};
        use objc2_app_kit::{
            NSBackingStoreType, NSScreen, NSWindow, NSWindowDelegate, NSWindowStyleMask,
        };
        use objc2_foundation::{
            NSError, NSNotification, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize,
        };
        use objc2_web_kit::{WKNavigation, WKNavigationDelegate, WKUIDelegate, WKWebView};
        use std::cell::RefCell;
        use std::rc::Rc;
        use wry::{NewWindowFeatures, NewWindowResponse};

        pub struct PopupEntry {
            pub window_ptr: usize,
            pub ns_window: Retained<NSWindow>,
            pub webview: Retained<WKWebView>,
            pub _delegate: Retained<PopupDelegate>,
        }

        impl Drop for PopupEntry {
            fn drop(&mut self) {
                self.ns_window.setDelegate(None);
                unsafe {
                    self.webview.setUIDelegate(None);
                    self.webview.setNavigationDelegate(None);
                }
                self.webview.removeFromSuperview();
            }
        }

        pub struct PopupDelegateIvars {
            popups: Rc<RefCell<Vec<PopupEntry>>>,
            window_ptr: usize,
            proxy: EventLoopProxy<UserEvent>,
        }

        define_class!(
            #[unsafe(super(NSObject))]
            #[thread_kind = MainThreadOnly]
            #[ivars = PopupDelegateIvars]
            pub struct PopupDelegate;

            unsafe impl NSObjectProtocol for PopupDelegate {}

            unsafe impl NSWindowDelegate for PopupDelegate {
                #[unsafe(method(windowWillClose:))]
                fn window_will_close(&self, _notification: &NSNotification) {
                    let ivars = self.ivars();
                    if let Ok(mut list) = ivars.popups.try_borrow_mut() {
                        list.retain(|e| e.window_ptr != ivars.window_ptr);
                    }
                    let _ = ivars.proxy.send_event(UserEvent::CheckCookies);
                    schedule_delayed_cookie_checks(ivars.proxy.clone());
                }
            }

            unsafe impl WKUIDelegate for PopupDelegate {
                #[unsafe(method(webViewDidClose:))]
                unsafe fn web_view_did_close(&self, web_view: &WKWebView) {
                    let ivars = self.ivars();
                    if let Some(win) = web_view.window() {
                        win.close();
                    }
                    let _ = ivars.proxy.send_event(UserEvent::CheckCookies);
                    schedule_delayed_cookie_checks(ivars.proxy.clone());
                }
            }

            unsafe impl WKNavigationDelegate for PopupDelegate {
                #[unsafe(method(webView:didFinishNavigation:))]
                unsafe fn did_finish_navigation(
                    &self,
                    web_view: &WKWebView,
                    _navigation: Option<&WKNavigation>,
                ) {
                    let ivars = self.ivars();
                    if let Some(url) = web_view
                        .URL()
                        .and_then(|u| u.absoluteString())
                        .map(|s| s.to_string())
                    {
                        if is_ddb_host(&url_host(&url)) {
                            let _ = ivars.proxy.send_event(UserEvent::CheckCookies);
                        }
                    }
                }

                #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
                unsafe fn did_fail_provisional_navigation(
                    &self,
                    _web_view: &WKWebView,
                    _navigation: Option<&WKNavigation>,
                    _error: &NSError,
                ) {
                }

                #[unsafe(method(webView:didFailNavigation:withError:))]
                unsafe fn did_fail_navigation(
                    &self,
                    _web_view: &WKWebView,
                    _navigation: Option<&WKNavigation>,
                    _error: &NSError,
                ) {
                }
            }
        );

        pub fn open_popup(
            features: NewWindowFeatures,
            popups: Rc<RefCell<Vec<PopupEntry>>>,
            proxy: EventLoopProxy<UserEvent>,
        ) -> NewWindowResponse {
            let mtm = MainThreadMarker::new().expect("popup must be opened on main thread");
            let size = features
                .size
                .map(|s| NSSize::new(s.width.max(320.0), s.height.max(320.0)))
                .unwrap_or_else(|| NSSize::new(520.0, 680.0));

            let screen_height = features
                .opener
                .webview
                .window()
                .and_then(|w| w.screen())
                .or_else(|| NSScreen::mainScreen(mtm))
                .map(|s| s.frame().size.height);

            let origin = match (features.position, screen_height) {
                (Some(pos), Some(sh)) => NSPoint::new(pos.x, (sh - pos.y - size.height).max(0.0)),
                _ => NSPoint::new(120.0, 120.0),
            };

            let rect = NSRect::new(origin, size);
            let style = NSWindowStyleMask::Titled
                | NSWindowStyleMask::Closable
                | NSWindowStyleMask::Miniaturizable
                | NSWindowStyleMask::Resizable;

            let window = unsafe {
                NSWindow::initWithContentRect_styleMask_backing_defer(
                    mtm.alloc::<NSWindow>(),
                    rect,
                    style,
                    NSBackingStoreType::Buffered,
                    false,
                )
            };
            unsafe { window.setReleasedWhenClosed(false) };

            let webview = unsafe {
                WKWebView::initWithFrame_configuration(
                    mtm.alloc::<WKWebView>(),
                    NSRect::new(NSPoint::ZERO, size),
                    &features.opener.target_configuration,
                )
            };

            let window_ptr = Retained::as_ptr(&window) as usize;
            let delegate: Retained<PopupDelegate> = unsafe {
                msg_send![
                    super(mtm.alloc::<PopupDelegate>().set_ivars(PopupDelegateIvars {
                        popups: popups.clone(),
                        window_ptr,
                        proxy,
                    })),
                    init
                ]
            };

            let win_delegate = ProtocolObject::from_ref(&*delegate);
            let ui_delegate = ProtocolObject::from_ref(&*delegate);
            let nav_delegate = ProtocolObject::from_ref(&*delegate);
            window.setDelegate(Some(win_delegate));
            unsafe {
                webview.setUIDelegate(Some(ui_delegate));
                webview.setNavigationDelegate(Some(nav_delegate));
            }

            window.setContentView(Some(&webview));
            window.makeKeyAndOrderFront(None);

            popups.borrow_mut().push(PopupEntry {
                window_ptr,
                ns_window: window,
                webview: webview.clone(),
                _delegate: delegate,
            });

            NewWindowResponse::Create { webview }
        }

        pub fn close_all_popups(popups: &Rc<RefCell<Vec<PopupEntry>>>) {
            let windows: Vec<Retained<NSWindow>> =
                popups.borrow().iter().map(|e| e.ns_window.clone()).collect();
            for win in windows {
                win.close();
            }
            popups.borrow_mut().clear();
        }
    }

    fn read_cobalt_cookie(webview: &WebView) -> Option<String> {
        if let Ok(cookies) = webview.cookies() {
            if let Some(found) =
                pick_cobalt_cookie(cookies.iter().map(|c| (c.name(), c.value(), c.domain())))
            {
                return Some(found);
            }
        }
        if let Ok(cookies) = webview.cookies_for_url(COOKIE_FALLBACK_URL) {
            if let Some(found) =
                pick_cobalt_cookie(cookies.iter().map(|c| (c.name(), c.value(), c.domain())))
            {
                return Some(found);
            }
        }
        None
    }

    pub fn capture_and_store_cobalt(profile_id: &str) -> Result<Option<String>, String> {
        let mut event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
        #[cfg(target_os = "macos")]
        {
            use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
            event_loop.set_activation_policy(ActivationPolicy::Regular);
            event_loop.set_activate_ignoring_other_apps(true);
        }
        let proxy = event_loop.create_proxy();

        let window = WindowBuilder::new()
            .with_title("Sign in to D&D Beyond — RPG Atelier")
            .with_inner_size(tao::dpi::LogicalSize::new(1000.0, 760.0))
            .build(&event_loop)
            .map_err(|e| format!("failed to create sign-in window: {e}"))?;
        window.set_focus();

        let saw_popup = Arc::new(AtomicBool::new(false));
        let saw_popup_req = Arc::clone(&saw_popup);
        let saw_popup_load = Arc::clone(&saw_popup);
        #[cfg(not(target_os = "macos"))]
        let stop_polling = Arc::new(AtomicBool::new(false));
        #[cfg(not(target_os = "macos"))]
        let stop_polling_req = Arc::clone(&stop_polling);

        #[cfg(target_os = "macos")]
        let popups = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        #[cfg(target_os = "macos")]
        let popups_req = popups.clone();
        let proxy_req = proxy.clone();
        let proxy_load = proxy.clone();

        #[cfg(not(target_os = "macos"))]
        let _temp_web_dir = TempWebContextDir::create_in(&std::env::temp_dir(), profile_id)?;
        #[cfg(not(target_os = "macos"))]
        let mut web_context = WebContext::new(Some(_temp_web_dir.path().to_path_buf()));

        #[cfg(target_os = "macos")]
        let builder = WebViewBuilder::new();
        #[cfg(not(target_os = "macos"))]
        let builder = WebViewBuilder::new_with_web_context(&mut web_context);

        let builder = builder
            .with_url(SIGN_IN_URL)
            .with_new_window_req_handler(move |_url, features| {
                saw_popup_req.store(true, Ordering::Relaxed);
                #[cfg(target_os = "macos")]
                {
                    macos_popup::open_popup(features, popups_req.clone(), proxy_req.clone())
                }
                #[cfg(not(target_os = "macos"))]
                {
                    let _ = &features;
                    schedule_popup_cookie_polling(
                        proxy_req.clone(),
                        Arc::clone(&stop_polling_req),
                    );
                    NewWindowResponse::Allow
                }
            })
            .with_on_page_load_handler(move |event, url| {
                if matches!(event, PageLoadEvent::Finished)
                    && should_check_cookies_on_load(&url, saw_popup_load.load(Ordering::Relaxed))
                {
                    let _ = proxy_load.send_event(UserEvent::CheckCookies);
                }
            });

        #[cfg(target_os = "linux")]
        let webview = {
            use tao::platform::unix::WindowExtUnix;
            use wry::WebViewBuilderExtUnix;
            let vbox = window
                .default_vbox()
                .ok_or_else(|| String::from("sign-in window is missing GTK container"))?;
            builder
                .build_gtk(vbox)
                .map_err(|e| format!("failed to build WebView: {e}"))?
        };
        #[cfg(not(target_os = "linux"))]
        let webview = builder
            .build(&window)
            .map_err(|e| format!("failed to build WebView: {e}"))?;

        let mut window_opt = Some(window);
        let mut webview_opt = Some(webview);
        let mut captured: Option<String> = None;
        let mut last_check: Option<Instant> = None;

        event_loop.run_return(|event, _, control_flow| {
            *control_flow = ControlFlow::Wait;
            let is_check = matches!(event, Event::UserEvent(UserEvent::CheckCookies));
            let close_requested = matches!(
                event,
                Event::WindowEvent {
                    event: WindowEvent::CloseRequested,
                    ..
                }
            );
            if !is_check && !close_requested {
                return;
            }
            if is_check
                && !close_requested
                && last_check.is_some_and(|t| t.elapsed() < Duration::from_millis(500))
            {
                return;
            }
            last_check = Some(Instant::now());

            if let Some(wv) = webview_opt.as_ref() {
                if let Some(val) = read_cobalt_cookie(wv) {
                    captured = Some(val);
                }
            }
            if captured.is_some() || close_requested {
                #[cfg(not(target_os = "macos"))]
                stop_polling.store(true, Ordering::Relaxed);
                #[cfg(target_os = "macos")]
                macos_popup::close_all_popups(&popups);
                if let Some(wv) = webview_opt.take() {
                    let _ = wv.clear_all_browsing_data();
                    drop(wv);
                }
                if let Some(win) = window_opt.take() {
                    win.set_visible(false);
                    drop(win);
                }
                *control_flow = ControlFlow::Exit;
            }
        });

        #[cfg(not(target_os = "macos"))]
        stop_polling.store(true, Ordering::Relaxed);
        #[cfg(target_os = "macos")]
        macos_popup::close_all_popups(&popups);
        drop(webview_opt);
        drop(window_opt);
        #[cfg(not(target_os = "macos"))]
        drop(web_context);

        if let Some(cobalt) = captured {
            KeyringCredentialStore::new()
                .set_cobalt_session(profile_id, &cobalt)
                .map_err(|e| redact_secrets(&e.to_string(), &[&cobalt]))?;
            Ok(Some(cobalt))
        } else {
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ddb_login_args_and_validates_profile_id() {
        assert_eq!(parse_ddb_login_args(Vec::<String>::new()), Ok(None));
        assert_eq!(
            parse_ddb_login_args(vec![
                String::from("--ddb-login"),
                String::from("--profile"),
                String::from("__gm__"),
            ]),
            Ok(Some(String::from("__gm__")))
        );
        assert!(parse_ddb_login_args(vec![String::from("--ddb-login")]).is_err());
        assert!(parse_ddb_login_args(vec![
            String::from("--ddb-login"),
            String::from("--profile"),
            String::from("bad/id"),
        ])
        .is_err());
        assert!(parse_ddb_login_args(vec![
            String::from("--ddb-login"),
            String::from("--extra"),
        ])
        .is_err());
    }

    #[test]
    fn matches_ddb_cookie_domains_and_load_triggers() {
        assert!(is_ddb_cookie_domain(Some("dndbeyond.com")));
        assert!(is_ddb_cookie_domain(Some(".dndbeyond.com")));
        assert!(is_ddb_cookie_domain(Some("www.dndbeyond.com")));
        assert!(!is_ddb_cookie_domain(Some("evil-dndbeyond.com")));
        assert!(!is_ddb_cookie_domain(None));

        assert!(!should_check_cookies_on_load(
            "https://www.dndbeyond.com/sign-in",
            false
        ));
        assert!(should_check_cookies_on_load(
            "https://www.dndbeyond.com/sign-in",
            true
        ));
        assert!(should_check_cookies_on_load(
            "https://www.dndbeyond.com/characters",
            false
        ));
        assert!(!should_check_cookies_on_load(
            "https://accounts.google.com/o/oauth2/v2/auth",
            true
        ));
    }

    #[test]
    fn formats_and_parses_subprocess_stdout_without_secrets() {
        let (ok_line, ok_code) = format_subprocess_result(&DdbLoginOutcome::SignedIn, &["sec"]);
        assert_eq!((ok_line.as_str(), ok_code), ("ok", 0));
        assert_eq!(parse_subprocess_output("ok\n", true), DdbLoginOutcome::SignedIn);

        let (cancel_line, cancel_code) =
            format_subprocess_result(&DdbLoginOutcome::Cancelled, &[]);
        assert_eq!((cancel_line.as_str(), cancel_code), ("cancelled", 0));
        assert_eq!(
            parse_subprocess_output("cancelled", true),
            DdbLoginOutcome::Cancelled
        );

        let (err_line, err_code) = format_subprocess_result(
            &DdbLoginOutcome::Error(String::from("bad cookie=secret-token-xyz")),
            &["secret-token-xyz"],
        );
        assert_eq!(err_code, 1);
        assert!(!err_line.contains("secret-token-xyz"));
        assert!(err_line.starts_with("error: "));
        assert!(err_line.contains("[REDACTED]"));
        assert_eq!(
            parse_subprocess_output(&err_line, false),
            DdbLoginOutcome::Error(String::from("bad cookie=[REDACTED]"))
        );
    }

    #[test]
    fn temp_web_context_dir_creates_and_cleans_up_on_drop() {
        let base = std::env::temp_dir().join(format!(
            "rpg_atelier_webctx_test_parent_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();

        let created_path = {
            let guard = TempWebContextDir::create_in(&base, "profile-a").unwrap();
            let p = guard.path().to_path_buf();
            assert!(p.is_dir());
            std::fs::write(p.join("cookie.db"), b"temp").unwrap();
            p
        };
        assert!(!created_path.exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn pick_cobalt_cookie_prefers_ddb_domain_and_falls_back_to_none_domain() {
        let prioritized = pick_cobalt_cookie([
            ("other", "skip", Some("dndbeyond.com")),
            ("CobaltSession", "fallback-val", None),
            ("CobaltSession", "evil-val", Some("evil-dndbeyond.com")),
            ("CobaltSession", "ddb-val", Some(".dndbeyond.com")),
        ]);
        assert_eq!(prioritized.as_deref(), Some("ddb-val"));

        let fallback_only = pick_cobalt_cookie([
            ("CobaltSession", "   ", Some("dndbeyond.com")),
            ("CobaltSession", "none-domain-val", None),
        ]);
        assert_eq!(fallback_only.as_deref(), Some("none-domain-val"));

        let rejected = pick_cobalt_cookie([("CobaltSession", "x", Some("example.com"))]);
        assert_eq!(rejected, None);
    }
}
