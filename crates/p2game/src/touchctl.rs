//! Android touch controls. Taps and drags become the same events the keyboard and mouse produce,
//! so the player's own bindings decide what each control does:
//! - Buttons press the key bound to their command (`Fire`, `Jump`, `Duck`, ...).
//! - The stick presses `MoveForward` / `MoveBack` / `StrafeLeft` / `StrafeRight`.
//! - Dragging on the right half moves the camera (mouse-look axis events).
//! - While a menu is up every tap is a click at its position (dragging does nothing).
//! On desktop there are no touches, so nothing here runs.

use std::collections::HashMap;

use bevy::input::touch::Touches;
use bevy::prelude::*;
use p2input::bevy_map::InputEvent;
use p2input::{Action as KeyAction, Key};
use p2touch::{Action, Layout};

/// Stick directions, by the game's own command names.
const STICK_COMMANDS: [&str; 4] = ["MoveForward", "MoveBack", "StrafeLeft", "StrafeRight"];
/// Stick deflection (0..1) before a direction counts as pressed.
const STICK_DEADZONE: f32 = 0.3;
/// A press that stays this close (px) and this short (s) is a tap.
const TAP_SLOP_PX: f32 = 24.0;
const TAP_MAX_SECS: f32 = 0.5;

#[derive(Clone, Copy)]
enum Zone {
    MenuBack,
    Button(Action),
    Stick,
    Look,
}

struct Finger {
    zone: Zone,
    start: Vec2,
    last: Vec2,
    age: f32,
    /// Key held by a button, released when the finger lifts.
    key: Option<Key>,
    /// Stick commands currently held, with the key each one resolved to.
    held: Vec<(&'static str, Key)>,
}

/// Control picked in the layout editor.
#[derive(Clone, Copy, PartialEq)]
enum Sel {
    Stick,
    Button(Action),
}

/// Editor toolbar buttons (centre x, y as fractions of the screen; `ED_SIZE` of the short side).
const ED_SIZE: f32 = 0.11;
const ED_BAR: [(&str, f32); 5] = [("-", 0.30), ("+", 0.40), ("SIFIRLA", 0.52), ("GIZLE", 0.64), ("BITTI", 0.76)];
const ED_Y: f32 = 0.12;

struct PendingTap {
    pos: (f32, f32),
    frame: u8,
}

#[derive(Resource)]
pub(crate) struct TouchCtl {
    pub(crate) layout: Layout,
    fingers: HashMap<u64, Finger>,
    /// Queued menu tap: moves mouse first, then presses on frame 1 and releases on frame 3
    /// (UWindow ignores Press+Release on the same frame).
    pending_tap: Option<PendingTap>,
    /// Layout editor on: touches move/resize controls instead of playing.
    pub(crate) edit: bool,
    selected: Option<Sel>,
    drag: Option<(u64, Sel)>,
    /// Keys to release at the next frame (fingers dropped while the frame could not run).
    pending_release: Vec<Key>,
    /// Stick deflection this frame (-1..1 each axis), for the knob. None when not touched.
    pub(crate) knob: Option<(f32, f32)>,
    /// True while a menu owns the input: the overlay is hidden then.
    pub(crate) menu: bool,
    /// Show Back only in a submenu, never over the main menu.
    pub(crate) menu_back: bool,
    /// Segundos hasta la próxima comprobación del archivo de diseño.
    reload_in: f32,
    /// Última fecha de modificación vista del archivo de diseño.
    mtime: Option<std::time::SystemTime>,
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn layout_path() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "android")]
    {
        Some(std::path::PathBuf::from("/data/data/com.postal2.app/files/touch_layout.txt"))
    }
    #[cfg(target_os = "ios")]
    {
        std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join("Documents/touch_layout.txt"))
    }
}

impl TouchCtl {
    /// On mobile (Android/iOS) the layout lives in the app's files/Documents dir (`touch_layout.txt`);
    /// it is created with the defaults the first time. Elsewhere, or if the file is broken, the defaults are used.
    pub(crate) fn load() -> Self {
        let mut layout = Layout::default();
        #[cfg(any(target_os = "android", target_os = "ios"))]
        if let Some(path) = layout_path() {
            match std::fs::read_to_string(&path) {
                // Archivo de otra versión (diseño viejo): se reemplaza por el actual.
                Ok(text) if text.starts_with(p2touch::LAYOUT_HEADER) => match Layout::from_text(&text) {
                    Ok(l) => layout = l,
                    Err(e) => eprintln!("touch_layout.txt: {e}; uso el diseño por defecto"),
                },
                _ => {
                    let _ = std::fs::write(&path, layout.to_text());
                }
            }
        }
        TouchCtl { layout, fingers: HashMap::new(), pending_tap: None, edit: false, selected: None, drag: None, pending_release: Vec::new(), knob: None, menu: false, menu_back: false, reload_in: 0.0, mtime: None }
    }
}

