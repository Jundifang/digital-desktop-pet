use std::ffi::c_void;
use std::mem;
use std::ptr;
use std::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::Instant;

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::System::Threading::Sleep;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, keybd_event, SendInput, INPUT, INPUT_KEYBOARD, KEYEVENTF_KEYUP, VK_CONTROL,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, PostThreadMessageW, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, MSG, MSLLHOOKSTRUCT, WH_MOUSE_LL,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_QUIT,
};

/// 钩子句柄
static HOOK_HANDLE: AtomicUsize = AtomicUsize::new(0);
/// 应用句柄（使用 Arc 管理）
static APP_HANDLE: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
/// 钩子线程 ID
static HOOK_THREAD_ID: AtomicUsize = AtomicUsize::new(0);
/// 鼠标按下位置（高 16 位: X, 低 16 位: Y）
static MOUSE_DOWN_POS: AtomicUsize = AtomicUsize::new(0);
/// 是否正在选择（用于防止重复触发）
static IS_PROCESSING: AtomicUsize = AtomicUsize::new(0);
/// 剪贴板操作锁
static CLIPBOARD_LOCK: Mutex<()> = Mutex::new(());
/// 上次点击时间（用于双击检测）
static LAST_CLICK_TIME: Mutex<Option<Instant>> = Mutex::new(None);
/// 上次点击位置（用于双击检测）
static LAST_CLICK_POS: AtomicUsize = AtomicUsize::new(0);
/// 工具栏是否正在显示
static TOOLBAR_VISIBLE: AtomicUsize = AtomicUsize::new(0);

/// 拖动选择的最小移动距离（像素）
const MIN_DRAG_DISTANCE: i32 = 5;
/// 双击最大间隔时间（毫秒）
const DOUBLE_CLICK_INTERVAL_MS: u64 = 500;
/// 双击最大位置偏移（像素）
const DOUBLE_CLICK_MAX_DISTANCE: i32 = 10;

/// 选中文本事件数据
#[derive(Clone, Serialize)]
pub struct SelectionEvent {
    pub text: String,
    pub x: i32,
    pub y: i32,
}

/**
 * 判断是否为拖动选择操作
 * 只有鼠标移动距离超过阈值才认为是选择操作
 */
fn is_drag_selection(down_x: i32, down_y: i32, up_x: i32, up_y: i32) -> bool {
    let dx = (up_x - down_x).abs();
    let dy = (up_y - down_y).abs();
    dx > MIN_DRAG_DISTANCE || dy > MIN_DRAG_DISTANCE
}

/**
 * 判断是否为双击选择
 * 两次快速点击在同一位置附近
 */
fn is_double_click(x: i32, y: i32) -> bool {
    if let Ok(mut last_time) = LAST_CLICK_TIME.lock() {
        if let Some(time) = *last_time {
            let elapsed = time.elapsed().as_millis() as u64;
            if elapsed < DOUBLE_CLICK_INTERVAL_MS {
                // 检查位置是否接近
                let last_pos = LAST_CLICK_POS.load(Ordering::SeqCst);
                let (last_x, last_y) = unpack_position(last_pos);
                let dx = (x - last_x).abs();
                let dy = (y - last_y).abs();
                if dx < DOUBLE_CLICK_MAX_DISTANCE && dy < DOUBLE_CLICK_MAX_DISTANCE {
                    // 更新点击时间并返回 true
                    *last_time = Some(Instant::now());
                    return true;
                }
            }
        }
        // 更新点击时间和位置
        *last_time = Some(Instant::now());
        LAST_CLICK_POS.store(pack_position(x, y), Ordering::SeqCst);
    }
    false
}

/**
 * 将坐标打包为单个 usize
 * 高 16 位存储 X，低 16 位存储 Y
 */
fn pack_position(x: i32, y: i32) -> usize {
    // 使用无符号转换，避免负数问题
    let x_unsigned = (x as u16) as usize;
    let y_unsigned = (y as u16) as usize;
    (x_unsigned << 16) | y_unsigned
}

/**
 * 从 usize 解包坐标
 */
fn unpack_position(pos: usize) -> (i32, i32) {
    let x = ((pos >> 16) as u16) as i32;
    let y = (pos & 0xFFFF) as u16 as i32;
    (x, y)
}

/**
 * 鼠标钩子回调函数
 * 监听鼠标按下和释放事件，判断是否为拖动选择或双击选择
 */
