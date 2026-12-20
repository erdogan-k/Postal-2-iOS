//! Medidor de fps y log de frames (Android). Muestra fps, tiempo medio y peor frame en la parte
//! superior y escribe una línea por segundo en `game_log.txt`, en la carpeta de la app del
//! almacenamiento externo (Android/data/com.postal2.app/files), que el gestor de archivos puede abrir.
//! En escritorio no hace nada.

use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

use bevy::prelude::*;

#[cfg(any(target_os = "android", target_os = "ios"))]
fn log_path() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "android")]
    {
        Some(std::path::PathBuf::from("/storage/emulated/0/Android/data/com.postal2.app/files/game_log.txt"))
    }
    #[cfg(target_os = "ios")]
    {
        std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join("Documents/game_log.txt"))
    }
}

#[derive(Resource, Default)]
pub(crate) struct PerfState {
    spawned: bool,
    acc_ms: f32,
    frames: u32,
    total_ms: f32,
    worst_ms: f32,
    file: Option<std::fs::File>,
}

#[derive(Component)]
pub(crate) struct FpsText;

#[cfg(target_os = "ios")]
unsafe extern "C" {
    fn p2_ios_memory_mb(used_mb: *mut u64, avail_mb: *mut u64);
    fn p2_ios_take_memory_warning() -> i32;
}

pub(crate) fn take_memory_warning() -> bool {
    #[cfg(target_os = "ios")]
    {
        unsafe { p2_ios_take_memory_warning() != 0 }
    }
    #[cfg(not(target_os = "ios"))]
    {
        false
    }
}

pub(crate) fn mem_tag() -> String {
    #[cfg(target_os = "ios")]
    {
        let (mut used, mut avail) = (0u64, 0u64);
        unsafe { p2_ios_memory_mb(&mut used, &mut avail); }
        format!(" mem={used}MB avail={avail}MB")
    }
    #[cfg(not(target_os = "ios"))]
    {
        String::new()
    }
}

fn open_log(st: &mut PerfState) {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    if let Some(path) = log_path() {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            let _ = writeln!(f, "--- sesión {}{} ---", unix_secs(), mem_tag());
            let _ = f.flush();
            st.file = Some(f);
        }
    }
    let _ = st;
}

pub(crate) fn unix_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub(crate) fn perf_system(
    mut commands: Commands,
    time: Res<Time>,
    mut st: ResMut<PerfState>,
    mut texts: Query<(&mut Text, &mut Visibility), With<FpsText>>,
    overlay: Query<&Visibility, (With<crate::touchctl::OverlayPart>, Without<FpsText>)>,
    meshes: Query<&Visibility, (bevy::ecs::query::Or<(With<Mesh3d>, With<Mesh2d>)>, Without<FpsText>)>,
    touch: Res<crate::touchctl::TouchCtl>,
) {
    if !cfg!(any(target_os = "android", target_os = "ios")) {
        return;
    }
    if !st.spawned {
        st.spawned = true;
        open_log(&mut st);
    }
    if texts.is_empty() {
        commands.spawn((
            FpsText,
            Text::new("-- fps"),
            TextFont { font_size: bevy::text::FontSize::Px(13.0), ..default() },
            TextColor(Color::srgba(1.0, 1.0, 1.0, 0.72)),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(12.0),
                top: Val::Px(6.0),
                ..default()
            },
            GlobalZIndex(1001),
            if touch.menu { Visibility::Hidden } else { Visibility::Visible },
        ));
    }
    for (_, mut visibility) in &mut texts {
        *visibility = if touch.menu { Visibility::Hidden } else { Visibility::Visible };
    }

    let dt_ms = time.delta_secs() * 1000.0;
    st.frames += 1;
    st.acc_ms += dt_ms;
    st.total_ms += dt_ms;
    st.worst_ms = st.worst_ms.max(dt_ms);

    if st.acc_ms >= 1000.0 {
        let fps = st.frames as f32 * 1000.0 / st.acc_ms;
        let avg = st.total_ms / st.frames as f32;
        let worst = st.worst_ms;
        for (mut t, _) in &mut texts {
            *t = Text::new(format!("{fps:.0} fps  {avg:.1} ms  peor {worst:.0} ms"));
        }
        // Nodos del overlay táctil: visibles/total (para saber si se dibujan).
        let total = overlay.iter().count();
        let visible = overlay.iter().filter(|v| matches!(v, Visibility::Visible)).count();
        // Mallas 3D/2D visibles y totales: aproximan los draw calls del frame.
        let mesh_total = meshes.iter().count();
        let mesh_vis = meshes.iter().filter(|v| !matches!(v, Visibility::Hidden)).count();
        let line = format!(
            "{} fps={fps:.1} media_ms={avg:.2} peor_ms={worst:.1} frames={} overlay={visible}/{total} mallas={mesh_vis}/{mesh_total} menu={}{}\n",
            unix_secs(),
            st.frames,
            touch.menu,
            mem_tag()
        );
        if let Some(f) = st.file.as_mut() {
            let _ = f.write_all(line.as_bytes());
            let _ = f.flush();
        }
        st.acc_ms = 0.0;
        st.frames = 0;
        st.total_ms = 0.0;
        st.worst_ms = 0.0;
    }
}

/// Escribe en `game_log.txt` cualquier pánico con su traza. En Android el mensaje de pánico no
/// llega a logcat por la salida estándar, así que sin esto el crash no deja rastro.
pub(crate) fn install_panic_hook() {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let bt = std::backtrace::Backtrace::force_capture();
            append_log(&format!("PANIC {} {info}\n{bt}\n", unix_secs()));
            previous(info);
        }));
    }
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub(crate) fn append_log(text: &str) {
    if let Some(path) = log_path() {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            let _ = f.write_all(text.as_bytes());
        }
    }
}

/// Línea de informe (reparto de cada frame, distribución de tiempos). En escritorio va a la salida
/// estándar; en Android/iOS también a `game_log.txt`, con la hora.
pub(crate) fn report(line: &str) {
    println!("{line}");
    #[cfg(any(target_os = "android", target_os = "ios"))]
    append_log(&format!("{} {line}\n", unix_secs()));
}

/// Ajustes de render para Android. El MSAA queda apagado en las cámaras 3D (es lo que más ancho de
/// banda consume en la GPU del teléfono), pero sin ningún antialiasing los bordes se ven dentados.
/// Para compensarlo, la cámara principal (orden 0) lleva FXAA: un filtro de postproceso barato que
/// suaviza los bordes sin multiplicar el coste de cada frame. Las cámaras auxiliares (cielo en
/// orden -1, arma en primera persona en 50, lienzo en 110) no lo llevan, para no repetir el filtro.
pub(crate) fn render_tune(mut commands: Commands, cams: Query<(Entity, &Camera, Has<Camera3d>), Added<Camera>>) {
    if !cfg!(any(target_os = "android", target_os = "ios")) {
        return;
    }
    for (e, cam, is_3d) in &cams {
        commands.entity(e).insert(Msaa::Off);
        // On high-DPI Retina iOS screens, skip FXAA to save full-screen post-process VRAM.
        if cfg!(target_os = "android") && is_3d && cam.order == 0 {
            commands.entity(e).insert(bevy::anti_alias::fxaa::Fxaa::default());
        }
    }
}
