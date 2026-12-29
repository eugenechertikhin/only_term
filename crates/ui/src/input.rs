use egui::{Event, ImeEvent, Key};

pub fn encode(events: &[Event], application_cursor: bool) -> Vec<u8> {
    let mut bytes = Vec::new();
    for event in events {
        match event {
            Event::Text(text) | Event::Ime(ImeEvent::Commit(text)) => bytes.extend(text.as_bytes()),
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } if !modifiers.mac_cmd => {
                if modifiers.ctrl
                    && !modifiers.alt
                    && let Some(byte) = control_byte(*key, modifiers.shift)
                {
                    bytes.push(byte);
                    continue;
                }
                let sequence = match key {
                    Key::Enter => "\r",
                    Key::Backspace => "\x7f",
                    Key::Tab if modifiers.shift => "\x1b[Z",
                    Key::Tab => "\t",
                    Key::Escape => "\x1b",
                    _ => {
                        special_key(&mut bytes, *key, *modifiers, application_cursor);
                        continue;
                    }
                };
                bytes.extend(sequence.as_bytes());
            }
            _ => {}
        }
    }
    bytes
}

fn control_byte(key: Key, shift: bool) -> Option<u8> {
    match key {
        Key::Space => Some(0),
        Key::OpenBracket => Some(0x1b),
        Key::Backslash => Some(0x1c),
        Key::CloseBracket => Some(0x1d),
        Key::Questionmark => Some(0x7f),
        // Для символов без отдельного Key egui передаёт физическую клавишу.
        Key::Num2 if shift => Some(0),     // @
        Key::Num6 if shift => Some(0x1e),  // ^
        Key::Minus if shift => Some(0x1f), // _
        Key::Slash if shift => Some(0x7f), // ?
        _ => match key.name().as_bytes() {
            [letter @ b'A'..=b'Z'] => Some(letter - b'A' + 1),
            _ => None,
        },
    }
}

fn special_key(bytes: &mut Vec<u8>, key: Key, mods: egui::Modifiers, application_cursor: bool) {
    let (parameter, suffix, ss3): (&[u8], u8, bool) = match key {
        Key::ArrowUp => (b"1", b'A', application_cursor),
        Key::ArrowDown => (b"1", b'B', application_cursor),
        Key::ArrowRight => (b"1", b'C', application_cursor),
        Key::ArrowLeft => (b"1", b'D', application_cursor),
        Key::Home => (b"1", b'H', application_cursor),
        Key::End => (b"1", b'F', application_cursor),
        Key::F1 => (b"1", b'P', true),
        Key::F2 => (b"1", b'Q', true),
        Key::F3 => (b"1", b'R', true),
        Key::F4 => (b"1", b'S', true),
        Key::Insert => (b"2", b'~', false),
        Key::Delete => (b"3", b'~', false),
        Key::PageUp => (b"5", b'~', false),
        Key::PageDown => (b"6", b'~', false),
        Key::F5 => (b"15", b'~', false),
        Key::F6 => (b"17", b'~', false),
        Key::F7 => (b"18", b'~', false),
        Key::F8 => (b"19", b'~', false),
        Key::F9 => (b"20", b'~', false),
        Key::F10 => (b"21", b'~', false),
        Key::F11 => (b"23", b'~', false),
        Key::F12 => (b"24", b'~', false),
        _ => return,
    };
    // xterm кодирует модификаторы как 1 + Shift + 2×Alt + 4×Ctrl.
    let mask = u8::from(mods.shift) + 2 * u8::from(mods.alt) + 4 * u8::from(mods.ctrl);
    if mask != 0 {
        bytes.extend_from_slice(b"\x1b[");
        bytes.extend_from_slice(parameter);
        bytes.extend([b';', b'1' + mask]);
    } else {
        bytes.extend_from_slice(if ss3 { b"\x1bO" } else { b"\x1b[" });
        if suffix == b'~' {
            bytes.extend_from_slice(parameter);
        }
    }
    bytes.push(suffix);
}

enum Action {
    Copy,
    RequestPaste,
    Paste(String),
    SelectAll,
    ClearScreen,
    Write(Vec<u8>),
}

fn actions(keys: &crate::menu::Keys, events: &[Event], application_cursor: bool) -> Vec<Action> {
    let mut result = Vec::new();
    let mut start = 0;
    for (index, event) in events.iter().enumerate() {
        let action = match event {
            Event::Copy => Action::Copy,
            Event::Paste(text) => Action::Paste(text.clone()),
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => match keys.find(*key, *modifiers) {
                Some(crate::menu::Action::Select) => Action::SelectAll,
                Some(crate::menu::Action::Clear) => Action::ClearScreen,
                Some(crate::menu::Action::Copy) => Action::Copy,
                Some(crate::menu::Action::Paste) => Action::RequestPaste,
                _ => continue,
            },
            _ => continue,
        };
        let bytes = encode(&events[start..index], application_cursor);
        if !bytes.is_empty() {
            result.push(Action::Write(bytes));
        }
        result.push(action);
        start = index + 1;
    }
    let bytes = encode(&events[start..], application_cursor);
    if !bytes.is_empty() {
        result.push(Action::Write(bytes));
    }
    result
}

pub(super) fn copy_selection(ui: &egui::Ui, session: &terminal::Session) {
    if let Some(text) = session.selected_text().filter(|text| !text.is_empty()) {
        ui.ctx().copy_text(text);
    }
}

pub fn handle(
    keys: &crate::menu::Keys,
    ui: &egui::Ui,
    session: &terminal::Session,
    application_cursor: bool,
) -> std::io::Result<bool> {
    let mut changed = false;
    for action in ui.input(|i| actions(keys, &i.events, application_cursor)) {
        match action {
            Action::Copy => copy_selection(ui, session),
            Action::RequestPaste => {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                ui.ctx().request_repaint();
            }
            Action::ClearScreen => {
                session.clear_screen();
                changed = true;
            }
            Action::SelectAll => {
                session.select_all();
                changed = true;
            }
            Action::Paste(text) => {
                session.paste(&text)?;
                changed = true;
            }
            Action::Write(bytes) => {
                session.write(&bytes)?;
                changed = true;
            }
        }
    }
    Ok(changed)
}

#[cfg(test)]
#[path = "input_tests.rs"]
mod tests;