unsafe extern "system" fn mouse_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let msg = wparam as u32;
        let ms_struct = &*(lparam as *const MSLLHOOKSTRUCT);

        match msg {
            WM_LBUTTONDOWN => {
                // 记录鼠标按下位置
                let pos = pack_position(ms_struct.pt.x, ms_struct.pt.y);
                MOUSE_DOWN_POS.store(pos, Ordering::SeqCst);

                // 如果工具栏正在显示，发送隐藏事件
                if TOOLBAR_VISIBLE.load(Ordering::SeqCst) == 1 {
                    let app_ptr = APP_HANDLE.load(Ordering::SeqCst);
                    if !app_ptr.is_null() {
                        let app_handle = app_ptr as *const tauri::AppHandle;
                        let app_handle = &*app_handle;
                        if let Err(e) = app_handle.emit("selection-cancel", ()) {
                            log::error!("发送取消选择事件失败: {}", e);
                        }
                    }
                }
            }
            WM_LBUTTONUP => {
                // 检查是否正在处理中（防止重复触发）
                if IS_PROCESSING.compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst).is_err() {
                    return CallNextHookEx(0, code, wparam, lparam);
                }

                // 获取鼠标按下位置
                let down_pos = MOUSE_DOWN_POS.load(Ordering::SeqCst);
                let (down_x, down_y) = unpack_position(down_pos);

                let up_x = ms_struct.pt.x;
                let up_y = ms_struct.pt.y;

                // 判断是否为拖动选择或双击选择
                let is_drag = is_drag_selection(down_x, down_y, up_x, up_y);
                let is_dclick = is_double_click(up_x, up_y);

                if !is_drag && !is_dclick {
                    // 不是拖动选择也不是双击选择，跳过处理
                    IS_PROCESSING.store(0, Ordering::SeqCst);
                    return CallNextHookEx(0, code, wparam, lparam);
                }

                let app_ptr = APP_HANDLE.load(Ordering::SeqCst);
                if !app_ptr.is_null() {
                    let app_handle = app_ptr as *const tauri::AppHandle;
                    let app_handle = &*app_handle;

                    // 在新线程中处理，避免阻塞钩子
                    thread::spawn(move || {
                        // 延迟等待选择操作完成
                        Sleep(80);

                        // 获取选中文本
                        if let Some(text) = get_selected_text() {
                            if !text.trim().is_empty() {
                                let event = SelectionEvent {
                                    text: text.trim().to_string(),
                                    x: up_x,
                                    y: up_y,
                                };
                                if let Err(e) = app_handle.emit("selection-text-captured", &event) {
                                    log::error!("发送选中文本事件失败: {}", e);
                                } else {
                                    // 标记工具栏已显示
                                    TOOLBAR_VISIBLE.store(1, Ordering::SeqCst);
                                }
                            }
                        }

                        // 重置处理状态
                        IS_PROCESSING.store(0, Ordering::SeqCst);
                    });
                } else {
                    IS_PROCESSING.store(0, Ordering::SeqCst);
                }
            }
            _ => {}
        }
    }

    CallNextHookEx(0, code, wparam, lparam)
}

/**
 * 获取当前选中的文本
 * 使用剪贴板锁保护，避免竞态条件
 */
fn get_selected_text() -> Option<String> {
    // 获取剪贴板锁
    let _guard = CLIPBOARD_LOCK.lock().ok()?;

    unsafe {
        // 保存原剪贴板内容
        let original_clipboard = save_clipboard_content();

        // 关闭可能打开的剪贴板
        if !close_clipboard_with_retry() {
            log::warn!("无法关闭剪贴板，跳过本次获取");
            return None;
        }

        // 清空剪贴板
        if OpenClipboard(0) == 0 {
            log::warn!("无法打开剪贴板");
            return None;
        }
        EmptyClipboard();
        CloseClipboard();

        // 模拟 Ctrl+C
        simulate_ctrl_c();

        // 轮询检查剪贴板内容变化
        let text = {
            let mut result = None;
            for _ in 0..10 {
                Sleep(5);
                if let Some(t) = read_clipboard_text() {
                    if !t.is_empty() {
                        result = Some(t);
                        break;
                    }
                }
            }
            result
        };

        // 恢复原剪贴板内容
        if let Some(original) = original_clipboard {
            let _ = restore_clipboard_content(&original);
        }

        text
    }
}

/**
 * 保存当前剪贴板内容
 * 按 UTF-16 宽字符格式保存，避免编码转换导致的数据损坏
 */
