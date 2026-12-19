// SPDX-License-Identifier: MIT
//! The Bevy backend: a window that shows the game's latest frame, scaled to fit with its aspect
//! kept; keyboard, mouse and window events handed to the input sink; the audio mixer played as
//! one endless Bevy audio source. The guest runs on its own thread; this owns the main thread.

use crate::bevy_cursor::{hardware_cursor, HardwareCursor};
use crate::bevy_screen::{
    present_mode, show_frame, spawn_screen, to_game, touch, Fingers, GlRender, Screen,
};
use crate::{audio, input, Input};
use bevy::audio::{AddAudioSource, AudioPlayer, Decodable};
use bevy::input::gamepad::{GamepadRumbleIntensity, GamepadRumbleRequest};
use bevy::input::keyboard::KeyboardInput;
use bevy::input::mouse::{MouseButtonInput, MouseMotion, MouseScrollUnit, MouseWheel};
use bevy::input::ButtonState;
use bevy::prelude::*;
use bevy::render::settings::{Backends, WgpuSettings};
use bevy::render::RenderPlugin;
use bevy::window::{CursorMoved, MonitorSelection, WindowCloseRequested, WindowMode};
use std::num::NonZero;

/// The mixer as a Bevy audio source.
#[derive(Asset, TypePath, Clone)]
struct GameAudio;

/// Pulls stereo samples from the platform's mixer.
struct GameAudioDecoder {
    buf: Vec<f32>,
    pos: usize,
}

impl Iterator for GameAudioDecoder {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.pos >= self.buf.len() {
            self.buf.resize(1024, 0.0);
            audio::mix(&mut self.buf);
            self.pos = 0;
        }
        let v = self.buf[self.pos];
        self.pos += 1;
        Some(v)
    }
}

impl bevy::audio::Source for GameAudioDecoder {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> NonZero<u16> {
        NonZero::new(2).expect("two")
    }
    fn sample_rate(&self) -> NonZero<u32> {
        NonZero::new(audio::RATE).expect("rate")
    }
    fn total_duration(&self) -> Option<std::time::Duration> {
        None
    }
}

impl Decodable for GameAudio {
    type Decoder = GameAudioDecoder;
    fn decoder(&self) -> Self::Decoder {
        GameAudioDecoder {
            buf: Vec::new(),
            pos: 0,
        }
    }
}

