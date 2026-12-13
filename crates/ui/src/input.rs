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
                if modifiers.ctrl && !modifiers.alt {
                    let name = key.name().as_bytes();
                    if let [letter @ b'A'..=b'Z'] = name {
                        bytes.push(letter - b'A' + 1);
                        continue;
                    }
                    if *key == Key::Space {
                        bytes.push(0);
                        continue;
                    }
                }
                let sequence = match key {
                    Key::Enter => "\r",
                    Key::Backspace => "\x7f",
                    Key::Tab if modifiers.shift => "\x1b[Z",
                    Key::Tab => "\t",
                    Key::Escape => "\x1b",
                    Key::Delete => "\x1b[3~",
                    Key::Insert => "\x1b[2~",
                    Key::PageUp => "\x1b[5~",
                    Key::PageDown => "\x1b[6~",
                    Key::ArrowUp => "A",
                    Key::ArrowDown => "B",
                    Key::ArrowRight => "C",
                    Key::ArrowLeft => "D",
                    Key::Home => "H",
                    Key::End => "F",
                    _ => continue,
                };
                if sequence.as_bytes()[0].is_ascii_uppercase() {
                    bytes.extend_from_slice(if application_cursor {
                        b"\x1bO"
                    } else {
                        b"\x1b["
                    });
                }
                bytes.extend(sequence.as_bytes());
            }
            _ => {}
        }
    }
    bytes
}

enum Action {
    Copy,
    RequestPaste,
    Paste(String),
    SelectAll,
    ClearScrollback,
    Write(Vec<u8>),
}

fn actions(events: &[Event], application_cursor: bool) -> Vec<Action> {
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
            } if terminal_shortcut_modifier(*modifiers) => match key {
                Key::A => Action::SelectAll,
                Key::K => Action::ClearScrollback,
                Key::C => Action::Copy,
                Key::V => Action::RequestPaste,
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

fn terminal_shortcut_modifier(m: egui::Modifiers) -> bool {
    if cfg!(target_os = "macos") {
        m.mac_cmd && !m.ctrl && !m.shift && !m.alt
    } else {
        m.ctrl && m.shift && !m.alt && !m.mac_cmd
    }
}

pub fn handle(
    ui: &egui::Ui,
    session: &terminal::Session,
    application_cursor: bool,
) -> std::io::Result<bool> {
    let mut changed = false;
    for action in ui.input(|i| actions(&i.events, application_cursor)) {
        match action {
            Action::Copy => {
                if let Some(text) = session.selected_text() {
                    ui.ctx().copy_text(text);
                }
            }
            Action::RequestPaste => {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                ui.ctx().request_repaint();
            }
            Action::ClearScrollback => {
                session.clear_scrollback();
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
mod tests {
    use super::*;
    use egui::Modifiers;

    fn press(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    #[test]
    fn terminal_shortcuts_preserve_ctrl_c_and_ctrl_k() {
        let shortcut = Modifiers {
            mac_cmd: cfg!(target_os = "macos"),
            ctrl: !cfg!(target_os = "macos"),
            shift: !cfg!(target_os = "macos"),
            command: true,
            ..Default::default()
        };
        assert!(matches!(
            actions(&[press(Key::K, shortcut), press(Key::K, Modifiers::CTRL)],false).as_slice(),
            [Action::ClearScrollback, Action::Write(bytes)] if bytes == b"\x0b"
        ));
        let events = [
            press(Key::A, shortcut),
            press(Key::C, shortcut),
            press(Key::V, shortcut),
            Event::Paste("текст".into()),
            press(Key::C, Modifiers::CTRL),
        ];
        assert!(matches!(actions(&events,false).as_slice(),
            [Action::SelectAll,Action::Copy,Action::RequestPaste,Action::Paste(s),Action::Write(bytes)]
            if s=="текст" && bytes==b"\x03"));
    }

    #[test]
    fn keyboard_bytes() {
        let events = [
            Event::Text("Привет".into()),
            press(Key::Enter, Modifiers::NONE),
            press(Key::Backspace, Modifiers::NONE),
            press(Key::Tab, Modifiers::NONE),
            press(Key::C, Modifiers::CTRL),
        ];
        assert_eq!(encode(&events, false), "Привет\r\x7f\t\x03".as_bytes());
    }

    #[test]
    fn cursor_keys_follow_terminal_mode() {
        let events = [
            press(Key::ArrowUp, Modifiers::NONE),
            press(Key::ArrowLeft, Modifiers::NONE),
        ];
        assert_eq!(encode(&events, false), b"\x1b[A\x1b[D");
        assert_eq!(encode(&events, true), b"\x1bOA\x1bOD");
    }
}
