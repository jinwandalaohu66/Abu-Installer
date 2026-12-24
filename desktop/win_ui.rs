//! A single native Windows executable. All controls belong to the UI thread.
//! Only safe, local status messages cross the channel from the install worker.
use crate::{assistant, platform, release};
use serde_json::Value;
use std::{
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
const STATUS: u32 = WM_APP + 1;
const ACTION: u32 = WM_APP + 2;
const PRIMARY: usize = 101;
const CHECK: usize = 102;
const OFFICIAL: usize = 103;
const COPY: usize = 104;
const CREDIT: usize = 105;
const UPDATE: usize = 106;
const EXIT: usize = 107;
const HELP: usize = 108;
const CONTACT: usize = 109;
const QQ: &str = "1284313020";

// Copy only the public number, and only when explicitly requested.
unsafe fn copy_qq(owner: HWND) -> bool {
    use windows_sys::Win32::System::{DataExchange::*, Memory::*};
    const CF_UNICODETEXT: u32 = 13;
    let s = wide(QQ);
    let memory = GlobalAlloc(GMEM_MOVEABLE, std::mem::size_of_val(s.as_slice()));
    if memory.is_null() {
        return false;
    }
    let dest = GlobalLock(memory) as *mut u16;
    if !dest.is_null() {
        std::ptr::copy_nonoverlapping(s.as_ptr(), dest, s.len());
        GlobalUnlock(memory);
        if OpenClipboard(owner) != 0 {
            let ok = EmptyClipboard() != 0 && !SetClipboardData(CF_UNICODETEXT, memory).is_null();
            CloseClipboard();
            if ok {
                return true; // The clipboard now owns the allocation.
            }
        }
    }
    GlobalFree(memory);
    false
}

unsafe fn contact(owner: HWND) {
    let title = wide("联系阿布");
    let heading = wide("安装遇到问题？");
    let body = wide(&format!("QQ    {QQ}\n邮箱    abu@byabu.org\n\n请附上 Windows 版本和错误代码。不要发送密码、验证码或密钥。助手不会自动上传日志。"));
    let qq = wide("复制 QQ 号");
    let mail = wide("写邮件");
    let buttons = [
        TASKDIALOG_BUTTON {
            nButtonID: 101,
            pszButtonText: qq.as_ptr(),
        },
        TASKDIALOG_BUTTON {
            nButtonID: 102,
            pszButtonText: mail.as_ptr(),
        },
    ];
    let options = TASKDIALOGCONFIG {
        cbSize: std::mem::size_of::<TASKDIALOGCONFIG>() as u32,
        hwndParent: owner,
        dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | TDF_POSITION_RELATIVE_TO_WINDOW,
        dwCommonButtons: TDCBF_CLOSE_BUTTON,
        pszWindowTitle: title.as_ptr(),
        pszMainInstruction: heading.as_ptr(),
        pszContent: body.as_ptr(),
        pButtons: buttons.as_ptr(),
        cButtons: buttons.len() as u32,
        nDefaultButton: IDCLOSE,
        ..Default::default()
    };
    let mut clicked = 0;
    if TaskDialogIndirect(&options, &mut clicked, null_mut(), null_mut()) < 0 {
        MessageBoxW(
            owner,
            body.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONINFORMATION,
        );
    } else if clicked == 101 {
        let result = if copy_qq(owner) {
            format!("已复制 QQ 号 {QQ}，可在 QQ 中搜索。")
        } else {
            format!("暂时无法复制，请在 QQ 中搜索 {QQ}。")
        };
        MessageBoxW(
            owner,
            wide(&result).as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONINFORMATION,
        );
    } else if clicked == 102 {
        platform::browse("mailto:abu@byabu.org?subject=Abu%20Windows");
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
unsafe fn text(w: HWND, s: &str) {
    SetWindowTextW(w, wide(s).as_ptr());
}

unsafe extern "system" fn proc(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CLOSE => {
            PostMessageW(w, ACTION, EXIT, 0);
            0
        }
        WM_COMMAND if wp >> 16 == 0 && !((lp as HWND).is_null()) => {
            PostMessageW(w, ACTION, wp & 0xffff, 0);
            0
        }
        WM_CTLCOLORSTATIC => {
            let dc = wp as HDC;
            SetBkColor(dc, 0xffffff);
            SetTextColor(
                dc,
                if GetDlgCtrlID(lp as HWND) == 10 {
                    0x2155a4
                } else {
                    0x24201e
                },
            );
            GetStockObject(WHITE_BRUSH) as isize
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(w, msg, wp, lp),
    }
}

pub fn run() {
    // SAFETY: handles are owned by the main thread until its message loop exits.
    unsafe {
        if !show() {
            platform::gui_error()
        }
    }
}
unsafe fn show() -> bool {
    let instance = GetModuleHandleW(null());
    let name = wide("AbuInstaller");
    let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
    let ic = INITCOMMONCONTROLSEX {
        dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_PROGRESS_CLASS | ICC_STANDARD_CLASSES,
    };
    InitCommonControlsEx(&ic);
    let logo = LoadIconW(instance, 1usize as *const u16);
    let wc = WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: instance,
        hIcon: logo,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hbrBackground: GetStockObject(WHITE_BRUSH) as HBRUSH,
        lpszClassName: name.as_ptr(),
        ..Default::default()
    };
    if RegisterClassW(&wc) == 0 {
        return false;
    }
    let mut desk = RECT::default();
    if SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut desk as *mut RECT).cast(), 0) == 0 {
        return false;
    }
    let screen_h = desk.bottom - desk.top;
    let screen_w = desk.right - desk.left;
    let scale = (GetDpiForSystem() as f64 / 96.)
        .min((screen_h - 72) as f64 / 582.)
        .min((screen_w - 30) as f64 / 488.);
    let px = |x: i32| (x as f64 * scale).round() as i32;
    let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
    let mut bounds = RECT {
        left: 0,
        top: 0,
        right: px(488),
        bottom: px(582),
    };
    AdjustWindowRect(&mut bounds, style, 0);
    let width = bounds.right - bounds.left;
    let height = bounds.bottom - bounds.top;
    let w = CreateWindowExW(
        0,
        name.as_ptr(),
        wide("阿布 AI 助手").as_ptr(),
        style,
        desk.left + (screen_w - width) / 2,
        desk.top + (screen_h - height) / 2,
        width,
        height,
        null_mut(),
        null_mut(),
        instance,
        null(),
    );
    if w.is_null() {
        return false;
    }
    let font = |n, weight| {
        CreateFontW(
            -px(n),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            wide("Microsoft YaHei UI").as_ptr(),
        )
    };
    let (regular, bold, heading, small) =
        (font(14, 400), font(15, 600), font(25, 700), font(12, 400));
    let child = |class: &str, id: usize, label: &str, flags: u32, x, y, dx, dy, face: HFONT| {
        let c = CreateWindowExW(
            0,
            wide(class).as_ptr(),
            wide(label).as_ptr(),
            WS_CHILD | WS_VISIBLE | flags,
            px(x),
            px(y),
            px(dx),
            px(dy),
            w,
            id as HMENU,
            instance,
            null(),
        );
        SendMessageW(c, WM_SETFONT, face as usize, 1);
        c
    };
    let button = |id, label, x, y, dx, dy| {
        child(
            "BUTTON",
            id,
            label,
            WS_TABSTOP
                | if id == PRIMARY {
                    BS_DEFPUSHBUTTON as u32
                } else {
                    0
                },
            x,
            y,
            dx,
            dy,
            if id == PRIMARY { bold } else { regular },
        )
    };
    let brand = child("STATIC", 1, "", 3, 26, 19, 33, 33, regular);
    SendMessageW(brand, STM_SETICON, logo as usize, 0);
    child(
        "STATIC",
        2,
        &format!("阿布 AI 助手    v{}", release::VERSION),
        0,
        68,
        24,
        250,
        26,
        bold,
    );
    let update = button(UPDATE, "助手有新版", 332, 18, 130, 32);
    ShowWindow(update, SW_HIDE);
    let title = child("STATIC", 3, "正在检查电脑", 0, 26, 68, 436, 40, heading);
    let sub = child(
        "STATIC",
        4,
        "ChatGPT 桌面版  ·  包含 Codex",
        0,
        27,
        111,
        436,
        25,
        regular,
    );
    let phase = child("STATIC", 5, "准备中", 0, 27, 149, 436, 26, regular);
    let bar = child("msctls_progress32", 6, "", 0, 27, 180, 434, 9, regular);
    let hint = child("STATIC", 7, "", 0, 27, 204, 434, 49, regular);
    let primary = button(PRIMARY, "正在检查…", 26, 259, 436, 47);
    let check = button(CHECK, "重新检查", 26, 316, 136, 34);
    let official = button(OFFICIAL, "微软商店", 176, 316, 136, 34);
    let help = button(HELP, "使用帮助", 326, 316, 136, 34);
    child("STATIC", 8, "安装日志", 0, 26, 373, 170, 26, bold);
    button(CONTACT, "联系阿布", 228, 366, 112, 31);
    let copy = button(COPY, "复制日志", 350, 366, 112, 31);
    let log = child(
        "EDIT",
        9,
        "",
        WS_TABSTOP | WS_VSCROLL | WS_BORDER | (ES_READONLY | ES_MULTILINE | ES_AUTOVSCROLL) as u32,
        26,
        405,
        436,
        102,
        small,
    );
    let channel = child("STATIC", 10, "", 0, 26, 516, 436, 21, small);
    let credit = child(
        "BUTTON",
        CREDIT,
        "安装包镜像由免费开源公益项目 codex-app-mirror\n(https://codexapp.agentsmirror.com) 提供",
        WS_TABSTOP | (BS_FLAT | BS_MULTILINE) as u32,
        26,
        536,
        436,
        38,
        small,
    );
    if [
        primary, check, official, copy, help, log, title, bar, hint, credit,
    ]
    .iter()
    .any(|c| c.is_null())
    {
        DestroyWindow(w);
        return false;
    }
    let (tx, rx) = mpsc::channel::<String>();
    let (events, pending) = mpsc::channel::<Value>();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let handle = w as usize;
    thread::spawn(move || {
        assistant::worker(rx, flag, move |v| {
            if events.send(v).is_ok() {
                PostMessageW(handle as HWND, STATUS, 0, 0);
            }
        })
    });
    let mut lines = std::collections::VecDeque::<String>::new();
    let mut state = String::new();
    let mut action = "";
    let mut closing = false;
    let mut current = String::new();
    let mut newest = String::new();
    let mut system = "Windows".to_owned();
    EnableWindow(primary, 0);
    EnableWindow(check, 0);
    ShowWindow(w, SW_SHOW);
    let _ = tx.send("check".into());
    let mut msg = MSG::default();
    'ui: while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        if msg.hwnd == w && msg.message == STATUS {
            for m in pending.try_iter() {
                if m["state"] == "quit" {
                    break 'ui;
                }
                if closing {
                    continue;
                }
                if m["newHelper"] == true {
                    ShowWindow(update, SW_SHOW);
                    continue;
                }
                if let Some(s) = m["channel"].as_str() {
                    text(channel, s);
                }
                if let Some(s) = m["system"].as_str() {
                    system = s.into()
                }
                if let Some(s) = m.get("installed") {
                    current = s.as_str().unwrap_or_default().into()
                }
                if let Some(s) = m["latest"].as_str() {
                    newest = s.into()
                }
                let mut entry = m["log"].as_str().map(String::from);
                if let Some(t) = m["state"].as_str() {
                    let changed = t != state;
                    if changed {
                        state = t.into()
                    }
                    let note = m["note"].as_str().unwrap_or_default();
                    let percent = m["percent"].as_i64().unwrap_or(match t {
                        "done" => 100,
                        "health" => 97,
                        "installing" => 94,
                        "verifying" => 90,
                        _ => 0,
                    });
                    let (head, label, next, step) = match t {
                        "busy" => (
                            "正在检查电脑",
                            "正在检查…",
                            "",
                            "正在识别系统和已安装的应用",
                        ),
                        "ready" if current.is_empty() => (
                            "安装 ChatGPT 和 Codex",
                            "一键安装",
                            "install",
                            "安装前检查完成",
                        ),
                        "ready" => ("发现新版本", "确认更新", "install", "安装前检查完成"),
                        "downloading" => ("正在下载", "暂停下载", "pause", "正在下载桌面应用"),
                        "paused" => ("下载已暂停", "继续下载", "install", "下载已暂停"),
                        "verifying" => ("校验安装包", "正在校验…", "", "检查文件完整性和签名"),
                        "installing" => ("正在安装", "正在安装…", "", "系统正在安装，请勿关闭"),
                        "health" => ("正在确认应用状态", "请稍候…", "", "检查系统注册和启动状态"),
                        "done" => (
                            "已安装 ChatGPT",
                            "打开 ChatGPT",
                            "open",
                            "可在 ChatGPT 侧边栏进入 Codex",
                        ),
                        "error" if m["retry"] == true => {
                            ("安装未完成", "一键重试", "retry", "请查看下方提示")
                        }
                        "error" if !current.is_empty() => {
                            ("暂时无法继续", "打开已有应用", "open", "请查看下方提示")
                        }
                        "error" => ("暂时无法继续", "重新检查", "check", "请查看下方提示"),
                        _ => continue,
                    };
                    if changed || t != "downloading" {
                        action = next;
                        text(title, head);
                        let target = if newest.is_empty() {
                            "ChatGPT 桌面版 · 包含 Codex"
                        } else {
                            &newest
                        };
                        text(sub, &format!("{system}   /   {target}"));
                        text(hint, note);
                        text(primary, label);
                        EnableWindow(primary, (!next.is_empty()) as i32);
                        EnableWindow(
                            check,
                            (!next.is_empty() && next != "pause" && next != "install"
                                || t == "ready") as i32,
                        );
                        EnableWindow(official, (!next.is_empty() && next != "pause") as i32);
                        text(phase, step);
                        if entry.is_none() {
                            entry = Some(format!("{step}  {note}"))
                        }
                    }
                    if t == "downloading" {
                        text(
                            phase,
                            &format!("{}     {percent}%", m["phase"].as_str().unwrap_or_default()),
                        );
                    }
                    if t != "paused" {
                        SendMessageW(
                            bar,
                            PBM_SETPOS,
                            if t == "downloading" {
                                percent * 88 / 100
                            } else {
                                percent
                            } as usize,
                            0,
                        );
                    }
                }
                if let Some(line) = entry {
                    if m["state"] == "busy" {
                        lines.clear();
                        lines.push_back(format!("阿布助手 {} · {system}", release::VERSION));
                    }
                    if lines.len() > 40 {
                        lines.pop_front();
                    }
                    lines.push_back(line);
                    text(log, &lines.iter().cloned().collect::<Vec<_>>().join("\r\n"));
                    SendMessageW(log, EM_SETSEL, usize::MAX, -1);
                    SendMessageW(log, EM_LINESCROLL, 0, 50);
                    text(copy, "复制日志");
                }
            }
            continue;
        }
        if msg.hwnd == w && msg.message == ACTION {
            if closing {
                continue;
            }
            match msg.wParam {
                EXIT => {
                    closing = true;
                    stop.store(true, Ordering::Release);
                    EnableWindow(primary, 0);
                    text(title, "完成当前步骤后关闭…");
                    if tx.send("quit".into()).is_err() {
                        break;
                    }
                }
                PRIMARY | CHECK => {
                    let next = if msg.wParam == CHECK { "check" } else { action };
                    if next == "pause" {
                        stop.store(true, Ordering::Release);
                        continue;
                    }
                    if next.is_empty() {
                        continue;
                    }
                    stop.store(false, Ordering::Release);
                    action = "";
                    EnableWindow(primary, 0);
                    EnableWindow(check, 0);
                    text(primary, "处理中…");
                    if tx.send(next.into()).is_err() {
                        break;
                    }
                }
                OFFICIAL => platform::browse(platform::OFFICIAL),
                HELP => platform::browse("https://learn.chatgpt.com/docs/app"),
                CONTACT => contact(w),
                CREDIT => platform::browse("https://codexapp.agentsmirror.com/"),
                UPDATE => {
                    if let Some(r) = release::repo() {
                        platform::browse(&format!("https://github.com/{r}/releases/latest"))
                    }
                }
                COPY => {
                    SendMessageW(log, EM_SETSEL, 0, -1);
                    SendMessageW(log, WM_COPY, 0, 0);
                    SendMessageW(log, EM_SETSEL, usize::MAX, -1);
                    text(copy, "已复制");
                }
                _ => {}
            }
            continue;
        }
        if IsDialogMessageW(w, &msg) == 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    DestroyWindow(w);
    for f in [regular, bold, heading, small] {
        DeleteObject(f as HGDIOBJ);
    }
    true
}