/// Run the window on this thread and `guest` on another; returns never (the window closing
/// ends the process). `app_id` (reverse DNS) names the window to the desktop: Wayland's app id
/// and X11's `WM_CLASS`, which the desktop entry's `StartupWMClass` matches (its icon and name
/// in the task bar).
pub fn run(title: &str, app_id: &str, guest: impl FnOnce() + Send + 'static) -> ! {
    // The renderer draws on the window's GPU (handed over once Bevy has it).
    crate::gpu::expect_shared();
    std::thread::Builder::new()
        .name("guest-main".into())
        .stack_size(64 << 20)
        .spawn(move || {
            guest();
            std::process::exit(0);
        })
        .expect("the guest thread");
    // On Linux the sound goes straight to PulseAudio (or PipeWire's server for its clients) where
    // there is one: Bevy's audio speaks only ALSA there (`pulse`), and is left out then.
    #[cfg(all(target_os = "linux", not(target_os = "android")))]
    let pulse = crate::pulse::start(title);
    #[cfg(not(all(target_os = "linux", not(target_os = "android"))))]
    let pulse = false;
    // iOS: the audio session set up before Bevy's audio starts.
    #[cfg(target_os = "ios")]
    crate::ios::audio_session();
    let mut plugins = DefaultPlugins.build();
    if pulse {
        plugins = plugins.disable::<bevy::audio::AudioPlugin>();
    }
    // The window as it was left, but for scripted runs of one size (`RC_WINDOW_SIZE=WxH`).
    let size = std::env::var("RC_WINDOW_SIZE")
        .ok()
        .and_then(|v| crate::window::Kept::parse(&v));
    let keeps = size.is_none() && KEEPS_WINDOW;
    let opened = size.unwrap_or_else(|| {
        crate::window::kept()
            .filter(|_| KEEPS_WINDOW)
            .unwrap_or_default()
    });
    let mut app = App::new();
    let mut plugins = plugins
        .set(WindowPlugin {
            primary_window: Some(Window {
                title: title.to_string(),
                name: Some(app_id.to_string()),
                resolution: (opened.width, opened.height).into(),
                // A phone's or tablet's screen is the window.
                mode: if opened.fullscreen || cfg!(any(target_os = "android", target_os = "ios")) {
                    WindowMode::BorderlessFullscreen(MonitorSelection::Current)
                } else {
                    WindowMode::Windowed
                },
                ..default()
            }),
            ..default()
        })
        .set(ImagePlugin::default_nearest())
        .set(RenderPlugin {
            render_creation: WgpuSettings {
                backends: Some(window_backends()),
                ..default()
            }
            .into(),
            ..default()
        });
    // OpenGL: Bevy's renderer made with the window's display (`GlRender`).
    if window_backends() == Backends::GL {
        plugins = plugins
            .disable::<RenderPlugin>()
            .add_after::<RenderPlugin>(GlRender::new(winit_display));
    }
    app.add_plugins(plugins)
        .insert_resource(ClearColor(Color::BLACK))
        // Drawn when the game hands over a frame (`wake_on_frames`) or input comes, not on every
        // refresh of the display: each drawing waits on the GPU for a free image of the window
        // (with vsync), and the game's work, on the same device, queued behind it waited too (a
        // phone at 50 to 90 frames a second even at the game's size). Input alone is only handed
        // on, without drawing (`show_frame`). A turn at least every quarter second keeps the
        // gamepads read.
        .insert_resource(bevy::winit::WinitSettings {
            focused_mode: bevy::winit::UpdateMode::reactive(std::time::Duration::from_millis(250)),
            unfocused_mode: bevy::winit::UpdateMode::reactive_low_power(
                std::time::Duration::from_millis(250),
            ),
        })
        .insert_resource(bevy::render::error_handler::RenderErrorHandler(
            render_error,
        ))
        .init_resource::<HardwareCursor>()
        .init_resource::<Fingers>()
        .add_systems(Startup, (setup, wake_on_frames))
        .add_systems(
            Update,
            (
                show_frame,
                present_mode,
                keyboard,
                mouse,
                gamepad,
                vibrate,
                touch,
                close,
                hardware_cursor,
            ),
        );
    if !pulse {
        app.add_audio_source::<GameAudio>();
    }
    #[cfg(target_os = "android")]
    app.add_systems(Update, (refocused, android_mouse));
    #[cfg(windows)]
    app.add_systems(Update, window_icon);
    if keeps {
        app.add_systems(Update, keep_window.before(close));
    }
    crate::bevy_screen::add_render_systems(&mut app);
    // Without a mouse (Android, iOS) the game draws its pointer itself, where the finger is.
    crate::cursor::set_enabled(!cfg!(any(target_os = "android", target_os = "ios")));
    app.run();
    std::process::exit(0);
}

/// The graphics backends Bevy may draw the window with: `WGPU_BACKEND` if set, else OpenGL with
/// the settings' `renderer=opengl` (`render::opengl`), else the primary ones (Vulkan, Direct3D
/// 12, Metal) when any of them has an adapter, else all (OpenGL). On Windows: `windows_backends`.
///
/// Bevy's default, all backends at high performance, can choose an OpenGL adapter over a
/// software Vulkan one (a virtual machine's SVGA3D driver beside lavapipe). Its OpenGL surface for
/// an X11 window then offers no present modes and Bevy panics creating it ("Fallback system
/// failed to choose present mode", docs/RESEARCH.md).
fn window_backends() -> Backends {
    static CHOSEN: std::sync::OnceLock<Backends> = std::sync::OnceLock::new();
    *CHOSEN.get_or_init(|| {
        if let Some(b) = Backends::from_env() {
            return b;
        }
        if crate::render::opengl() {
            return Backends::GL;
        }
        if cfg!(windows) {
            return windows_backends();
        }
        if has_adapter(Backends::PRIMARY) {
            Backends::PRIMARY
        } else {
            Backends::all()
        }
    })
}

