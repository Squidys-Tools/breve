//! The files selected in the Explorer window in front, or on the desktop when it is in front, for
//! Quick convert. Ported from Zest, where it was checked on Windows 10 and 11 with tabs, a second
//! window and the desktop.
//!
//! The view that has the keyboard is the tab the user sees, so its own selection is read first.
//! Current Windows 11 builds refuse that, so Shell automation follows: Windows 11 keeps one
//! `ShellWindows` entry per tab under the one window, and the tab strip says which one is showing.

use std::ffi::c_void;
use std::path::Path;

use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoTaskMemFree, IDispatch,
    IServiceProvider,
};
use windows::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_I4};
use windows::Win32::UI::Accessibility::{
    AccessibleObjectFromWindow, CUIAutomation, IUIAutomation, IUIAutomationSelectionItemPattern,
    TreeScope_Descendants, UIA_ControlTypePropertyId, UIA_SelectionItemPatternId,
    UIA_TabItemControlTypeId,
};
use windows::Win32::UI::Shell::{
    CSIDL_DESKTOP, Folder2, IFolderView, IShellBrowser, IShellFolderViewDual2, IShellItemArray,
    IShellView, IShellWindows, IWebBrowser, IWebBrowserApp, SID_STopLevelBrowser,
    SIGDN_FILESYSPATH, SVGIO_SELECTION, SWC_DESKTOP, SWFO_NEEDDISPATCH, ShellWindows,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, FindWindowW, GUITHREADINFO, GetClassNameW, GetForegroundWindow,
    GetGUIThreadInfo, GetParent, GetWindowThreadProcessId, OBJID_NATIVEOM,
};
use windows::core::{BOOL, Interface, PWSTR, w};

use super::with_com;
use model::convert_menu::Menu;
use model::explorer::Selected;

/// Why nothing was read.
#[derive(Debug)]
pub enum Unread {
    /// The window in front is neither an Explorer window nor the desktop.
    NotExplorer,
    Failed(String),
}

/// Hears which way an answer came and why the others failed, for the live check.
pub type Trace<'a> = &'a mut dyn FnMut(&str);

/// What is selected in the Explorer window in front, or on the desktop. Blocks on Explorer's
/// process, so it runs off the UI thread.
pub fn selection(trace: Trace) -> Result<Selected, Unread> {
    with_com(COINIT_APARTMENTTHREADED, || {
        let front = unsafe { GetForegroundWindow() };
        if front.is_invalid() {
            return Err(Unread::NotExplorer);
        }
        if is_desktop(front) {
            trace("the desktop is in front");
            return desktop_selection(trace).map_err(Unread::Failed);
        }
        match focused_selection(front, trace) {
            Ok(selected) => {
                trace("read from the view that has the keyboard");
                return Ok(selected);
            }
            Err(err) => trace(&format!("the focused view gave nothing: {err}")),
        }
        automation_selection(front, trace)
    })
}

fn why(what: &'static str) -> impl Fn(windows::core::Error) -> String {
    move |err| format!("{what}: {err}")
}

/// The desktop's icon view's own object first; builds that refuse it still hand out the desktop's
/// `ShellWindows` entry, whose browser has the same view.
fn desktop_selection(trace: Trace) -> Result<Selected, String> {
    let view = desktop_view().ok_or("no desktop view under Progman or WorkerW")?;
    match native::<IShellView>(view) {
        Ok(shell_view) => return shell_view_selection(&shell_view),
        Err(err) => trace(&format!("no IShellView on the desktop: {err}")),
    }
    let entry = unsafe {
        let windows: IShellWindows =
            CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).map_err(why("no ShellWindows"))?;
        let mut hwnd = 0;
        windows
            .FindWindowSW(
                &number(CSIDL_DESKTOP as i32),
                &VARIANT::default(),
                SWC_DESKTOP,
                &mut hwnd,
                SWFO_NEEDDISPATCH,
            )
            .map_err(why("no desktop entry"))?
    };
    let provider = entry
        .cast::<IServiceProvider>()
        .map_err(why("no service provider"))?;
    trace("read from the desktop's ShellWindows entry");
    browser_selection(&provider)
}

