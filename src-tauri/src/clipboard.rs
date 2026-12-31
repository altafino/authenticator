//! Putting text on the system clipboard.
//!
//! Linux uses GTK here, not the clipboard plugin. The plugin (arboard 3.7) offers `UTF8_STRING`,
//! `text/plain;charset=utf-8` and `text/plain;charset=UTF-8`, but only answers requests for the
//! first. A program that asks for another one pastes nothing, after a copy that reported success.

use crate::state::CmdResult;

#[cfg(target_os = "linux")]
fn clipboard() -> Option<gtk::Clipboard> {
    gtk::Clipboard::default(&gtk::gdk::Display::default()?)
}

/// Not `async`, so Tauri runs it on the main thread, which GTK requires.
#[tauri::command]
pub fn copy_text(app: tauri::AppHandle, text: String) -> CmdResult<()> {
    #[cfg(target_os = "linux")]
    {
        let _ = app;
        clipboard().ok_or("No display to copy to")?.set_text(&text);
        Ok(())
    }
    #[cfg(not(target_os = "linux"))]
    {
        use tauri_plugin_clipboard_manager::ClipboardExt;
        app.clipboard().write_text(text).map_err(crate::state::err)
    }
}

/// On X11 a copy disappears with the program that made it, so on exit hand it to the desktop's
/// clipboard manager, if there is one. Wayland compositors that keep copies do so by themselves.
pub fn hand_over() {
    #[cfg(target_os = "linux")]
    if let Some(c) = clipboard() {
        c.store();
    }
}
