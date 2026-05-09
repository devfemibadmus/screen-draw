use std::{sync::mpsc::Sender, thread};

#[derive(Clone, Copy)]
pub enum HotkeyEvent {
    TogglePassThrough,
}

#[cfg(target_os = "windows")]
pub fn start_hotkey_listener(sender: Sender<HotkeyEvent>) {
    use windows_sys::Win32::UI::{
        Input::KeyboardAndMouse::{MOD_CONTROL, MOD_SHIFT, RegisterHotKey, VK_D, VK_F8},
        WindowsAndMessaging::{DispatchMessageW, GetMessageW, MSG, TranslateMessage, WM_HOTKEY},
    };

    const TOGGLE_PASS_THROUGH_ID: i32 = 1;
    const TOGGLE_PASS_THROUGH_F8_ID: i32 = 2;

    thread::spawn(move || unsafe {
        let registered_ctrl_shift_d = RegisterHotKey(
            std::ptr::null_mut(),
            TOGGLE_PASS_THROUGH_ID,
            MOD_CONTROL | MOD_SHIFT,
            VK_D as u32,
        ) != 0;
        let registered_f8 = RegisterHotKey(
            std::ptr::null_mut(),
            TOGGLE_PASS_THROUGH_F8_ID,
            0,
            VK_F8 as u32,
        ) != 0;

        if !registered_ctrl_shift_d && !registered_f8 {
            return;
        }

        let mut message = MSG::default();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            if message.message == WM_HOTKEY
                && (message.wParam == TOGGLE_PASS_THROUGH_ID as usize
                    || message.wParam == TOGGLE_PASS_THROUGH_F8_ID as usize)
            {
                let _ = sender.send(HotkeyEvent::TogglePassThrough);
            }

            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    });
}

#[cfg(not(target_os = "windows"))]
pub fn start_hotkey_listener(_sender: Sender<HotkeyEvent>) {}
