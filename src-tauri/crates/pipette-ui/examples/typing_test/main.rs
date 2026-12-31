// SPDX-License-Identifier: GPL-2.0-or-later
//! The typing test screen in a window of its own, without a keyboard or
//! saved data.
//!
//! `cargo run -p pipette-ui --example typing_test -- [scene]`, with the
//! scenes `words`, `romaji`, `kana`, `countdown`, `finished`, `history`,
//! `timeline` and `view-only`; `probe`, or
//! `probe-` before a scene, also prints every key and the text typed; `bench` times a key press to
//! the frame drawn, up to what the GPU does.

#[path = "../keyboard/layouts.rs"]
#[allow(dead_code, reason = "one of its boards is used here")]
mod layouts;

use std::sync::Arc;
use std::time::{Duration, Instant};

mod data;
mod services;

use gpui_kit::prelude::*;
use gpui_kit::{App, Bounds, Entity, Keystroke, QuitMode, WindowBounds, WindowOptions, point, px, size};
use pipette_js_json::{Object, Value};
use pipette_session::{Clock, SystemClock, TypingRecorder};
use pipette_typing_test::config::TypingTestConfig;
use pipette_typing_test::memory::TypingTestMemory;
use pipette_typing_test::results::TypingTestResult;
use pipette_typing_test::run_log::RunKeystrokeLog;
use pipette_typing_test::words::library::TextLibrary;
use pipette_ui::assets::Assets;
use pipette_ui::typing_test::{
    SystemEntropy, TypingPorts, TypingPrefs, TypingScreen, TypingSettings, TypingSetup, TypingStore,
    key_event,
};

use pipette_ui::{app, theme, theme::ThemeSelection};
use services::Held;

const SIZE: (f32, f32) = (1440., 1024.);

struct Print;

impl TypingStore for Print {
    fn save_result(&self, _: &str, result: &TypingTestResult) {
        println!("RESULT wpm={} accuracy={}", result.wpm(), result.accuracy());
    }
    fn rename_result(&self, _: &str, _: &str, name: &str) {
        println!("RENAME {name}");
    }
    fn delete_result(&self, _: &str, date: &str) {
        println!("DELETE {date}");
    }
    fn save_run_log(&self, _: &str, _: &RunKeystrokeLog) {}
    fn save_memory(&self, _: &str, _: &TypingTestMemory) {}
    fn clear_memory(&self, _: &str) {}
}

impl TypingSettings for Print {
    fn patch(&self, _: &str, fields: Object) {
        println!("SETTINGS {}", pipette_js_json::stringify(&Value::Object(fields)));
    }
}

impl TypingRecorder for Print {
    fn event(&self, _: Value) {}
    fn flush(&self, _: &str) {}
    fn keymap_snapshot(&self, _: Value) {}
}

fn json(text: &str) -> Value {
    pipette_js_json::parse(text).unwrap_or(Value::Null)
}

