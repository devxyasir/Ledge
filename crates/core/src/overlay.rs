//! Windows' own overlays: the snipping toolbar and friends. When one
//! of these stands where the bar is, the bar steps aside instead of
//! covering it, and comes back when it goes. Pure matching, so the
//! names can be tested without Windows.

/// What kind of system overlay a window is, if it is one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemOverlay {
    /// Win+Shift+S and the Snipping Tool: its toolbar stands at the
    /// top centre of the screen, exactly where a top bar is.
    Snipping,
    /// Shell surfaces that float over everything: quick settings,
    /// notifications, Start, search, the emoji panel, the lock screen.
    Shell,
}

fn stem(exe: &str) -> String {
    let name = exe.rsplit(['\\', '/']).next().unwrap_or(exe);
    name.strip_suffix(".exe").or_else(|| name.strip_suffix(".EXE")).unwrap_or(name).to_ascii_lowercase()
}

/// Decide from what a window says about itself: its program, its
/// window class and its app id. Any one of them naming a known
/// overlay is enough; an ordinary app never matches, whatever its
/// title says, so a browser tab called "Snipping Tool" is safe.
pub fn classify(exe: &str, class: &str, aumid: &str) -> Option<SystemOverlay> {
    let exe = stem(exe);
    let class = class.to_ascii_lowercase();
    let aumid = aumid.to_ascii_lowercase();
    let snipping = matches!(exe.as_str(), "screenclippinghost" | "snippingtool" | "snipandsketch" | "screenclipping")
        || class.contains("snippertoolbar")
        || class.contains("screenclipping")
        || aumid.starts_with("microsoft.screensketch")
        || aumid.starts_with("microsoft.windows.snippingtool");
    if snipping {
        return Some(SystemOverlay::Snipping);
    }
    let shell = matches!(exe.as_str(), "shellexperiencehost" | "startmenuexperiencehost" | "searchhost" | "textinputhost" | "lockapp" | "shellhost")
        || class == "windows.ui.core.corewindow" && aumid.starts_with("microsoft.windows.");
    shell.then_some(SystemOverlay::Shell)
}

/// Whether an overlay window's rectangle stands over the bar's strip
/// on its screen. Rectangles are `left, top, right, bottom` in
/// screen pixels. A snipping overlay covers the whole screen, so it
/// always counts; a shell panel counts only where it really reaches
/// the bar's edge, so Start at the bottom never ducks a top bar.
pub fn over_bar(overlay: (i32, i32, i32, i32), bar: (i32, i32, i32, i32)) -> bool {
    overlay.0 < bar.2 && bar.0 < overlay.2 && overlay.1 < bar.3 && bar.1 < overlay.3
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snipping_by_program_class_or_app_id() {
        for exe in [r"C:\Windows\System32\ScreenClippingHost.exe", r"C:\Program Files\WindowsApps\Microsoft.ScreenSketch_11\SnippingTool.exe", "SnipAndSketch.exe"] {
            assert_eq!(classify(exe, "Windows.UI.Core.CoreWindow", ""), Some(SystemOverlay::Snipping), "{exe}");
        }
        assert_eq!(classify("", "Microsoft-Windows-SnipperToolbar", ""), Some(SystemOverlay::Snipping));
        assert_eq!(classify("", "", "Microsoft.ScreenSketch_8wekyb3d8bbwe!App"), Some(SystemOverlay::Snipping));
    }

    #[test]
    fn shell_surfaces_and_ordinary_apps() {
        assert_eq!(classify(r"C:\Windows\SystemApps\ShellExperienceHost.exe", "", ""), Some(SystemOverlay::Shell));
        assert_eq!(classify("TextInputHost.exe", "", ""), Some(SystemOverlay::Shell));
        // A title is never read here, and ordinary programs do not match.
        assert_eq!(classify(r"C:\Program Files\Google\Chrome\Application\chrome.exe", "Chrome_WidgetWin_1", "Chrome"), None);
        assert_eq!(classify("SnippingToolHelper.exe", "", ""), None);
        assert_eq!(classify("", "Windows.UI.Core.CoreWindow", "Some.OtherApp_1!App"), None);
        assert_eq!(classify("", "", ""), None);
    }

    #[test]
    fn only_where_it_reaches_the_bar() {
        let top_bar = (0, 0, 1920, 58);
        // The snipping overlay covers the screen; its toolbar is top centre.
        assert!(over_bar((0, 0, 1920, 1080), top_bar));
        assert!(over_bar((760, 0, 1160, 48), top_bar));
        // Start stands at the bottom: a top bar stays.
        assert!(!over_bar((600, 420, 1320, 1032), top_bar));
        // And a bottom bar ducks for it.
        assert!(over_bar((600, 420, 1320, 1032), (0, 1022, 1920, 1080)));
        // Another screen entirely.
        assert!(!over_bar((1920, 0, 3840, 48), top_bar));
    }
}
