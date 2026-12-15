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
    if hwnd.0.is_null() { return Err("kein Fenster".into()); }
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

#[cfg(not(windows))]
pub fn text(_title: &str, _text: &str) -> Result<(), String> { Err("nicht verfügbar".into()) }
