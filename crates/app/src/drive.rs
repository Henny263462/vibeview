use crate::pointer::{Finger, Phase, Sample};
use crate::ui::window::Main;
use gpui::{
    AnyWindowHandle, App, AsyncApp, Entity, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput,
    Point, ScrollDelta, ScrollEvent, Window, point, px,
};
use serde::Deserialize;
use std::time::{Duration, Instant};

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Step {
    Key(String),
    Type(String),
    Click([f32; 2]),
    Double([f32; 2]),
    Right([f32; 2]),
    Held(String, [f32; 2]),
    Hover([f32; 2]),
    Drag(Vec<[f32; 2]>),
    Hold(Vec<[f32; 2]>),
    Lift([f32; 2]),
    Pen(Vec<[f32; 3]>),
    Touch(Vec<(String, u32, f32, f32)>),
    Scroll([f32; 4]),
    Zoom([f32; 3]),
    Run(String),
    Open(Vec<String>),
    Print(String, String),
    Shot(String),
    Desk(Option<[f32; 2]>, String),
    Wait(u64),
    Bench(usize),
}

fn at(spot: [f32; 2]) -> Point<Pixels> {
    point(px(spot[0]), px(spot[1]))
}

fn send(input: PlatformInput, window: &mut Window, cx: &mut App) {
    window.dispatch_event(input, cx);
}

fn go(spot: [f32; 2], pressed: bool, window: &mut Window, cx: &mut App) {
    let button = pressed.then_some(MouseButton::Left);
    send(PlatformInput::MouseMove(MouseMoveEvent { position: at(spot), pressed_button: button, modifiers: Modifiers::default() }), window, cx);
}

fn press(spot: [f32; 2], button: MouseButton, count: usize, window: &mut Window, cx: &mut App) {
    let event = MouseDownEvent { button, position: at(spot), modifiers: Modifiers::default(), click_count: count, first_mouse: false };
    send(PlatformInput::MouseDown(event), window, cx);
}

fn lift(spot: [f32; 2], button: MouseButton, count: usize, window: &mut Window, cx: &mut App) {
    send(PlatformInput::MouseUp(MouseUpEvent { button, position: at(spot), modifiers: Modifiers::default(), click_count: count }), window, cx);
}

fn draw(window: &mut Window, cx: &mut App) {
    window.refresh();
    window.draw(cx).clear(cx);
}

pub fn start(handle: AnyWindowHandle, main: Entity<Main>, cx: &mut App) {
    let Some(path) = std::env::var_os("VIBEVIEW_DRIVE") else { return };
    let steps: Vec<Step> =
        std::fs::read(path).map_err(anyhow::Error::from).and_then(|text| Ok(serde_json::from_slice(&text)?)).expect("drive script");
    cx.spawn(async move |cx: &mut AsyncApp| {
        for step in steps {
            let pause = match &step {
                Step::Wait(time) => *time,
                _ => 0,
            };
            let done = handle.update(cx, |_, window, cx| run(step, &main, window, cx));
            if let Err(error) = done {
                eprintln!("{error:#}");
            }
            cx.background_executor().timer(Duration::from_millis(pause.max(8))).await;
        }
        cx.update(|cx| cx.quit());
    })
    .detach();
}

