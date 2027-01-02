//! „Teilen“: Text über das Teilen-Fenster von Windows weitergeben (Nearby Sharing, Mail, Apps).

/// Öffnet das Windows-Teilen-Fenster für das Cardfold-Fenster im Vordergrund.
#[cfg(windows)]
pub fn text(title: &str, text: &str) -> Result<(), String> {
    use windows::core::{factory, HSTRING};
    use windows::ApplicationModel::DataTransfer::{DataRequestedEventArgs, DataTransferManager};
    use windows::Foundation::TypedEventHandler;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Shell::IDataTransferManagerInterop;

    let hwnd = HWND(unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() } as _);
    if hwnd.0.is_null() { return Err(crate::i18n::t("errNoWindow")); }
    let title = HSTRING::from(title);
    let body = HSTRING::from(text);
    let interop: IDataTransferManagerInterop = factory::<DataTransferManager, IDataTransferManagerInterop>().map_err(|e| e.message())?;
    let dtm: DataTransferManager = unsafe { interop.GetForWindow(hwnd) }.map_err(|e| e.message())?;
    // Nur ein Empfänger zur Zeit: frühere Anmeldungen dieses Fensters bleiben sonst bestehen.
    thread_local! { static TOKEN: std::cell::Cell<Option<i64>> = const { std::cell::Cell::new(None) }; }
    if let Some(t) = TOKEN.with(|t| t.take()) { let _ = dtm.RemoveDataRequested(t); }
    let token = dtm.DataRequested(&TypedEventHandler::new(move |_, args: windows::core::Ref<DataRequestedEventArgs>| {
        if let Some(args) = args.as_ref() {
            let data = args.Request()?.Data()?;
            data.Properties()?.SetTitle(&title)?;
            data.SetText(&body)?;
        }
        Ok(())
    })).map_err(|e| e.message())?;
    TOKEN.with(|t| t.set(Some(token)));
    unsafe { interop.ShowShareUIForWindow(hwnd) }.map_err(|e| e.message())
}

/// Ohne Teilen-Fenster des Systems: neue E-Mail im Standardprogramm.
#[cfg(not(windows))]
pub fn text(title: &str, text: &str) -> Result<(), String> {
    let k = |s: &str| s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
    std::process::Command::new("xdg-open").arg(format!("mailto:?subject={}&body={}", k(title), k(&text.replace('\n', "\r\n")))).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Webadresse oder E-Mail mit dem Standardprogramm öffnen (Browser, Mailprogramm).
pub fn open_external(target: &str) -> bool {
    let t = target.trim();
    if t.is_empty() { return false; }
    // Nur Web- und Mailadressen: keine Programme oder Dateien aus Tresordaten starten.
    let low = t.to_lowercase();
    let ziel = if low.starts_with("https://") || low.starts_with("http://") || low.starts_with("mailto:") { t.to_string() }
        else if t.contains('@') && !t.contains(' ') && !t.contains('/') { format!("mailto:{t}") }
        else if !t.contains(' ') && t.contains('.') && !t.contains('\\') { format!("https://{t}") }
        else { return false };
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SHELLEXECUTEINFOW};
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let verb = wide("open");
        let file = wide(&ziel);
        let mut sei: SHELLEXECUTEINFOW = std::mem::zeroed();
        sei.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        sei.lpVerb = verb.as_ptr();
        sei.lpFile = file.as_ptr();
        sei.nShow = 1; // SW_SHOWNORMAL
        ShellExecuteExW(&mut sei) != 0
    }
    #[cfg(not(windows))]
    { std::process::Command::new("xdg-open").arg(&ziel).spawn().is_ok() }
}

/// Webseite eines Bezahldienstes (auf dem PC statt der Handy-App).
pub fn provider_web(id: &str) -> Option<&'static str> {
    Some(match id {
        "yape" => "https://www.yape.com.pe",
        "plin" => "https://www.plin.pe",
        "paypal" => "https://www.paypal.com",
        "wise" => "https://wise.com",
        "revolut" => "https://www.revolut.com",
        "bizum" => "https://bizum.es",
        "mbway" => "https://www.mbway.pt",
        "twint" => "https://www.twint.ch",
        "swish" => "https://www.swish.nu",
        "vipps" => "https://vippsmobilepay.com",
        "mercadopago" => "https://www.mercadopago.com",
        "nequi" => "https://www.nequi.com.co",
        "daviplata" => "https://www.daviplata.com",
        "zelle" => "https://www.zellepay.com",
        "venmo" => "https://venmo.com",
        "cashapp" => "https://cash.app",
        "alipay" => "https://www.alipay.com",
        _ => return None,
    })
}