impl TouchCtl {
    /// Drops every finger and queues the release of whatever they held (travel, reload, menus).
    pub(crate) fn release_all(&mut self) {
        if let Some(tap) = self.pending_tap.take() {
            if tap.frame >= 1 {
                self.pending_release.push(Key::LEFT_MOUSE);
            }
        }
        for (_, f) in self.fingers.drain() {
            if let Some(k) = f.key {
                self.pending_release.push(k);
            }
            for (_, k) in f.held {
                self.pending_release.push(k);
            }
        }
        self.knob = None;
        self.drag = None;
    }


    fn save_layout(&self) {
        #[cfg(any(target_os = "android", target_os = "ios"))]
        if let Some(path) = layout_path() {
            let _ = std::fs::write(path, self.layout.to_text());
        }
    }

    /// Vuelve a leer el diseño cuando el archivo cambia, para ver los cambios del editor sin reiniciar.
    /// Mira la fecha de modificación cada medio segundo; si el archivo no es de esta versión, lo ignora.
    fn reload_if_changed(&mut self, dt: f32) {
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            let _ = dt;
            return;
        }
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            self.reload_in -= dt;
            if self.reload_in > 0.0 {
                return;
            }
            self.reload_in = 0.5;
            let Some(path) = layout_path() else { return };
            let Ok(meta) = std::fs::metadata(&path) else { return };
            let Ok(modified) = meta.modified() else { return };
            if self.mtime == Some(modified) {
                return;
            }
            self.mtime = Some(modified);
            if let Ok(text) = std::fs::read_to_string(&path) {
                if text.starts_with(p2touch::LAYOUT_HEADER) {
                    if let Ok(layout) = Layout::from_text(&text) {
                        self.layout = layout;
                    }
                }
            }
        }
    }
}

pub(crate) struct TouchFrame {
    pub(crate) events: Vec<InputEvent>,
    /// Cursor position to use this frame (menus follow the finger).
    pub(crate) mouse: Option<(f32, f32)>,
    /// Commands to run directly (tap buttons without a bound key).
    pub(crate) execs: Vec<&'static str>,
}

fn ev(key: Key, action: KeyAction, delta: f32) -> InputEvent {
    InputEvent { key, action, delta }
}

fn button_key(a: Action, resolve: &mut dyn FnMut(&str) -> Option<Key>) -> Option<Key> {
    if a == Action::Pause {
        Some(Key::ESCAPE)
    } else {
        a.commands().iter().find_map(|c| resolve(c))
    }
}