/// Whether any of the backends has an adapter.
fn has_adapter(backends: Backends) -> bool {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    !pollster::block_on(instance.enumerate_adapters(backends)).is_empty()
}

/// Windows: Vulkan, else Direct3D 12 when Microsoft's DXC shader compiler (`dxcompiler.dll`) is
/// there, else OpenGL, else Direct3D 12 all the same. Without DXC, wgpu compiles Direct3D 12's
/// shaders with the old FXC, which fails on the compute shaders wgpu and Bevy make with the
/// device ("firstbithigh" undefined, shader model 5.1 resource arrays): the device was lost and
/// the program stopped as it started (docs/RESEARCH.md). Windows has no DXC of its own.
fn windows_backends() -> Backends {
    let dxc = || {
        #[cfg(windows)]
        return crate::windows::has_dll("dxcompiler.dll");
        #[cfg(not(windows))]
        false
    };
    if has_adapter(Backends::VULKAN) {
        Backends::VULKAN
    } else if dxc() && has_adapter(Backends::DX12) {
        Backends::DX12
    } else if has_adapter(Backends::GL) {
        Backends::GL
    } else {
        Backends::DX12
    }
}

/// Wake the window's loop for each frame the game hands over.
fn wake_on_frames(proxy: Res<bevy::winit::EventLoopProxyWrapper>) {
    let proxy = (**proxy).clone();
    crate::set_wake(Box::new(move || {
        let _ = proxy.send_event(bevy::winit::WinitUserEvent::WakeUp);
    }));
}

/// Windows: the program's icon (its resources' first icon group, `games/<game>/build.rs`) on the
/// window's title bar and the taskbar; winit gives a window none of its own.
#[cfg(windows)]
fn window_icon(_main_thread: bevy::ecs::system::NonSendMarker, mut done: Local<bool>) {
    use winit::platform::windows::{IconExtWindows, WindowExtWindows};
    use winit::window::Icon;
    if *done {
        return;
    }
    bevy::winit::WINIT_WINDOWS.with_borrow(|ww| {
        for w in ww.windows.values() {
            w.set_window_icon(Icon::from_resource(1, None).ok());
            w.set_taskbar_icon(Icon::from_resource(1, None).ok());
            *done = true;
        }
    });
}

/// winit's display, for Bevy's renderer on OpenGL (`GlRender`).
fn winit_display(app: &App) -> Box<dyn wgpu::wgt::WgpuHasDisplayHandle> {
    let display = app
        .world()
        .get_resource::<bevy::winit::DisplayHandleWrapper>()
        .map(|d| d.0.clone())
        .expect("winit's display (WinitPlugin before RenderPlugin)");
    Box::new(display)
}

fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    sources: Option<ResMut<Assets<GameAudio>>>,
) {
    spawn_screen(&mut commands, &mut images);
    // Through Bevy unless the sound has a way of its own (`pulse`).
    if let Some(mut sources) = sources {
        let src = sources.add(GameAudio);
        commands.spawn(AudioPlayer(src));
    }
}

/// A rendering error ends the program (Bevy's way), but for a surface that could not be
/// reconfigured because the GPU was busy (a resize; `gpu::gate` keeps the renderer back, this is
/// the last line): it is configured again on the next frame.
fn render_error(
    error: &bevy::render::error_handler::RenderError,
    main: &mut World,
    _: &mut World,
) -> bevy::render::error_handler::RenderErrorPolicy {
    use bevy::render::error_handler::RenderErrorPolicy;
    if error.description.contains("reconfiguring the Surface") {
        eprintln!("the window's surface: {}; tried again", error.description);
        return RenderErrorPolicy::Ignore;
    }
    eprintln!("Quitting the application due to {:?} RenderError", error.ty);
    main.write_message(AppExit::error());
    RenderErrorPolicy::StopRendering
}