/// The selection of the view the keyboard is in, through that view's own object, which comes as
/// an `IShellView`, an automation view or a service provider depending on the build.
fn focused_selection(frame: HWND, trace: Trace) -> Result<Selected, String> {
    let view = focused_view(frame).ok_or("the keyboard isn't in a file view")?;
    match native::<IShellView>(view) {
        Ok(shell_view) => return shell_view_selection(&shell_view),
        Err(err) => trace(&format!("no IShellView: {err}")),
    }
    let automation = native::<IDispatch>(view).and_then(|dispatch| {
        dispatch
            .cast::<IShellFolderViewDual2>()
            .map_err(why("not an automation view"))
    });
    match automation {
        Ok(folder_view) => return automation_view_selection(&folder_view),
        Err(err) => trace(&format!("no automation view: {err}")),
    }
    browser_selection(&native::<IServiceProvider>(view)?)
}

fn browser_selection(provider: &IServiceProvider) -> Result<Selected, String> {
    unsafe {
        let browser: IShellBrowser = provider
            .QueryService(&SID_STopLevelBrowser)
            .map_err(why("no shell browser"))?;
        let shell_view = browser
            .QueryActiveShellView()
            .map_err(why("no active view"))?;
        shell_view_selection(&shell_view)
    }
}

fn shell_view_selection(view: &IShellView) -> Result<Selected, String> {
    let folder = view
        .cast::<IFolderView>()
        .map_err(why("not a folder view"))?;
    unsafe {
        // `GetItemObject` fails with "element not found" on an empty selection.
        if folder
            .ItemCount(SVGIO_SELECTION)
            .map_err(why("no selection count"))?
            == 0
        {
            return Ok(Selected::Nothing);
        }
        let items: IShellItemArray = view
            .GetItemObject(SVGIO_SELECTION)
            .map_err(why("no selection"))?;
        let count = items.GetCount().map_err(why("no selection count"))?;
        // An item with no filesystem path (This PC) fails `GetDisplayName`: that is filtering.
        Ok(Selected::from_items(
            (0..count)
                .filter_map(|index| items.GetItemAt(index).ok())
                .map(|item| {
                    item.GetDisplayName(SIGDN_FILESYSPATH)
                        .ok()
                        .and_then(take_string)
                }),
        ))
    }
}

fn automation_view_selection(view: &IShellFolderViewDual2) -> Result<Selected, String> {
    unsafe {
        let items = view.SelectedItems().map_err(why("no selected items"))?;
        let count = items.Count().map_err(why("no selection count"))?;
        Ok(Selected::from_items(
            (0..count)
                .filter_map(|index| items.Item(&number(index)).ok())
                .map(|item| {
                    // A failing `IsFileSystem` never hides a real path; `from_items` filters it.
                    if item.IsFileSystem().is_ok_and(|on_disk| on_disk.0 == 0) {
                        return None;
                    }
                    item.Path().ok().map(|path| path.to_string())
                }),
        ))
    }
}

/// The selection through Shell automation, from the `ShellWindows` entries of `front`: the
/// showing tab's first, then the rest in order.
fn automation_selection(front: HWND, trace: Trace) -> Result<Selected, Unread> {
    let entries: Vec<IDispatch> = unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)
            .map_err(|err| Unread::Failed(format!("no ShellWindows: {err}")))?;
        let count = windows
            .Count()
            .map_err(|err| Unread::Failed(format!("no ShellWindows count: {err}")))?;
        (0..count)
            .filter_map(|index| windows.Item(&number(index)).ok())
            .filter(|entry| {
                entry
                    .cast::<IWebBrowserApp>()
                    .and_then(|app| app.HWND())
                    .is_ok_and(|hwnd| hwnd.0 == front.0 as isize)
            })
            .collect()
    };
    if entries.is_empty() {
        return Err(Unread::NotExplorer);
    }
    let mut order: Vec<usize> = (0..entries.len()).collect();
    if entries.len() > 1
        && let Some(showing) = showing_tab(front, &entries, trace)
    {
        order.sort_by_key(|&entry| entry != showing);
    }
    let mut last = None;
    for entry in order {
        let read = folder_view(&entries[entry]).and_then(|view| automation_view_selection(&view));
        match read {
            Ok(selected) => {
                trace(&format!("read from Shell automation, entry {entry}"));
                return Ok(selected);
            }
            Err(err) => {
                trace(&format!("entry {entry}: {err}"));
                last = Some(err);
            }
        }
    }
    Err(last.map_or(Unread::NotExplorer, Unread::Failed))
}