/// Turns this frame's touches into input events. `size` is the window size in the same units as
/// the touch positions; `menu` is whether the UI currently owns the input.
pub(crate) fn frame(
    ctl: &mut TouchCtl,
    touches: &Touches,
    size: (f32, f32),
    menu: bool,
    dt: f32,
    scale: f32,
    resolve: &mut dyn FnMut(&str) -> Option<Key>,
) -> TouchFrame {
    let (w, h) = size;
    let was_menu = ctl.menu;
    ctl.menu = menu;
    ctl.reload_if_changed(dt);
    // Positions are logical (points); the UI and the camera work in physical pixels.
    let min_side = w.min(h).max(1.0);
    let mut layout = ctl.layout.clone();
    layout.fit(w, h);
    let mut out = TouchFrame { events: Vec::new(), mouse: None, execs: Vec::new() };
    ctl.knob = None;
    for k in std::mem::take(&mut ctl.pending_release) {
        out.events.push(ev(k, KeyAction::Release, 0.0));
    }
    // A menu opening (or closing) mid-touch must not leave keys held: the matching release would
    // arrive while the game no longer listens (the character kept walking by itself).
    if menu != was_menu {
        ctl.release_all();
        for k in std::mem::take(&mut ctl.pending_release) {
            out.events.push(ev(k, KeyAction::Release, 0.0));
        }
    }
    if menu {
        ctl.edit = false;
    }
    if ctl.edit {
        edit_frame(ctl, touches, (w, h), &mut out);
        return out;
    }

    // Advance any in-flight multi-frame menu tap (Move -> Press -> Release across frames).
    if let Some(mut tap) = ctl.pending_tap.take() {
        if menu {
            out.mouse = Some(tap.pos);
            tap.frame += 1;
            match tap.frame {
                1 => {
                    out.events.push(ev(Key::LEFT_MOUSE, KeyAction::Press, 0.0));
                    ctl.pending_tap = Some(tap);
                }
                2 => {
                    ctl.pending_tap = Some(tap);
                }
                _ => {
                    out.events.push(ev(Key::LEFT_MOUSE, KeyAction::Release, 0.0));
                }
            }
        }
    }

    // New fingers: which zone they start in.
    for t in touches.iter_just_pressed() {
        let p = t.position();
        let zone = if menu && ctl.menu_back && p.x < w * 0.15 && p.y < h * 0.20 {
            Zone::MenuBack
        } else if menu {
            out.mouse = Some((p.x * scale, p.y * scale));
            Zone::Look
        } else if let Some(a) = layout.hit(p.x, p.y, w, h) {
            Zone::Button(a)
        } else if p.x < w * 0.5 {
            Zone::Stick
        } else {
            Zone::Look
        };
        let mut f = Finger { zone, start: p, last: p, age: 0.0, key: None, held: Vec::new() };
        if let Zone::Button(a) = zone {
            match a {
                Action::Edit => {
                    ctl.edit = true;
                    ctl.selected = None;
                    ctl.release_all();
                    for k in std::mem::take(&mut ctl.pending_release) {
                        out.events.push(ev(k, KeyAction::Release, 0.0));
                    }
                    return out;
                }
                Action::Cheats => {
                    out.events.push(ev(Key::TILDE, KeyAction::Press, 0.0));
                    out.events.push(ev(Key::TILDE, KeyAction::Release, 0.0));
                }
                _ => {
                    if let Some(k) = button_key(a, resolve) {
                        out.events.push(ev(k, KeyAction::Press, 0.0));
                        f.key = Some(k);
                    } else if let Some(c) = a.commands().first() {
                        if !a.is_hold() {
                            out.execs.push(c);
                        }
                    }
                }
            }
        }
        ctl.fingers.insert(t.id(), f);
    }

    // Fingers still down: stick directions, camera drag, menu hover.
    for t in touches.iter() {
        let p = t.position();
        let Some(f) = ctl.fingers.get_mut(&t.id()) else { continue };
        f.age += dt;
        match f.zone {
            Zone::Look => {
                if menu {
                    out.mouse = Some((p.x * scale, p.y * scale));
                } else {
                    let d = p - f.last;
                    if d != Vec2::ZERO {
                        let g = layout.look_sensitivity;
                        // On iOS we lower UIView.contentScaleFactor (e.g. 3.0 -> 1.5) to cut GPU
                        // fillrate; keep camera look delta independent of render scale.
                        let look_scale = if cfg!(target_os = "ios") {
                            3.0 * 390.0 / min_side
                        } else {
                            scale
                        };
                        out.events.push(ev(Key::MOUSE_X, KeyAction::Axis, d.x * g * look_scale));
                        out.events.push(ev(Key::MOUSE_Y, KeyAction::Axis, -d.y * g * look_scale));
                    }
                }
            }
            Zone::Stick => {
                let center = Vec2::new(layout.stick.x * w, layout.stick.y * h);
                let radius = layout.stick.size * min_side * 0.5;
                let (ax, ay) = if menu {
                    (0.0, 0.0)
                } else {
                    Layout::stick_axes((center.x, center.y), (p.x, p.y), radius)
                };
                let mut want: Vec<&'static str> = Vec::new();
                if ay < -STICK_DEADZONE {
                    want.push(STICK_COMMANDS[0]);
                }
                if ay > STICK_DEADZONE {
                    want.push(STICK_COMMANDS[1]);
                }
                if ax < -STICK_DEADZONE {
                    want.push(STICK_COMMANDS[2]);
                }
                if ax > STICK_DEADZONE {
                    want.push(STICK_COMMANDS[3]);
                }
                if !menu {
                    ctl.knob = Some((ax, ay));
                }
                f.held.retain(|(cmd, k)| {
                    if want.contains(cmd) {
                        true
                    } else {
                        out.events.push(ev(*k, KeyAction::Release, 0.0));
                        false
                    }
                });
                for cmd in want {
                    if !f.held.iter().any(|(c, _)| *c == cmd) {
                        if let Some(k) = resolve(cmd) {
                            out.events.push(ev(k, KeyAction::Press, 0.0));
                            f.held.push((cmd, k));
                        }
                    }
                }
            }
            Zone::Button(_) | Zone::MenuBack => {}
        }
        f.last = p;
    }

    // Lifted fingers: release what they held; a menu tap becomes a click.
    let released: Vec<u64> = touches.iter_just_released().map(|t| t.id()).collect();
    for id in released {
        let Some(f) = ctl.fingers.remove(&id) else { continue };
        if let Some(k) = f.key {
            out.events.push(ev(k, KeyAction::Release, 0.0));
        }
        for (_, k) in f.held {
            out.events.push(ev(k, KeyAction::Release, 0.0));
        }
        if menu && matches!(f.zone, Zone::MenuBack) {
            if (f.last - f.start).length() <= TAP_SLOP_PX && f.age <= TAP_MAX_SECS {
                out.events.push(ev(Key::ESCAPE, KeyAction::Press, 0.0));
                out.events.push(ev(Key::ESCAPE, KeyAction::Release, 0.0));
            }
            continue;
        }
        if menu && (f.last - f.start).length() <= TAP_SLOP_PX && f.age <= TAP_MAX_SECS {
            let pos = (f.last.x * scale, f.last.y * scale);
            out.mouse = Some(pos);
            // Flush any previous tap that already pressed before starting a new one.
            if let Some(prev) = ctl.pending_tap.take() {
                if prev.frame >= 1 {
                    out.events.push(ev(Key::LEFT_MOUSE, KeyAction::Release, 0.0));
                }
            }
            // Queue Press on frame +1 and Release on frame +3 so UWindow updates MouseWindow first.
            ctl.pending_tap = Some(PendingTap { pos, frame: 0 });
        }
    }
    // Any finger we still track that is no longer down (a missed release event): let go of it.
    let down: Vec<u64> = touches.iter().map(|t| t.id()).collect();
    let stale: Vec<u64> = ctl.fingers.keys().copied().filter(|id| !down.contains(id)).collect();
    for id in stale {
        let Some(f) = ctl.fingers.remove(&id) else { continue };
        if let Some(k) = f.key {
            out.events.push(ev(k, KeyAction::Release, 0.0));
        }
        for (_, k) in f.held {
            out.events.push(ev(k, KeyAction::Release, 0.0));
        }
    }
    // System-canceled touches (Control Center, edge swipes, alerts): release held inputs without tapping.
    let canceled: Vec<u64> = touches.iter_just_canceled().map(|t| t.id()).collect();
    for id in canceled {
        let Some(f) = ctl.fingers.remove(&id) else { continue };
        if let Some(k) = f.key {
            out.events.push(ev(k, KeyAction::Release, 0.0));
        }
        for (_, k) in f.held {
            out.events.push(ev(k, KeyAction::Release, 0.0));
        }
    }
    out
}