fn keyboard(
    mut keys: MessageReader<KeyboardInput>,
    mut focus: MessageReader<bevy::window::WindowFocused>,
    held: Res<ButtonInput<KeyCode>>,
    mut windows: Query<&mut Window>,
    mut down: Local<std::collections::HashSet<(u8, u32)>>,
) {
    // The window lost the focus: the keys held let go (their release goes to another window,
    // and the hero walked on).
    if focus.read().any(|f| !f.focused) {
        for (scan, vk) in down.drain() {
            input(Input::Key {
                scan,
                vk,
                down: false,
            });
        }
    }
    let toggle = |windows: &mut Query<&mut Window>| {
        if let Ok(mut w) = windows.single_mut() {
            w.mode = match w.mode {
                WindowMode::Windowed => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
                _ => WindowMode::Windowed,
            };
        }
    };
    if crate::render::take_fullscreen_toggle() {
        toggle(&mut windows);
    }
    for k in keys.read() {
        // Alt+Enter and F11 switch between the window and full screen (not passed to the game).
        let alt = held.pressed(KeyCode::AltLeft) || held.pressed(KeyCode::AltRight);
        if (k.key_code == KeyCode::F11 || (alt && k.key_code == KeyCode::Enter))
            && k.state == ButtonState::Pressed
        {
            if !k.repeat {
                toggle(&mut windows);
            }
            continue;
        }
        // Android's back button is Escape (the pause menu); any other key means the keyboard is
        // used (the on-screen buttons go).
        let back = k.logical_key == bevy::input::keyboard::Key::BrowserBack;
        if !back && k.state == ButtonState::Pressed {
            crate::touch::set_in_use(false);
        }
        let code = if back { KeyCode::Escape } else { k.key_code };
        if let Some((scan, vk)) = key_codes(code) {
            let pressed = k.state == ButtonState::Pressed;
            if pressed {
                down.insert((scan, vk));
            } else {
                down.remove(&(scan, vk));
            }
            input(Input::Key {
                scan,
                vk,
                down: pressed,
            });
        }
    }
}

fn mouse(
    mut motion: MessageReader<MouseMotion>,
    mut buttons: MessageReader<MouseButtonInput>,
    mut wheel: MessageReader<MouseWheel>,
    mut moved: MessageReader<CursorMoved>,
    windows: Query<&Window>,
    screen: Res<Screen>,
) {
    // Where it is before its buttons: the first click may come with the first movement.
    if let Ok(win) = windows.single() {
        for c in moved.read() {
            let (x, y) = to_game(win, &screen, c.position);
            input(Input::Cursor { x, y });
        }
    }
    for m in motion.read() {
        input(Input::MouseMotion {
            dx: m.delta.x.round() as i32,
            dy: m.delta.y.round() as i32,
        });
    }
    for w in wheel.read() {
        input(Input::Wheel {
            dz: (w.y * 120.0) as i32,
        });
        // A touchpad scrolls by points: about a hundred are a wheel's notch.
        let notch = match w.unit {
            MouseScrollUnit::Line => 1.0,
            MouseScrollUnit::Pixel => 0.01,
        };
        input(Input::Scroll {
            dx: -w.x * notch,
            dy: -w.y * notch,
            zoom: false,
        });
    }
    for b in buttons.read() {
        if b.state == ButtonState::Pressed {
            crate::touch::set_in_use(false);
        }
        let n = match b.button {
            MouseButton::Left => 0,
            MouseButton::Right => 1,
            MouseButton::Middle => 2,
            _ => continue,
        };
        input(Input::MouseButton {
            button: n,
            down: b.state == ButtonState::Pressed,
        });
    }
}

/// The gamepads' vibration follows the game's force feedback (`rumble`): when it changes, and
/// renewed while it lasts (Bevy's rumbles have a duration). On Android through its own API.
fn vibrate(
    pads: Query<Entity, With<Gamepad>>,
    mut requests: MessageWriter<GamepadRumbleRequest>,
    mut last: Local<(f32, Option<std::time::Instant>)>,
) {
    use std::time::{Duration, Instant};
    const RENEW: Duration = Duration::from_millis(100);
    let s = crate::rumble::strength();
    let now = Instant::now();
    let due = last.1.is_none_or(|t| now.duration_since(t) >= RENEW);
    if (s - last.0).abs() < 0.02 && !(s > 0.0 && due) {
        return;
    }
    *last = (s, Some(now));
    #[cfg(target_os = "android")]
    crate::android::vibrate(s, RENEW + RENEW / 2);
    for gamepad in &pads {
        requests.write(GamepadRumbleRequest::Stop { gamepad });
        if s > 0.0 {
            requests.write(GamepadRumbleRequest::Add {
                gamepad,
                duration: RENEW + RENEW / 2,
                intensity: GamepadRumbleIntensity {
                    strong_motor: s,
                    weak_motor: s,
                },
            });
        }
    }
}

