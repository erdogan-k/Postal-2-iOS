use std::collections::HashSet;
use p2input::{Action, Key};
use p2input::bevy_map::InputEvent;

unsafe extern "C" {
    fn p2_ios_input_state(keys: *mut u8, key_count: i32, axes: *mut f32, buttons: *mut u32) -> i32;
}

#[derive(Default)]
pub(crate) struct HardwareInput {
    held: HashSet<Key>,
}

// USB HID keyboard usages, as supplied by GameController.
fn keyboard_key(code: usize) -> Option<Key> {
    Some(match code {
        4..=29 => Key(b'A' + (code - 4) as u8),
        30..=38 => Key(b'1' + (code - 30) as u8),
        39 => Key(b'0'),
        40 | 88 => Key::ENTER,
        41 => Key::ESCAPE,
        42 => Key::BACKSPACE,
        43 => Key::TAB,
        44 => Key::SPACE,
        45 => Key::MINUS,
        46 => Key::EQUALS,
        47 => Key::LEFT_BRACKET,
        48 => Key::RIGHT_BRACKET,
        49 => Key::BACKSLASH,
        51 => Key::SEMICOLON,
        52 => Key::SINGLE_QUOTE,
        53 => Key::TILDE,
        54 => Key::COMMA,
        55 => Key::PERIOD,
        56 => Key::SLASH,
        57 => Key::CAPS_LOCK,
        58..=69 => Key(0x70 + (code - 58) as u8),
        73 => Key::INSERT,
        74 => Key::HOME,
        75 => Key::PAGE_UP,
        76 => Key::DELETE,
        77 => Key::END,
        78 => Key::PAGE_DOWN,
        79 => Key::RIGHT,
        80 => Key::LEFT,
        81 => Key::DOWN,
        82 => Key::UP,
        224 | 228 => Key::CTRL,
        225 | 229 => Key::SHIFT,
        226 | 230 => Key::ALT,
        _ => return None,
    })
}

impl HardwareInput {
    pub(crate) fn frame(
        &mut self,
        dt: f32,
        menu: bool,
        focused: bool,
        resolve: &dyn Fn(&str) -> Option<Key>,
    ) -> (bool, Vec<InputEvent>, Vec<char>) {
        let mut keyboard = [0u8; 232];
        let mut axes = [0.0f32; 4];
        let mut buttons = 0u32;
        let flags = unsafe {
            p2_ios_input_state(keyboard.as_mut_ptr(), keyboard.len() as i32, axes.as_mut_ptr(), &mut buttons)
        };
        let mut next = HashSet::new();
        let mut keyboard_keys = HashSet::new();
        if focused {
            for (code, down) in keyboard.iter().enumerate() {
                if *down != 0 {
                    if let Some(key) = keyboard_key(code) {
                        next.insert(key);
                        keyboard_keys.insert(key);
                    }
                }
            }
            if flags & 2 != 0 {
                let command = |name: &str| resolve(name);
                let button_keys = [
                    if menu { Some(Key::ENTER) } else { command("Jump") },
                    if menu { Some(Key::ESCAPE) } else { command("Duck") },
                    if menu { Some(Key::ENTER) } else { command("Use") },
                    Key::joy(4), Key::joy(5), Key::joy(6), Key::joy(7), Some(Key::ESCAPE),
                    Key::joy(9), Key::joy(10), Some(Key::UP), Some(Key::DOWN),
                    Some(Key::LEFT), Some(Key::RIGHT), Key::joy(15), Key::joy(16),
                ];
                for (i, key) in button_keys.into_iter().enumerate() {
                    if buttons & (1 << i) != 0 {
                        if let Some(key) = key { next.insert(key); }
                    }
                }
                let directions = if menu {
                    [(axes[1] > 0.55, Some(Key::UP)), (axes[1] < -0.55, Some(Key::DOWN)),
                     (axes[0] < -0.55, Some(Key::LEFT)), (axes[0] > 0.55, Some(Key::RIGHT))]
                } else {
                    [(axes[1] > 0.22, command("MoveForward")), (axes[1] < -0.22, command("MoveBack")),
                     (axes[0] < -0.22, command("StrafeLeft")), (axes[0] > 0.22, command("StrafeRight"))]
                };
                for (down, key) in directions {
                    if down { if let Some(key) = key { next.insert(key); } }
                }
            }
        }
        let mut events = Vec::new();
        let mut typed = Vec::new();
        let shift = next.contains(&Key::SHIFT);
        for key in self.held.difference(&next) {
            events.push(InputEvent { key: *key, action: Action::Release, delta: 0.0 });
        }
        for key in next.difference(&self.held) {
            events.push(InputEvent { key: *key, action: Action::Press, delta: 0.0 });
            if !keyboard_keys.contains(key) { continue; }
            let c = match key.0 {
                b'A'..=b'Z' => Some(if shift { key.0 as char } else { (key.0 as char).to_ascii_lowercase() }),
                b'0'..=b'9' => Some(key.0 as char),
                0x20 => Some(' '),
                0xBA => Some(';'), 0xBB => Some('='), 0xBC => Some(','),
                0xBD => Some('-'), 0xBE => Some('.'), 0xBF => Some('/'),
                0xC0 => Some('`'), 0xDB => Some('['), 0xDC => Some('\\'),
                0xDD => Some(']'), 0xDE => Some('\''),
                _ => None,
            };
            if let Some(c) = c { typed.push(c); }
        }
        self.held = next;
        if focused && flags & 2 != 0 && !menu {
            for (value, key) in [(axes[2], Key::MOUSE_X), (axes[3], Key::MOUSE_Y)] {
                let dead = 0.18;
                let amount = value.abs();
                if amount > dead {
                    let delta = value.signum() * (amount - dead) / (1.0 - dead) * dt * 900.0;
                    events.push(InputEvent { key, action: Action::Axis, delta });
                }
            }
        }
        (flags & 1 != 0, events, typed)
    }
}