/// Layout editor: drag a control to move it, tap it to select, then use the toolbar to resize,
/// hide or reset. Nothing reaches the game while it is on.
fn edit_frame(ctl: &mut TouchCtl, touches: &Touches, size: (f32, f32), out: &mut TouchFrame) {
    let _ = out;
    let (w, h) = size;
    let min_side = w.min(h).max(1.0);
    let mut dirty = false;
    for t in touches.iter_just_pressed() {
        let p = t.position();
        // Toolbar first.
        let bar_r = ED_SIZE * min_side * 0.5;
        let mut handled = false;
        for (i, (_, bx)) in ED_BAR.iter().enumerate() {
            let c = Vec2::new(bx * w, ED_Y * h);
            if (p - c).length() <= bar_r * 1.2 {
                handled = true;
                match i {
                    0 | 1 => {
                        let f = if i == 0 { 0.9 } else { 1.1 };
                        match ctl.selected {
                            Some(Sel::Stick) => ctl.layout.scale_stick(f),
                            Some(Sel::Button(a)) => ctl.layout.scale_button(a, f),
                            None => {}
                        }
                        dirty = true;
                    }
                    2 => {
                        ctl.layout = Layout::default();
                        dirty = true;
                    }
                    3 => {
                        if let Some(Sel::Button(a)) = ctl.selected {
                            let vis = ctl.layout.button(a).is_some_and(|b| b.visible);
                            ctl.layout.set_visible(a, !vis);
                            dirty = true;
                        }
                    }
                    _ => {
                        ctl.edit = false;
                        dirty = true;
                    }
                }
                break;
            }
        }
        if handled {
            continue;
        }
        // Pick a control: buttons (hidden ones too, so they can be brought back) or the stick.
        let mut best: Option<(Sel, f32)> = None;
        for b in &ctl.layout.buttons {
            let c = Vec2::new(b.x * w, b.y * h);
            let d = (p - c).length();
            if d <= b.size * min_side * 0.5 * 1.2 && best.is_none_or(|(_, bd)| d < bd) {
                best = Some((Sel::Button(b.action), d));
            }
        }
        let sc = Vec2::new(ctl.layout.stick.x * w, ctl.layout.stick.y * h);
        if best.is_none() && (p - sc).length() <= ctl.layout.stick.size * min_side * 0.5 {
            best = Some((Sel::Stick, 0.0));
        }
        if let Some((sel, _)) = best {
            ctl.selected = Some(sel);
            ctl.drag = Some((t.id(), sel));
        }
    }
    if let Some((id, sel)) = ctl.drag {
        if let Some(t) = touches.iter().find(|t| t.id() == id) {
            let p = t.position();
            let (x, y) = (p.x / w, p.y / h);
            match sel {
                Sel::Stick => ctl.layout.move_stick(x, y),
                Sel::Button(a) => {
                    ctl.layout.set_position(a, x, y);
                }
            }
        } else {
            ctl.drag = None;
            dirty = true;
        }
    }
    if dirty {
        ctl.layout.fit(w, h);
        ctl.save_layout();
        if let Some(path) = ctl_path_mtime() {
            ctl.mtime = Some(path);
        }
    }
}