/// The gamepads as one PlayStation pad (their buttons together, the first one's direction that
/// is pushed), sent when it changes. On the main thread (`NonSendMarker`): iOS's GameController
/// framework is read there.
fn gamepad(
    pads: Query<&Gamepad>,
    mut last: Local<Option<(u16, i16, i16)>>,
    _main: bevy::ecs::system::NonSendMarker,
) {
    use crate::pad;
    const BUTTONS: [(GamepadButton, u16); 12] = [
        (GamepadButton::West, pad::SQUARE),
        (GamepadButton::North, pad::TRIANGLE),
        (GamepadButton::South, pad::CROSS),
        (GamepadButton::East, pad::CIRCLE),
        (GamepadButton::LeftTrigger2, pad::L2),
        (GamepadButton::LeftTrigger, pad::L1),
        (GamepadButton::RightTrigger2, pad::R2),
        (GamepadButton::RightTrigger, pad::R1),
        (GamepadButton::Select, pad::SELECT),
        (GamepadButton::Start, pad::START),
        (GamepadButton::LeftThumb, pad::L3),
        (GamepadButton::RightThumb, pad::R3),
    ];
    let mut buttons = 0u16;
    let mut dir = Vec2::ZERO;
    for g in &pads {
        let before = buttons;
        for (b, bit) in BUTTONS {
            if g.pressed(b) {
                buttons |= bit;
            }
        }
        // Whose buttons: the maker of the gamepad pressed.
        if buttons != before {
            if let Some(v) = g.vendor_id() {
                pad::set_style(pad::style_of_vendor(v));
            }
        }
        // The directional buttons push all the way; the stick as far as it is pushed.
        let d = g.dpad();
        let v = if d != Vec2::ZERO { d } else { g.left_stick() };
        if dir == Vec2::ZERO {
            dir = v;
        }
    }
    // iOS: the GameController framework's (Bevy's gamepads have no iOS backend).
    #[cfg(target_os = "ios")]
    {
        let (b, x, y) = crate::ios::pads();
        buttons |= b;
        if dir == Vec2::ZERO {
            dir = Vec2::new(x, y);
        }
    }
    let axis = |v: f32| (v.clamp(-1.0, 1.0) * 32767.0) as i16;
    // Bevy's y points up, DirectInput's down.
    let now = (buttons, axis(dir.x), axis(-dir.y));
    if *last != Some(now) {
        *last = Some(now);
        if now != (0, 0, 0) {
            crate::touch::set_in_use(false);
        }
        input(Input::Pad {
            buttons: now.0,
            x: now.1,
            y: now.2,
        });
    }
}

/// Whether the window's size and state are the player's to choose, and kept.
const KEEPS_WINDOW: bool = !cfg!(any(target_os = "android", target_os = "ios"));

/// The window as last seen by [`keep_window`].
struct Keeping {
    seen: crate::window::Kept,
    since: std::time::Instant,
    /// The size it had in full screen: not its own while it still has it on the way back.
    full: Option<(u32, u32)>,
    /// The size (and maximized) it still has to be given: opened in full screen, it has no other
    /// to go back to; opened maximized, it is maximized once it is there.
    give: Option<crate::window::Kept>,
}