unsafe fn save_clipboard_content() -> Option<Vec<u16>> {
    if OpenClipboard(0) == 0 {
        return None;
    }

    let handle = GetClipboardData(13); // CF_UNICODETEXT
    if handle == 0 {
        CloseClipboard();
        return None;
    }

    let ptr = GlobalLock(handle as *mut c_void);
    if ptr.is_null() {
        CloseClipboard();
        return None;
    }

    let mut len = 0;
    let mut current = ptr as *const u16;
    while *current != 0 {
        len += 1;
        current = current.add(1);
    }

    let mut data = vec![0u16; len];
    ptr::copy_nonoverlapping(ptr as *const u16, data.as_mut_ptr(), len);

    GlobalUnlock(handle as *mut c_void);
    CloseClipboard();

    Some(data)
}

/**
 * 恢复剪贴板内容
 * 直接使用 UTF-16 数据恢复，避免编码转换
 */
unsafe fn restore_clipboard_content(data: &[u16]) -> Option<()> {
    if OpenClipboard(0) == 0 {
        return None;
    }
    EmptyClipboard();

    let wide_data_with_null: Vec<u16> = data
        .iter()
        .chain(std::iter::once(&0u16))
        .copied()
        .collect();

    let handle = GlobalAlloc(GMEM_MOVEABLE, wide_data_with_null.len() * 2);
    if handle.is_null() {
        CloseClipboard();
        return None;
    }

    let ptr = GlobalLock(handle as *mut c_void);
    if ptr.is_null() {
        CloseClipboard();
        return None;
    }

    ptr::copy_nonoverlapping(
        wide_data_with_null.as_ptr(),
        ptr as *mut u16,
        wide_data_with_null.len(),
    );
    GlobalUnlock(handle as *mut c_void);

    SetClipboardData(13, handle as isize);
    CloseClipboard();

    Some(())
}

/**
 * 尝试关闭剪贴板（带重试）
 */
unsafe fn close_clipboard_with_retry() -> bool {
    for _ in 0..5 {
        if OpenClipboard(0) != 0 {
            CloseClipboard();
            return true;
        }
        Sleep(10);
    }
    false
}

/**
 * 检查指定虚拟键是否被按下
 */
unsafe fn is_key_pressed(vk: u16) -> bool {
    GetAsyncKeyState(vk as i32) < 0
}

/**
 * 使用 SendInput API 安全地模拟 Ctrl+C
 * 解决与用户真实按键的竞态条件问题
 */
unsafe fn simulate_ctrl_c() {
    const VK_C: u16 = 0x43;
    const MAX_WAIT_MS: u32 = 200;

    // 步骤1：等待用户释放 Ctrl 键（如果正在按下）
    // 这是解决竞态条件的关键
    let start = std::time::Instant::now();
    while is_key_pressed(VK_CONTROL) {
        if start.elapsed().as_millis() > MAX_WAIT_MS as u128 {
            log::warn!("等待 Ctrl 键释放超时，强制继续");
            break;
        }
        Sleep(10);
    }

    // 步骤2：确保 Ctrl 键状态干净（防止残留状态）
    keybd_event(VK_CONTROL as u8, 0, KEYEVENTF_KEYUP, 0);
    Sleep(10);

    // 步骤3：模拟 Ctrl+C
    let mut inputs: [INPUT; 4] = mem::zeroed();

    // Ctrl 按下
    inputs[0].r#type = INPUT_KEYBOARD;
    inputs[0].Anonymous.ki.wVk = VK_CONTROL;
    inputs[0].Anonymous.ki.dwFlags = 0;

    // C 按下
    inputs[1].r#type = INPUT_KEYBOARD;
    inputs[1].Anonymous.ki.wVk = VK_C;
    inputs[1].Anonymous.ki.dwFlags = 0;

    // C 释放
    inputs[2].r#type = INPUT_KEYBOARD;
    inputs[2].Anonymous.ki.wVk = VK_C;
    inputs[2].Anonymous.ki.dwFlags = KEYEVENTF_KEYUP;

    // Ctrl 释放
    inputs[3].r#type = INPUT_KEYBOARD;
    inputs[3].Anonymous.ki.wVk = VK_CONTROL;
    inputs[3].Anonymous.ki.dwFlags = KEYEVENTF_KEYUP;

    // 发送所有按键事件
    SendInput(4, inputs.as_ptr(), mem::size_of::<INPUT>() as i32);

    // 步骤4：等待系统处理
    Sleep(50);

    // 步骤5：双重保险，确保 Ctrl 键已释放
    keybd_event(VK_CONTROL as u8, 0, KEYEVENTF_KEYUP, 0);
}

