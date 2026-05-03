use eframe::egui;

pub fn copy_shortcut_pressed(input: &mut egui::InputState) -> bool {
    if input.consume_key(egui::Modifiers::CTRL, egui::Key::C)
        || input.consume_key(egui::Modifiers::COMMAND, egui::Key::C)
    {
        return true;
    }

    let pressed = input.events.iter().any(|event| match event {
        egui::Event::Copy => true,
        egui::Event::Key {
            key,
            pressed,
            modifiers,
            ..
        } => *pressed && *key == egui::Key::C && (modifiers.ctrl || modifiers.command),
        _ => false,
    });

    if pressed {
        input.events.retain(|event| {
            !matches!(event, egui::Event::Copy)
                && !matches!(
                    event,
                    egui::Event::Key {
                        key: egui::Key::C,
                        pressed: true,
                        modifiers,
                        ..
                    } if modifiers.ctrl || modifiers.command
                )
        });
    }

    pressed
}

pub fn paste_shortcut_pressed(input: &mut egui::InputState) -> bool {
    if input.consume_key(egui::Modifiers::CTRL, egui::Key::V)
        || input.consume_key(egui::Modifiers::COMMAND, egui::Key::V)
    {
        return true;
    }

    let pressed = input.events.iter().any(|event| match event {
        egui::Event::Key {
            key,
            pressed,
            modifiers,
            ..
        } => *pressed && *key == egui::Key::V && (modifiers.ctrl || modifiers.command),
        _ => false,
    });

    if pressed {
        input.events.retain(|event| {
            !matches!(
                event,
                egui::Event::Key {
                    key: egui::Key::V,
                    pressed: true,
                    modifiers,
                    ..
                } if modifiers.ctrl || modifiers.command
            )
        });
    }

    pressed
}