fn ctl_path_mtime() -> Option<std::time::SystemTime> {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        std::fs::metadata(layout_path()?).ok()?.modified().ok()
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        None
    }
}

// --- On-screen controls (Android only) -------------------------------------------------------

/// What one overlay node draws: the stick ring, its knob (follows the thumb), a button or an
/// editor toolbar button.
#[derive(Component, Clone, Copy)]
pub(crate) enum OverlayPart {
    Stick,
    Knob,
    Button(Action),
    Bar(usize),
    MenuBack,
}

/// Touch button children survive level teardown along with their parents.
#[derive(Component)]
pub(crate) struct OverlayChild;

#[derive(Resource, Default)]
pub(crate) struct TouchOverlay {
    spawned: bool,
}

/// Knob diameter as a fraction of the ring (the knob image is half the ring image).
const KNOB_RATIO: f32 = 0.5;

/// Single-colour icon of each round button (white on a dark disc).
fn style(a: Action) -> (&'static str, Color) {
    let g = match a {
        Action::Fire => "ic/fire.png",
        Action::AltFire => "ic/altfire.png",
        Action::Reload => "ic/reload.png",
        Action::Jump => "ic/jump.png",
        Action::Crouch => "ic/crouch.png",
        Action::Use => "ic/hand.png",
        Action::Pause => "ic/pause.png",
        Action::Holster => "ic/holster.png",
        Action::Kick => "ic/kick.png",
        Action::NextWeapon => "ic/next.png",
        Action::PrevWeapon => "ic/prev.png",
        Action::Map => "ic/map.png",
        Action::QuickSave => "ic/save.png",
        Action::InvNext => "ic/invnext.png",
        Action::UseItem => "ic/useitem.png",
        Action::Zipper => "ic/zipper.png",
        Action::QuickHealth => "ic/health.png",
        Action::Cheats => "ic/cheats.png",
        Action::Edit => "ic/edit.png",
    };
    (g, Color::srgb(0.10, 0.10, 0.12))
}