/// The setup of a run of `words` from the list `list` (the built-in english
/// for none).
fn setup(config: &str, language: &str, list: Option<&[String]>) -> TypingSetup {
    let mut library = TextLibrary::new();
    if let Some(list) = list {
        let words: Vec<String> = list.iter().map(|w| format!("\"{w}\"")).collect();
        library.insert_language(language, &json(&format!(r#"{{"words":[{}]}}"#, words.join(","))));
    }
    let prefs = TypingPrefs {
        config: TypingTestConfig::from_value(&json(config)).unwrap_or_default(),
        language: language.to_owned(),
        ..TypingPrefs::default()
    };
    TypingSetup {
        uid: "example".to_owned(),
        device_name: "Example".to_owned(),
        prefs,
        host: Default::default(),
        layers: vec!["0".into(), "1".into()],
        library,
        run_logs: Default::default(),
    }
}

fn japanese() -> Vec<String> {
    ["でぃなーにいく", "がっこう", "しんぶん", "てんき", "きょうしつ"].map(str::to_owned).to_vec()
}

fn scene(name: &str) -> TypingSetup {
    let words = r#"{"mode":"words","wordCount":30}"#;
    match name {
        "romaji" => setup(
            r#"{"mode":"words","wordCount":30,"romajiInput":true}"#,
            "japanese_hiragana",
            Some(&japanese()),
        ),
        "kana" => setup(
            r#"{"mode":"words","wordCount":30,"romajiInput":true,"romaji":{"inputMethod":"kana"}}"#,
            "japanese_hiragana",
            Some(&japanese()),
        ),
        "finished" => setup(r#"{"mode":"words","wordCount":1}"#, "english", None),
        "history" | "timeline" => with_history(setup(words, "english", None)),
        "view-only" => {
            let mut setup = setup(words, "english", None);
            setup.host.view_only = true;
            setup.host.recording_active = true;
            setup
        }
        _ => setup(words, "english", None),
    }
}

fn with_history(mut setup: TypingSetup) -> TypingSetup {
    let results = data::RESULTS.iter().filter_map(|r| TypingTestResult::from_value(&json(r)));
    setup.prefs.history = results.collect();
    setup
}

fn open(
    scene_setup: TypingSetup,
    countdown: bool,
    cx: &mut App,
) -> gpui_kit::Task<gpui_kit::Result<(gpui_kit::AnyWindowHandle, Entity<TypingScreen>)>> {
    let bounds = Bounds::new(point(px(0.), px(0.)), size(px(SIZE.0), px(SIZE.1)));
    let options =
        WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..app::window_options(cx) };
    let ports = TypingPorts {
        store: Arc::new(Print),
        settings: Arc::new(Print),
        services: Arc::new(Held),
        recorder: Arc::new(Print),
        clock: Arc::new(SystemClock::default()) as Arc<dyn Clock>,
        entropy: Box::new(SystemEntropy::default()),
        session: None,
    };
    app::open_window(options, cx, move |window, cx| {
        cx.new(|cx| {
            let mut screen = TypingScreen::new(scene_setup, ports, window, cx);
            screen.set_board(Some((layouts::virtual_keyboard(), "Layer 0".into(), 0)), window, cx);
            screen.begin(countdown, cx);
            screen
        })
    })
}

/// Times `keys`, one to a frame.
fn time(name: &str, window: &mut gpui_kit::Window, cx: &mut App, keys: &[&'static str], count: usize) {
    let mut samples: Vec<Duration> = (0..count)
        .filter_map(|at| {
            let keystroke = Keystroke::parse(keys[at % keys.len()]).ok()?;
            let start = Instant::now();
            window.dispatch_keystroke(keystroke, cx);
            window.draw(cx).clear(cx);
            Some(start.elapsed())
        })
        .collect();
    samples.sort();
    let millis = |at: usize| samples[at.min(samples.len() - 1)].as_secs_f64() * 1e3;
    println!(
        "{name:<34} median {:>7.2} ms   p95 {:>7.2} ms   max {:>7.2} ms",
        millis(count / 2),
        millis(count * 95 / 100),
        millis(count - 1)
    );
}

async fn bench(cx: &mut gpui_kit::AsyncApp) -> gpui_kit::Result<()> {
    let long = "か".repeat(3000);
    let cases: [(&str, TypingSetup, &'static [&'static str]); 4] = [
        (
            "200 words",
            setup(r#"{"mode":"words","wordCount":200}"#, "english", None),
            &["t", "h", "e", "space"],
        ),
        (
            "5,000 words",
            setup(r#"{"mode":"words","wordCount":5000}"#, "english", None),
            &["t", "h", "e", "space"],
        ),
        (
            "one word of 3,000 kana, romaji",
            setup(
                r#"{"mode":"words","wordCount":1,"romajiInput":true}"#,
                "japanese_hiragana",
                Some(std::slice::from_ref(&long)),
            ),
            &["k", "a"],
        ),
        (
            "one word of 3,000 kana, direct",
            setup(
                r#"{"mode":"words","wordCount":1,"romajiInput":false}"#,
                "japanese_hiragana",
                Some(std::slice::from_ref(&long)),
            ),
            &["k", "a"],
        ),
    ];
    for (name, case, keys) in cases {
        let (window, screen) = cx.update(|cx| open(case, false, cx)).await?;
        cx.background_executor().timer(Duration::from_millis(800)).await;
        window.update(cx, |_, window, cx| {
            window.draw(cx).clear(cx);
            let words = screen.read(cx).with_host(|host| host.state().words.len());
            let built = screen.read(cx).layouts_built();
            time(name, window, cx, keys, 400);
            let screen = screen.read(cx);
            let (index, strokes) =
                screen.with_host(|host| (host.state().current_word_index, host.state().total_keystrokes));
            println!(
                "    words={words} at word {index}, {strokes} keystrokes, layouts while typing: {}",
                screen.layouts_built() - built
            );
            window.remove_window();
        })?;
    }
    Ok(())
}

/// The XKB keycode of the key event being handled, where the platform tells.
fn last_key_code() -> Option<u32> {
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    {
        gpui_platform_linux::last_key_code()
    }
    #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
    {
        None
    }
}

fn main() {
    let name = std::env::args().nth(1).unwrap_or_else(|| "words".to_owned());
    let quit = QuitMode::Explicit;
    gpui_kit::application().with_assets(Assets).with_quit_mode(quit).run(move |cx| {
        app::init(cx);
        theme::set_selection(ThemeSelection::Light, cx);
        if name == "bench" {
            cx.spawn(async move |cx| {
                let result = bench(cx).await;
                cx.update(|cx| cx.quit());
                result
            })
            .detach_and_log_err(cx);
            return;
        }
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let shown = name.strip_prefix("probe-").unwrap_or(&name);
        let opened = open(scene(shown), shown == "countdown", cx);
        let timeline = shown == "timeline";
        let probe = name.starts_with("probe");
        if probe {
            cx.intercept_keystrokes(|event, window, _| {
                let keycode = last_key_code();
                let key = key_event(&event.keystroke, window.modifiers(), keycode, false);
                println!(
                    "KEY keycode={keycode:?} gpui={:?}/{:?} key={:?} code={:?} shift={} ctrl={} alt={}",
                    event.keystroke.key,
                    event.keystroke.key_char,
                    key.key,
                    key.code,
                    key.shift,
                    key.ctrl,
                    key.alt
                );
            })
            .detach();
        }
        cx.spawn(async move |cx| {
            let (_, screen) = opened.await?;
            cx.update(|cx| {
                if probe {
                    cx.observe(&screen, |screen, cx| {
                        screen.read(cx).with_host(|host| {
                            let state = host.state();
                            println!(
                                "STATE word={} input={:?} composing={:?} repeat={}",
                                state.current_word_index,
                                state.current_input.to_string_lossy(),
                                state.composition_text.to_string_lossy(),
                                screen.read(cx).last_key_repeated()
                            );
                        });
                    })
                    .detach();
                }
            });
            if timeline {
                screen.update(cx, |screen, cx| screen.show_run_timeline("run-0", cx));
            }
            let done: gpui_kit::Result<()> = Ok(());
            done
        })
        .detach_and_log_err(cx);
    });
}