fn folder_view(entry: &IDispatch) -> Result<IShellFolderViewDual2, String> {
    unsafe {
        let browser: IWebBrowser = entry.cast().map_err(why("no IWebBrowser"))?;
        let document = browser.Document().map_err(why("no document"))?;
        document.cast().map_err(why("not a shell folder view"))
    }
}

fn folder_path(entry: &IDispatch) -> Option<String> {
    unsafe {
        let folder: Folder2 = folder_view(entry).ok()?.Folder().ok()?.cast().ok()?;
        Some(folder.Self_().ok()?.Path().ok()?.to_string())
    }
}

/// Which of `entries` is the tab showing in `frame`. The tab strip's order is taken to be the
/// entries' order only where the selected tab's name matches its entry's folder, so a drift
/// between the two falls back to the entries' order rather than to the wrong tab.
fn showing_tab(frame: HWND, entries: &[IDispatch], trace: Trace) -> Option<usize> {
    let (selected, names) = tab_strip(frame)?;
    trace(&format!("tabs {names:?}, showing {selected}"));
    let folder = folder_path(entries.get(selected)?)?;
    let leaf = Path::new(&folder).file_name()?.to_string_lossy();
    if leaf.eq_ignore_ascii_case(names.get(selected)?) {
        Some(selected)
    } else {
        trace(&format!("tab {selected} shows {leaf:?}, not its entry"));
        None
    }
}

/// The selected tab and every tab's name, through UI Automation. `None` without a tab strip
/// (Windows 10) or a selected tab.
fn tab_strip(frame: HWND) -> Option<(usize, Vec<String>)> {
    unsafe {
        let automation: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL).ok()?;
        let condition = automation
            .CreatePropertyCondition(
                UIA_ControlTypePropertyId,
                &number(UIA_TabItemControlTypeId.0),
            )
            .ok()?;
        let tabs = (automation.ElementFromHandle(frame).ok()?)
            .FindAll(TreeScope_Descendants, &condition)
            .ok()?;
        let mut names = Vec::new();
        let mut selected = None;
        for index in 0..tabs.Length().ok()? {
            let tab = tabs.GetElement(index).ok()?;
            names.push(tab.CurrentName().ok()?.to_string());
            let is_selected = tab
                .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                    UIA_SelectionItemPatternId,
                )
                .and_then(|pattern| pattern.CurrentIsSelected())
                .is_ok_and(|on| on.as_bool());
            if selected.is_none() && is_selected {
                selected = Some(names.len() - 1);
            }
        }
        Some((selected?, names))
    }
}

/// The `SHELLDLL_DefView` holding the keyboard focus of `frame`'s thread, if the focus is in one
/// and not in the address bar or the search box.
fn focused_view(frame: HWND) -> Option<HWND> {
    unsafe {
        let thread = GetWindowThreadProcessId(frame, None);
        if thread == 0 {
            return None;
        }
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        GetGUIThreadInfo(thread, &mut info).ok()?;
        let mut window = info.hwndFocus;
        loop {
            if window.is_invalid() {
                return None;
            }
            if class_name(window) == "SHELLDLL_DefView" {
                return Some(window);
            }
            if window == frame {
                return None;
            }
            window = GetParent(window).ok()?;
        }
    }
}