fn icon_ref(a: Action) -> &'static str {
    match style(a).0 {
        "ic/fire.png" => "@ic/fire.png",
        "ic/altfire.png" => "@ic/altfire.png",
        "ic/reload.png" => "@ic/reload.png",
        "ic/jump.png" => "@ic/jump.png",
        "ic/crouch.png" => "@ic/crouch.png",
        "ic/hand.png" => "@ic/hand.png",
        "ic/pause.png" => "@ic/pause.png",
        "ic/holster.png" => "@ic/holster.png",
        "ic/kick.png" => "@ic/kick.png",
        "ic/next.png" => "@ic/next.png",
        "ic/prev.png" => "@ic/prev.png",
        "ic/map.png" => "@ic/map.png",
        "ic/save.png" => "@ic/save.png",
        "ic/invnext.png" => "@ic/invnext.png",
        "ic/useitem.png" => "@ic/useitem.png",
        "ic/zipper.png" => "@ic/zipper.png",
        "ic/health.png" => "@ic/health.png",
        "ic/cheats.png" => "@ic/cheats.png",
        "ic/edit.png" => "@ic/edit.png",
        _ => "",
    }
}

fn spawn_part(commands: &mut Commands, assets: &AssetServer, part: OverlayPart, icon: Option<&'static str>, text: &'static str, round: bool) {
    let node = Node {
        position_type: PositionType::Absolute,
        flex_direction: FlexDirection::Column,
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    };
    match icon {
        Some(path) => {
            commands.spawn((part, GlobalZIndex(1000), node, ImageNode::new(assets.load(path)), BackgroundColor(Color::NONE), Visibility::Hidden));
        }
        None => {
            let pill = Node {
                border_radius: BorderRadius::all(if round { Val::Percent(50.0) } else { Val::Px(12.0) }),
                border: UiRect::all(Val::Px(2.0)),
                ..node
            };
            commands
                .spawn((part, GlobalZIndex(1000), pill, BackgroundColor(Color::srgba(0.08, 0.08, 0.12, 0.6)), BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.55)), Visibility::Hidden))
                .with_children(|p| {
                    if let Some(path) = text.strip_prefix("@") {
                        if matches!(part, OverlayPart::Button(Action::Cheats)) {
                            p.spawn((
                                OverlayChild,
                                Text::new(">_"),
                                TextFont { font_size: bevy::text::FontSize::Px(15.0), ..default() },
                                TextColor(Color::srgb(0.45, 0.96, 0.96)),
                            ));
                        } else {
                            p.spawn((OverlayChild, Node { width: Val::Percent(52.0), height: Val::Percent(52.0), ..default() }, ImageNode::new(assets.load(format!("touch/{path}")))));
                        }
                        if let OverlayPart::Button(action) = part {
                            let label = if action == Action::Cheats {
                                "CONSOLE".to_string()
                            } else {
                                action.name().replace('_', " ").to_uppercase()
                            };
                            p.spawn((
                                OverlayChild,
                                Text::new(label),
                                TextFont { font_size: bevy::text::FontSize::Px(8.0), ..default() },
                                TextColor(Color::srgb(0.88, 0.95, 1.0)),
                            ));
                        }
                    } else {
                        p.spawn((OverlayChild, Text::new(text), TextFont { font_size: bevy::text::FontSize::Px(13.0), ..default() }, TextColor(Color::srgba(1.0, 1.0, 1.0, 0.95))));
                    }
                });
        }
    }
}

/// Places a node centred at (x, y) of the screen, `size` of the short side across, nudged by
/// (dx, dy) in VMin units (so the knob moves in the same units as the ring).
fn place(node: &mut Node, x: f32, y: f32, size: f32, dx: f32, dy: f32, w: f32, h: f32) {
    // Touch positions and window dimensions are in logical points on every iOS device.
    let side = w.min(h);
    let diameter = size * side;
    node.left = Val::Px(x * w - diameter * 0.5 + dx * side / 100.0);
    node.top = Val::Px(y * h - diameter * 0.5 + dy * side / 100.0);
    node.width = Val::Px(diameter);
    node.height = Val::Px(diameter);
    node.margin = UiRect::ZERO;
}