/// Keep the window's size and state for the next start (`window::changed`), once they have
/// been the same for half a second, or when it is closed.
fn keep_window(
    mut windows: Query<(Entity, &mut Window)>,
    mut closed: MessageReader<WindowCloseRequested>,
    mut state: Local<Option<Keeping>>,
    _main_thread: bevy::ecs::system::NonSendMarker,
) {
    const SETTLED: std::time::Duration = std::time::Duration::from_millis(500);
    let Ok((entity, mut w)) = windows.single_mut() else {
        return;
    };
    let kept = crate::window::kept().unwrap_or_default();
    let s = state.get_or_insert_with(|| Keeping {
        seen: kept,
        since: std::time::Instant::now(),
        full: None,
        give: (kept.fullscreen || kept.maximized).then_some(kept),
    });
    let size = (w.width().round() as u32, w.height().round() as u32);
    if size.0 == 0 || size.1 == 0 {
        // Minimized, on Windows.
        return;
    }
    let mut now = kept;
    now.fullscreen = w.mode != WindowMode::Windowed;
    if now.fullscreen {
        s.full = Some(size);
    } else if let Some(k) = s.give.take() {
        w.resolution.set(k.width as f32, k.height as f32);
        if k.maximized {
            w.set_maximized(true);
        }
        s.since = std::time::Instant::now();
        s.seen = now;
        return;
    } else {
        now.maximized = bevy::winit::WINIT_WINDOWS
            .with_borrow(|ww| ww.get_window(entity).is_some_and(|w| w.is_maximized()));
        if !now.maximized && s.full != Some(size) {
            (now.width, now.height) = size;
        }
    }
    if now != s.seen {
        s.seen = now;
        s.since = std::time::Instant::now();
    }
    if now != kept && (s.since.elapsed() >= SETTLED || closed.read().next().is_some()) {
        crate::window::changed(now);
    }
}

fn close(mut closed: MessageReader<WindowCloseRequested>) {
    if closed.read().next().is_some() {
        std::process::exit(0);
    }
}

/// A Bevy key as a DirectInput scan code and a Windows virtual key.
fn key_codes(k: KeyCode) -> Option<(u8, u32)> {
    use KeyCode::*;
    Some(match k {
        Escape => (0x01, 0x1b),
        Digit1 => (0x02, 0x31),
        Digit2 => (0x03, 0x32),
        Digit3 => (0x04, 0x33),
        Digit4 => (0x05, 0x34),
        Digit5 => (0x06, 0x35),
        Digit6 => (0x07, 0x36),
        Digit7 => (0x08, 0x37),
        Digit8 => (0x09, 0x38),
        Digit9 => (0x0a, 0x39),
        Digit0 => (0x0b, 0x30),
        Minus => (0x0c, 0xbd),
        Equal => (0x0d, 0xbb),
        Backspace => (0x0e, 0x08),
        Tab => (0x0f, 0x09),
        KeyQ => (0x10, 0x51),
        KeyW => (0x11, 0x57),
        KeyE => (0x12, 0x45),
        KeyR => (0x13, 0x52),
        KeyT => (0x14, 0x54),
        KeyY => (0x15, 0x59),
        KeyU => (0x16, 0x55),
        KeyI => (0x17, 0x49),
        KeyO => (0x18, 0x4f),
        KeyP => (0x19, 0x50),
        BracketLeft => (0x1a, 0xdb),
        BracketRight => (0x1b, 0xdd),
        Enter => (0x1c, 0x0d),
        ControlLeft => (0x1d, 0x11),
        KeyA => (0x1e, 0x41),
        KeyS => (0x1f, 0x53),
        KeyD => (0x20, 0x44),
        KeyF => (0x21, 0x46),
        KeyG => (0x22, 0x47),
        KeyH => (0x23, 0x48),
        KeyJ => (0x24, 0x4a),
        KeyK => (0x25, 0x4b),
        KeyL => (0x26, 0x4c),
        Semicolon => (0x27, 0xba),
        Quote => (0x28, 0xde),
        Backquote => (0x29, 0xc0),
        ShiftLeft => (0x2a, 0x10),
        Backslash => (0x2b, 0xdc),
        KeyZ => (0x2c, 0x5a),
        KeyX => (0x2d, 0x58),
        KeyC => (0x2e, 0x43),
        KeyV => (0x2f, 0x56),
        KeyB => (0x30, 0x42),
        KeyN => (0x31, 0x4e),
        KeyM => (0x32, 0x4d),
        Comma => (0x33, 0xbc),
        Period => (0x34, 0xbe),
        Slash => (0x35, 0xbf),
        ShiftRight => (0x36, 0x10),
        NumpadMultiply => (0x37, 0x6a),
        AltLeft => (0x38, 0x12),
        Space => (0x39, 0x20),
        CapsLock => (0x3a, 0x14),
        F1 => (0x3b, 0x70),
        F2 => (0x3c, 0x71),
        F3 => (0x3d, 0x72),
        F4 => (0x3e, 0x73),
        F5 => (0x3f, 0x74),
        F6 => (0x40, 0x75),
        F7 => (0x41, 0x76),
        F8 => (0x42, 0x77),
        F9 => (0x43, 0x78),
        F10 => (0x44, 0x79),
        F11 => (0x57, 0x7a),
        F12 => (0x58, 0x7b),
        Numpad7 => (0x47, 0x67),
        Numpad8 => (0x48, 0x68),
        Numpad9 => (0x49, 0x69),
        NumpadSubtract => (0x4a, 0x6d),
        Numpad4 => (0x4b, 0x64),
        Numpad5 => (0x4c, 0x65),
        Numpad6 => (0x4d, 0x66),
        NumpadAdd => (0x4e, 0x6b),
        Numpad1 => (0x4f, 0x61),
        Numpad2 => (0x50, 0x62),
        Numpad3 => (0x51, 0x63),
        Numpad0 => (0x52, 0x60),
        NumpadEnter => (0x9c, 0x0d),
        ControlRight => (0x9d, 0x11),
        AltRight => (0xb8, 0x12),
        Home => (0xc7, 0x24),
        ArrowUp => (0xc8, 0x26),
        PageUp => (0xc9, 0x21),
        ArrowLeft => (0xcb, 0x25),
        ArrowRight => (0xcd, 0x27),
        End => (0xcf, 0x23),
        ArrowDown => (0xd0, 0x28),
        PageDown => (0xd1, 0x22),
        Insert => (0xd2, 0x2d),
        Delete => (0xd3, 0x2e),
        IntlBackslash => (0x56, 0xe2),
        _ => return None,
    })
}