/// Whether `front` is the desktop: a `Progman` or `WorkerW` host, or a window inside one such as
/// the icon view, which a click on an icon puts in front.
fn is_desktop(front: HWND) -> bool {
    let mut window = Some(front);
    while let Some(hwnd) = window {
        if matches!(class_name(hwnd).as_str(), "Progman" | "WorkerW") {
            return true;
        }
        window = unsafe { GetParent(hwnd) }
            .ok()
            .filter(|parent| !parent.is_invalid() && *parent != hwnd);
    }
    false
}

/// The desktop's icon view: under `Progman`, or under a top-level `WorkerW` where the shell has
/// moved it.
fn desktop_view() -> Option<HWND> {
    let progman = unsafe { FindWindowW(w!("Progman"), None) }.ok();
    progman.and_then(child_view).or_else(|| {
        let mut found: Option<HWND> = None;
        #[expect(
            clippy::let_underscore_must_use,
            reason = "EnumWindows fails when the walk stops at the view it found"
        )]
        let _ = unsafe { EnumWindows(Some(visit_workerw), LPARAM(&raw mut found as isize)) };
        found
    })
}

unsafe extern "system" fn visit_workerw(hwnd: HWND, found: LPARAM) -> BOOL {
    // SAFETY: `desktop_view` passes its `Option<HWND>`, alive for the whole walk.
    let found = unsafe { &mut *(found.0 as *mut Option<HWND>) };
    if class_name(hwnd) == "WorkerW"
        && let Some(view) = child_view(hwnd)
    {
        *found = Some(view);
        return BOOL(0);
    }
    BOOL(1)
}

fn child_view(host: HWND) -> Option<HWND> {
    unsafe { FindWindowExW(Some(host), None, w!("SHELLDLL_DefView"), None) }
        .ok()
        .filter(|view| !view.is_invalid())
}

fn class_name(hwnd: HWND) -> String {
    let mut name = [0u16; 64];
    let len = unsafe { GetClassNameW(hwnd, &mut name) };
    String::from_utf16_lossy(&name[..usize::try_from(len).unwrap_or(0)])
}

/// A file view's own object, through oleacc.
fn native<T: Interface>(view: HWND) -> Result<T, String> {
    let mut object: *mut c_void = std::ptr::null_mut();
    unsafe {
        AccessibleObjectFromWindow(view, OBJID_NATIVEOM.0 as u32, &T::IID, &mut object)
            .map_err(why("no native object"))?;
        if object.is_null() {
            return Err("no native object".to_owned());
        }
        // SAFETY: a non-null object of the interface asked for, whose reference this now owns.
        Ok(T::from_raw(object))
    }
}

/// A string the shell allocated, freed.
fn take_string(name: PWSTR) -> Option<String> {
    unsafe {
        let text = name.to_string().ok();
        CoTaskMemFree(Some(name.0 as *const c_void));
        text
    }
}

/// A `VT_I4` variant: the index `ShellWindows` and `FolderItems` take, and a UIA control type.
fn number(value: i32) -> VARIANT {
    VARIANT {
        Anonymous: VARIANT_0 {
            Anonymous: std::mem::ManuallyDrop::new(VARIANT_0_0 {
                vt: VT_I4,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: VARIANT_0_0_0 { lVal: value },
            }),
        },
    }
}

/// `breve --check-selection`: prints what the window in front has selected and the ring it would
/// get, then exits, for `scripts/check-explorer.ps1`.
pub fn check() {
    let mut trace = |line: &str| println!("trace: {line}");
    match selection(&mut trace) {
        Ok(Selected::Files(files)) => {
            println!("files: {files:?}");
            println!("first choices: {:?}", Menu::new(&files).choices());
        }
        Ok(Selected::Nothing) => println!("nothing selected"),
        Ok(Selected::Virtual) => println!("only virtual items"),
        Err(Unread::NotExplorer) => println!("not an Explorer window"),
        Err(Unread::Failed(err)) => println!("failed: {err}"),
    }
}