/**
 * 读取剪贴板文本内容
 */
unsafe fn read_clipboard_text() -> Option<String> {
    if OpenClipboard(0) == 0 {
        return None;
    }

    let handle = GetClipboardData(13); // CF_UNICODETEXT
    if handle == 0 {
        CloseClipboard();
        return None;
    }

    let ptr = GlobalLock(handle as *mut c_void);
    if ptr.is_null() {
        CloseClipboard();
        return None;
    }

    let mut len = 0;
    let mut current = ptr as *const u16;
    while *current != 0 {
        len += 1;
        current = current.add(1);
    }

    let slice = std::slice::from_raw_parts(ptr as *const u16, len);
    let text = String::from_utf16_lossy(slice);

    GlobalUnlock(handle as *mut c_void);
    CloseClipboard();

    Some(text)
}

/**
 * 启动鼠标选择钩子
 * @param app_handle Tauri 应用句柄
 */
pub fn start_selection_hook(app_handle: AppHandle) -> Result<(), String> {
    let current_hook = HOOK_HANDLE.load(Ordering::SeqCst);
    if current_hook != 0 {
        return Err("钩子已在运行中".to_string());
    }

    // 重置状态
    MOUSE_DOWN_POS.store(0, Ordering::SeqCst);
    IS_PROCESSING.store(0, Ordering::SeqCst);
    LAST_CLICK_POS.store(0, Ordering::SeqCst);
    if let Ok(mut last_time) = LAST_CLICK_TIME.lock() {
        *last_time = None;
    }

    // 使用 Arc 管理应用句柄
    let app_arc = std::sync::Arc::new(app_handle);
    let app_ptr = std::sync::Arc::into_raw(app_arc) as *mut c_void;
    APP_HANDLE.store(app_ptr, Ordering::SeqCst);

    thread::spawn(move || {
        unsafe {
            let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), 0, 0);

            if hook == 0 {
                log::error!("安装鼠标钩子失败");
                APP_HANDLE.store(ptr::null_mut(), Ordering::SeqCst);
                return;
            }

            HOOK_HANDLE.store(hook as usize, Ordering::SeqCst);
            HOOK_THREAD_ID.store(
                windows_sys::Win32::System::Threading::GetCurrentThreadId() as usize,
                Ordering::SeqCst,
            );

            log::info!("鼠标钩子已安装（支持拖动选择和双击选择）");

            let mut msg: MSG = mem::zeroed();
            while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            log::info!("钩子消息循环已退出");
        }
    });

    Ok(())
}

/**
 * 停止鼠标选择钩子
 */
pub fn stop_selection_hook() -> Result<(), String> {
    let current_hook = HOOK_HANDLE.load(Ordering::SeqCst);
    if current_hook == 0 {
        return Err("钩子未在运行中".to_string());
    }

    unsafe {
        let result = UnhookWindowsHookEx(current_hook as isize);
        if result == 0 {
            return Err("卸载钩子失败".to_string());
        }

        HOOK_HANDLE.store(0, Ordering::SeqCst);

        // 正确释放 Arc
        let app_ptr = APP_HANDLE.load(Ordering::SeqCst);
        if !app_ptr.is_null() {
            // 从原始指针重建 Arc 并让它自动释放
            let _ = std::sync::Arc::from_raw(app_ptr as *const AppHandle);
            APP_HANDLE.store(ptr::null_mut(), Ordering::SeqCst);
        }

        // 通知钩子线程退出
        let thread_id = HOOK_THREAD_ID.load(Ordering::SeqCst);
        if thread_id != 0 {
            PostThreadMessageW(thread_id as u32, WM_QUIT, 0, 0);
            HOOK_THREAD_ID.store(0, Ordering::SeqCst);
        }

        // 重置状态
        MOUSE_DOWN_POS.store(0, Ordering::SeqCst);
        IS_PROCESSING.store(0, Ordering::SeqCst);
        LAST_CLICK_POS.store(0, Ordering::SeqCst);

        log::info!("鼠标钩子已卸载");
    }

    Ok(())
}

/**
 * 检查钩子是否正在运行
 */
pub fn is_hook_running() -> bool {
    HOOK_HANDLE.load(Ordering::SeqCst) != 0
}

/**
 * 清除工具栏可见状态
 * 当工具栏被隐藏时调用
 */
pub fn clear_toolbar_visible() {
    TOOLBAR_VISIBLE.store(0, Ordering::SeqCst);
}