fn run(step: Step, main: &Entity<Main>, window: &mut Window, cx: &mut App) {
    draw(window, cx);
    match step {
        Step::Key(keys) => {
            for part in keys.leak().split(' ') {
                window.dispatch_keystroke(Keystroke::parse(part).expect("keys"), cx);
                draw(window, cx);
            }
        }
        Step::Type(text) => {
            for letter in text.chars() {
                let key = if letter == '\n' { "enter".to_string() } else { letter.to_lowercase().to_string() };
                let char = (letter != '\n').then(|| letter.to_string());
                window.dispatch_keystroke(
                    Keystroke { modifiers: Modifiers::default(), key: if letter == ' ' { "space".into() } else { key }, key_char: char },
                    cx,
                );
                draw(window, cx);
            }
        }
        Step::Click(spot) | Step::Double(spot) | Step::Right(spot) if matches!(step, Step::Click(_) | Step::Double(_) | Step::Right(_)) => {
            let button = if matches!(step, Step::Right(_)) { MouseButton::Right } else { MouseButton::Left };
            for count in 1..=if matches!(step, Step::Double(_)) { 2 } else { 1 } {
                go(spot, false, window, cx);
                draw(window, cx);
                press(spot, button, count, window, cx);
                draw(window, cx);
                lift(spot, button, count, window, cx);
                draw(window, cx);
            }
        }
        Step::Click(_) | Step::Double(_) | Step::Right(_) => {}
        Step::Held(held, spot) => {
            let modifiers = Modifiers { control: held == "ctrl", shift: held == "shift", ..Modifiers::default() };
            let (button, position) = (MouseButton::Left, at(spot));
            go(spot, false, window, cx);
            draw(window, cx);
            send(PlatformInput::MouseDown(MouseDownEvent { button, position, modifiers, click_count: 1, first_mouse: false }), window, cx);
            draw(window, cx);
            send(PlatformInput::MouseUp(MouseUpEvent { button, position, modifiers, click_count: 1 }), window, cx);
        }
        Step::Hover(spot) => go(spot, false, window, cx),
        Step::Hold(spots) => {
            press(spots[0], MouseButton::Left, 1, window, cx);
            for spot in spots {
                go(spot, true, window, cx);
                draw(window, cx);
            }
        }
        Step::Lift(spot) => lift(spot, MouseButton::Left, 1, window, cx),
        Step::Drag(spots) => {
            let (first, last) = (spots[0], spots[spots.len() - 1]);
            go(first, false, window, cx);
            draw(window, cx);
            press(first, MouseButton::Left, 1, window, cx);
            for spot in spots {
                go(spot, true, window, cx);
                draw(window, cx);
            }
            lift(last, MouseButton::Left, 1, window, cx);
        }
        Step::Pen(points) => {
            let Some(view) = main.read(cx).view() else { return };
            let count = points.len();
            for (index, spot) in points.into_iter().enumerate() {
                let phase = if index == 0 {
                    Phase::Down
                } else if index + 1 == count {
                    Phase::Up
                } else {
                    Phase::Move
                };
                let sample = Sample { phase, at: at([spot[0], spot[1]]), press: spot[2], eraser: false, barrel: false };
                view.update(cx, |view, cx| view.pen(sample, cx));
            }
        }
        Step::Touch(fingers) => {
            let Some(view) = main.read(cx).view() else { return };
            for (phase, id, x, y) in fingers {
                let phase = match phase.as_str() {
                    "down" => Phase::Down,
                    "up" => Phase::Up,
                    _ => Phase::Move,
                };
                view.update(cx, |view, cx| view.finger(Finger { phase, id, at: at([x, y]) }, window, cx));
                draw(window, cx);
            }
        }
        Step::Scroll([x, y, right, down]) => scroll([x, y], [-right, -down], false, window, cx),
        Step::Zoom([x, y, by]) => scroll([x, y], [0., by], true, window, cx),
        Step::Run(id) => {
            let id = crate::commands::find(&id).expect("command").id;
            main.update(cx, |main, cx| main.run(id, window, cx));
        }
        Step::Open(paths) => main.update(cx, |main, cx| main.open(paths.into_iter().map(Into::into).collect(), window, cx)),
        Step::Print(printer, path) => {
            let Some(view) = main.read(cx).view() else { return };
            println!("print {:?}", crate::print::to_file(view.read(cx), &printer, &path));
        }
        Step::Shot(path) => match window.render_to_image() {
            Ok(image) => image.save(path).expect("shot"),
            Err(error) => eprintln!("shot: {error:#}"),
        },
        Step::Wait(_) => {}
        Step::Desk(spot, path) => {
            let Some(handle) = main.read(cx).desk_window() else { return eprintln!("no settings window") };
            let _ = handle.update(cx, |_, window, cx| {
                draw(window, cx);
                if let Some(spot) = spot {
                    go(spot, false, window, cx);
                    draw(window, cx);
                    press(spot, MouseButton::Left, 1, window, cx);
                    lift(spot, MouseButton::Left, 1, window, cx);
                    draw(window, cx);
                }
                if !path.is_empty() {
                    window.render_to_image().expect("image").save(path).expect("shot");
                }
            });
        }
        Step::Bench(count) => {
            let start = Instant::now();
            for index in 0..count {
                scroll([700., 400.], [0., if index % 2 == 0 { -3. } else { 3. }], false, window, cx);
                draw(window, cx);
            }
            println!("bench {:.2} ms", start.elapsed().as_secs_f64() * 1000. / count as f64);
        }
    }
    draw(window, cx);
}

fn scroll(spot: [f32; 2], by: [f32; 2], control: bool, window: &mut Window, cx: &mut App) {
    go(spot, false, window, cx);
    let event = ScrollEvent {
        position: at(spot),
        delta: ScrollDelta::Pixels(at(by)),
        modifiers: Modifiers { control, ..Modifiers::default() },
        ..ScrollEvent::default()
    };
    send(PlatformInput::Scroll(event), window, cx);
}
