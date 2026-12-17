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
