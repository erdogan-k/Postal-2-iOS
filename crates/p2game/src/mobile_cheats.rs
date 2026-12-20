use bevy::prelude::*;
use bevy::input::touch::Touches;

#[derive(Component)]
pub(crate) struct Panel;

const LABELS: [&str; 5] = ["Toggle God mode", "Restore health", "Fly", "Walk", "Close"];
const ROW_TOPS: [f32; 5] = [17.0, 33.0, 49.0, 65.0, 81.0];

pub(crate) fn open(commands: &mut Commands, god: bool) {
    commands.spawn((
        Panel,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Percent(22.0),
            top: Val::Percent(12.0),
            width: Val::Percent(56.0),
            height: Val::Percent(76.0),
            ..default()
        },
        BackgroundColor(Color::srgba(0.045, 0.035, 0.04, 0.96)),
        GlobalZIndex(2000),
    )).with_children(|panel| {
        panel.spawn((
            Text::new(if god { "CHEATS   |   God ON" } else { "CHEATS   |   God OFF" }),
            TextFont { font_size: bevy::text::FontSize::Px(20.0), ..default() },
            TextColor(Color::WHITE),
            Node {
                position_type: PositionType::Absolute,
                top: Val::Percent(3.0),
                left: Val::Percent(6.0),
                ..default()
            },
        ));
        for (label, top) in LABELS.iter().zip(ROW_TOPS) {
            panel.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(5.0),
                    top: Val::Percent(top),
                    width: Val::Percent(90.0),
                    height: Val::Percent(14.0),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    border_radius: BorderRadius::all(px(5.0)),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.28, 0.12, 0.12)),
            )).with_children(|row| {
                row.spawn((
                    Text::new(*label),
                    TextFont { font_size: bevy::text::FontSize::Px(18.0), ..default() },
                    TextColor(Color::WHITE),
                ));
            });
        }
    });
}

pub(crate) fn god_enabled(sim: &crate::window::Sim) -> bool {
    let vm = &sim.game.world.vm;
    sim.game.player_controller.and_then(|pc| vm.get_prop(pc, "bGodMode"))
        .is_some_and(|v| v.as_bool())
}

pub(crate) fn frame(
    panel: Entity,
    touches: &Touches,
    size: (f32, f32),
    sim: &mut crate::window::Sim,
    commands: &mut Commands,
) {
    let (w, h) = size;
    for touch in touches.iter_just_pressed() {
        let p = touch.position();
        let x = p.x / w.max(1.0);
        let y = (p.y / h.max(1.0) - 0.12) / 0.76 * 100.0;
        if !(0.22..=0.78).contains(&x) {
            continue;
        }
        let Some(index) = ROW_TOPS.iter().position(|top| y >= *top && y < *top + 14.0) else { continue };
        if let Some(pc) = sim.game.player_controller {
            if index < 4 {
                crate::devmenu::mobile_action(&mut sim.game.world.vm, pc, index);
            }
        }
        commands.entity(panel).despawn();
        break;
    }
}