/// Draws the stick ring with its knob, and the buttons, where the layout says. Hidden in menus.
pub(crate) fn overlay_system(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut overlay: ResMut<TouchOverlay>,
    ctl: Res<TouchCtl>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    mut parts: Query<(&OverlayPart, &mut Node, &mut Visibility, Option<&mut ImageNode>, Option<&mut BackgroundColor>, Option<&mut BorderColor>)>,
) {
    if !cfg!(any(target_os = "android", target_os = "ios")) {
        return;
    }
    let Ok(window) = windows.single() else { return };
    let (w, h) = (window.width(), window.height());
    if w <= 0.0 || h <= 0.0 { return; }
    let mut fitted = ctl.layout.clone();
    fitted.fit(w, h);
    let l = &fitted;
    // The game deletes its entities on scene changes: respawn when there are no nodes.
    if parts.is_empty() {
        overlay.spawned = true;
        eprintln!("touch overlay: {} piezas", 2 + l.buttons.len());
        spawn_part(&mut commands, &assets, OverlayPart::Stick, Some("touch/joystick-base.png"), "", false);
        spawn_part(&mut commands, &assets, OverlayPart::Knob, Some("touch/joystick-adentro.png"), "", false);
        for b in &l.buttons {
            spawn_part(&mut commands, &assets, OverlayPart::Button(b.action), None, icon_ref(b.action), true);
        }
        spawn_part(&mut commands, &assets, OverlayPart::MenuBack, None, "BACK", false);
        for (i, (t, _)) in ED_BAR.iter().enumerate() {
            spawn_part(&mut commands, &assets, OverlayPart::Bar(i), None, t, true);
        }
    }
    let s = &l.stick;
    let (ax, ay) = ctl.knob.unwrap_or((0.0, 0.0));
    for (part, mut node, mut vis, image, bg, border) in &mut parts {
        let (x, y, size, opacity, visible, dx, dy) = match *part {
            OverlayPart::Stick => (s.x, s.y, s.size, s.opacity, s.visible, 0.0, 0.0),
            OverlayPart::Knob => (s.x, s.y, s.size * KNOB_RATIO, s.opacity, s.visible, ax * s.size * 50.0, ay * s.size * 50.0),
            OverlayPart::Button(a) => match l.button(a) {
                Some(b) => (b.x, b.y, b.size, b.opacity, b.visible || ctl.edit, 0.0, 0.0),
                None => continue,
            },
            OverlayPart::Bar(i) => (ED_BAR[i].1, ED_Y, ED_SIZE, 1.0, ctl.edit, 0.0, 0.0),
            OverlayPart::MenuBack => (0.075, 0.10, 0.15, 1.0, ctl.menu_back, 0.0, 0.0),
        };
        place(&mut node, x, y, size, dx, dy, w, h);
        let is_bar = matches!(*part, OverlayPart::Bar(_));
        let show = if matches!(*part, OverlayPart::MenuBack) {
            ctl.menu_back
        } else {
            visible && (!ctl.menu || is_bar && ctl.edit) && (!is_bar || ctl.edit)
        };
        *vis = if show { Visibility::Visible } else { Visibility::Hidden };
        let selected = ctl.edit
            && match *part {
                OverlayPart::Stick => ctl.selected == Some(Sel::Stick),
                OverlayPart::Button(a) => ctl.selected == Some(Sel::Button(a)),
                _ => false,
            };
        if let Some(mut img) = image {
            img.color = Color::srgba(1.0, 1.0, 1.0, if selected { 1.0 } else { (opacity * 0.85).clamp(0.2, 0.9) });
            if let Some(mut bg) = bg {
                bg.0 = Color::NONE;
            }
        } else if let Some(mut bg) = bg {
            let pressed = match *part {
                OverlayPart::Button(a) => ctl.fingers.values().any(|f| matches!(f.zone, Zone::Button(b) if a == b)),
                _ => false,
            };
            let base = if pressed { Color::srgb(0.10, 0.48, 0.52) } else { Color::srgb(0.07, 0.10, 0.14) };
            let hidden_in_edit = ctl.edit && matches!(*part, OverlayPart::Button(a) if l.button(a).is_some_and(|b| !b.visible));
            let a = if hidden_in_edit { 0.25 } else if pressed { 0.95 } else { (opacity * 0.95).clamp(0.4, 0.9) };
            bg.0 = base.with_alpha(a);
            if let Some(mut bc) = border {
                *bc = BorderColor::all(if selected {
                    Color::srgb(1.0, 0.78, 0.30)
                } else if pressed {
                    Color::srgb(0.45, 0.96, 0.96)
                } else {
                    Color::srgba(0.78, 0.87, 0.94, 0.72)
                });
            }
        }
    }
}