/// Android: the system bars hidden again when the window has the focus back (another app, the
/// notifications, a dialog took it).
#[cfg(target_os = "android")]
fn refocused(mut focus: MessageReader<bevy::window::WindowFocused>) {
    if focus.read().fold(false, |_, f| f.focused) {
        crate::android::immersive();
        crate::android::mouse_refocused();
    }
}

/// A mouse on Android (`android::take_mouse`, taken before winit made it a finger): the pointer
/// where it is (or moved by it while captured, kept in the window), its buttons and its wheel.
#[cfg(target_os = "android")]
fn android_mouse(mut state: Local<(Vec2, u32)>, windows: Query<&Window>, screen: Res<Screen>) {
    use crate::android::MouseEvent;
    let events = crate::android::take_mouse();
    if events.is_empty() {
        return;
    }
    let Ok(win) = windows.single() else {
        return;
    };
    crate::touch::set_in_use(false);
    let size = Vec2::new(win.physical_width() as f32, win.physical_height() as f32);
    for e in events {
        let to = match e {
            MouseEvent::At(x, y) => Vec2::new(x, y),
            MouseEvent::By(dx, dy) => state.0 + Vec2::new(dx, dy),
            MouseEvent::Buttons(b) => {
                for (bit, button) in [(1, 0), (2, 1), (4, 2)] {
                    if (b ^ state.1) & bit != 0 {
                        input(Input::MouseButton {
                            button,
                            down: b & bit != 0,
                        });
                    }
                }
                state.1 = b;
                continue;
            }
            MouseEvent::Wheel(v) => {
                input(Input::Wheel {
                    dz: (v * 120.0) as i32,
                });
                continue;
            }
        };
        let to = to.clamp(Vec2::ZERO, (size - 1.0).max(Vec2::ZERO));
        let (from, now) = (state.0.round(), to.round());
        state.0 = to;
        if now != from {
            input(Input::MouseMotion {
                dx: (now.x - from.x) as i32,
                dy: (now.y - from.y) as i32,
            });
        }
        let (x, y) = to_game(win, &screen, to / win.scale_factor());
        input(Input::Cursor { x, y });
    }
}
