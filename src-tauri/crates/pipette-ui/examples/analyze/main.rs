// SPDX-License-Identifier: GPL-2.0-or-later
//! The Analyze screen over a data directory of its own.
//!
//! `cargo run --release -p pipette-ui --example analyze -- <mode> <dir>`:
//! `seed` writes three years of typing data into `dir` and builds the cache;
//! `bench` times opening, changing the tab and a filter, and moving the
//! pointer over a chart; `summary`, `wpm`, `hours`, `interval`, `histogram`,
//! `duration`, `tapping`, `activity`, `sessions`, `calendar`, `byapp`,
//! `heatmap`, `bonded`, `speed`, `ergonomics`, `learning`, `bigrams`,
//! `trigram`, `layer`, `comparison`, `store`, `export`, `fingers`, `popover`,
//! `split` and `dialog` show the page, `dark-` before one of them in the dark
//! theme.

mod seed;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::prelude::*;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, App, AsyncApp, Bounds, ElementId, Entity, InputEvent as _, Modifiers, MouseMoveEvent,
    QuitMode, Window as Frame, WindowBounds, WindowOptions, point, px, size,
};
use pipette_analyze::filters::{AnalysisTab, DeviceScope};
use pipette_analyze::tapping_term::ConnectedTappingTerm;
use pipette_entry_store::{RandomUuid, SystemClock as FileClock, WriteLocks};
use pipette_js_json::{JsString, Object, Value};
use pipette_keyboard_stores::{KeyLabelSave, StoreContext, save_key_label};
use pipette_session::{AnalyzeUpdate, SystemClock};
use pipette_stats::LocalZone;
use pipette_stats::locale::Locale;
use pipette_typing_analytics::identity::MachineIdentity;
use pipette_typing_analytics::{RebuildCache, TypingAnalytics, rebuild_cache_from_master_files};
use pipette_ui::analyze::{
    AnalyzePage, AnalyzePorts, AnalyzeScreen, AnalyzeSettings, Backend, Filters, Query, Scope, Window,
};
use pipette_ui::assets::Assets;
use pipette_ui::{app, theme, theme::ThemeSelection};

const SIZE: (f32, f32) = (1440., 1024.);

struct Discard;

impl AnalyzeSettings for Discard {
    fn change(&self, _: &str, _: AnalyzeUpdate) {}
}

fn analytics(user_data: &Path) -> Arc<TypingAnalytics> {
    let identity =
        MachineIdentity::new(user_data, Arc::new(RandomUuid), Box::new(|| Ok("analyze-example".to_owned())));
    let clock = Arc::new(FileClock);
    let rebuild_clock = Arc::clone(&clock);
    let rebuild: RebuildCache = Arc::new(move |db, user_data, hash| {
        let clock: Arc<dyn pipette_entry_store::Clock> = Arc::clone(&rebuild_clock) as _;
        rebuild_cache_from_master_files(db, user_data, hash, &clock).map(drop)
    });
    Arc::new(TypingAnalytics::new(user_data, identity, clock, rebuild))
}

fn stores(user_data: &Path) -> StoreContext {
    StoreContext::new(user_data, Arc::new(FileClock), Arc::new(WriteLocks::new()), Arc::new(|_: &str| {}))
}

fn ports(runtime: &tokio::runtime::Runtime, user_data: &Path) -> AnalyzePorts {
    let backend = Backend::new(runtime.handle().clone(), analytics(user_data), stores(user_data), None);
    let backend = Arc::new(backend);
    AnalyzePorts {
        conditions: backend.clone(),
        services: backend,
        settings: Arc::new(Discard),
        clock: Arc::new(SystemClock::default()),
        zone: LocalZone::system(),
        locale: Locale::from_tag("en-US"),
    }
}

fn write_data(runtime: &tokio::runtime::Runtime, user_data: &Path) -> std::io::Result<()> {
    let analytics = analytics(user_data);
    let hash = analytics.machine_hash().map_err(std::io::Error::other)?;
    let started = Instant::now();
    seed::write(user_data, &hash, pipette_time::now_ms())?;
    colemak(user_data)?;
    println!("files written in {:.1}s", started.elapsed().as_secs_f64());
    let started = Instant::now();
    runtime.block_on(analytics.ready()).map_err(std::io::Error::other)?;
    println!("cache built in {:.1}s", started.elapsed().as_secs_f64());
    Ok(())
}

/// Stores the layout the comparison is made with.
fn colemak(user_data: &Path) -> std::io::Result<()> {
    let typed = [
        ("E", "F"),
        ("R", "P"),
        ("T", "G"),
        ("Y", "J"),
        ("U", "L"),
        ("I", "U"),
        ("O", "Y"),
        ("S", "R"),
        ("D", "S"),
        ("F", "T"),
        ("G", "D"),
        ("J", "N"),
        ("K", "E"),
        ("L", "I"),
        ("P", ";"),
        ("N", "K"),
    ];
    let map = typed
        .iter()
        .map(|&(key, legend)| (JsString::from(format!("KC_{key}").as_str()), Value::from(legend)))
        .collect::<Object>();
    let label = KeyLabelSave {
        id: None,
        name: JsString::from("Colemak"),
        uploader_name: None,
        map: Value::Object(map),
        composite_labels: None,
        keymap_applicable: true,
        hub_post_id: None,
        hub_updated_at: None,
        keep_current_name: false,
    };
    save_key_label(&stores(user_data), &label).map(drop).map_err(std::io::Error::other)
}

type Shown = (AnyWindowHandle, Entity<AnalyzeScreen>);

/// Opens the page and answers its first pane.
fn open(ports: AnalyzePorts, cx: &mut App) -> gpui_kit::Task<gpui_kit::Result<Shown>> {
    let bounds = Bounds::new(point(px(0.), px(0.)), size(px(SIZE.0), px(SIZE.1)));
    let options =
        WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..app::window_options(cx) };
    let opened = app::open_window(options, cx, move |window, cx| {
        cx.new(|cx| AnalyzePage::new(None, ports, window, cx))
    });
    cx.spawn(async move |cx| {
        let (window, page) = opened.await?;
        let pane = cx.update(|cx| page.read(cx).first_pane().clone());
        Ok((window, pane))
    })
}

/// Waits until the shown view is drawn from all of its rows.
async fn settle(screen: &Entity<AnalyzeScreen>, cx: &mut AsyncApp) -> gpui_kit::Result<()> {
    let started = Instant::now();
    loop {
        cx.background_executor().timer(Duration::from_millis(1)).await;
        if cx.update(|cx| screen.read(cx).is_settled()) || started.elapsed() > Duration::from_secs(60) {
            return Ok(());
        }
    }
}

fn frame(window: &mut Frame, cx: &mut App) -> Duration {
    let started = Instant::now();
    window.draw(cx).clear(cx);
    started.elapsed()
}

fn millis(time: Duration) -> f64 {
    time.as_secs_f64() * 1e3
}

/// Runs `act`, waits for the view and draws it; prints both times.
async fn timed(
    name: &str,
    (window, screen): &Shown,
    cx: &mut AsyncApp,
    act: impl FnOnce(&mut Frame, &mut App),
) -> gpui_kit::Result<()> {
    let started = Instant::now();
    let blocked = window.update(cx, |_, window, cx| {
        let started = Instant::now();
        act(window, cx);
        started.elapsed()
    })?;
    settle(screen, cx).await?;
    let ready = started.elapsed();
    let drawn = window.update(cx, |_, window, cx| frame(window, cx))?;
    println!(
        "{name:<34} ready in {:>8.1} ms   action {:>6.2} ms   frame {:>6.2} ms",
        millis(ready),
        millis(blocked),
        millis(drawn)
    );
    Ok(())
}

fn click(id: &'static str) -> impl FnOnce(&mut Frame, &mut App) {
    move |window, cx| {
        window.render_frame(cx);
        window.click(ElementId::Name(id.into()), cx);
    }
}

/// Picks the option `down` steps from the current one of the select `id`.
fn choose(id: &'static str, key: &'static str, steps: usize) -> impl FnOnce(&mut Frame, &mut App) {
    move |window, cx| {
        window.render_frame(cx);
        window.click(ElementId::Name(id.into()), cx);
        for _ in 0..steps {
            window.press(key, cx);
        }
        window.press("enter", cx);
    }
}

/// Moves the pointer across the chart, one move to a frame.
fn sweep(name: &str, (window, screen): &Shown, cx: &mut AsyncApp) -> gpui_kit::Result<()> {
    window.update(cx, |_, window, cx| {
        frame(window, cx);
        let built = screen.read(cx).models_built();
        let mut samples: Vec<Duration> = (0..400)
            .map(|step| {
                let position = point(px(120. + (step % 200) as f32 * 6.), px(380.));
                let started = Instant::now();
                let moved =
                    MouseMoveEvent { position, pressed_button: None, modifiers: Modifiers::default() };
                window.dispatch_event(moved.to_platform_input(), cx);
                window.draw(cx).clear(cx);
                started.elapsed()
            })
            .collect();
        let first: Vec<String> = samples.iter().take(3).map(|&s| format!("{:.2}", millis(s))).collect();
        println!("    first moves: {} ms", first.join(", "));
        samples.sort();
        println!(
            "{name:<34} median {:>6.2} ms   p95 {:>6.2} ms   max {:>6.2} ms   models built: {}",
            millis(samples[200]),
            millis(samples[380]),
            millis(samples[399]),
            screen.read(cx).models_built() - built
        );
    })
}

fn bigrams(scope: &Scope, window: Window, trigram: bool) -> Query {
    Query::Bigrams { scope: scope.clone(), window, limit: 5000, trigram }
}

/// The built-in layout against itself, which reads as much as any other.
fn comparison(scope: &Scope, window: Window) -> Query {
    let (source, target) = ("qwerty".to_owned(), "qwerty".to_owned());
    Query::Comparison { scope: scope.clone(), window, source, target, fingers: Vec::new() }
}

/// Times each read of the trend and of the summary by itself, over the
/// whole three years.
async fn reads(ports: &AnalyzePorts) {
    let end = pipette_time::now_ms();
    let window = Window { from_ms: end - 3 * 366 * 86_400_000, to_ms: end };
    let scope = Scope { uid: seed::UID.to_owned(), device: DeviceScope::Own, filters: Filters::default() };
    let uid = || seed::UID.to_owned();
    let month = Window { from_ms: end - 30 * 86_400_000, to_ms: end };
    let queries = [
        ("read: minutes", Query::Minutes { scope: scope.clone(), window }),
        ("read: backspaces", Query::Backspaces { scope: scope.clone(), window }),
        ("read: peaks", Query::Peaks { scope: scope.clone(), window }),
        ("read: daily totals", Query::Daily { scope: scope.clone() }),
        ("read: bigrams of 30 days", bigrams(&scope, month, false)),
        ("read: bigrams", bigrams(&scope, window, false)),
        ("read: trigrams", bigrams(&scope, window, true)),
        ("read: layer usage", Query::LayerUsage { scope: scope.clone(), window }),
        ("read: matrix cells by day", Query::MatrixDays { scope: scope.clone(), window }),
        ("read: comparison", comparison(&scope, window)),
        ("read: rollover", Query::Rollover { scope: scope.clone(), window }),
        ("read: durations", Query::DurationCells { scope: scope.clone(), window }),
        ("read: matrix cells", Query::MatrixCells { scope: scope.clone(), window }),
        ("read: heat of a layer", Query::LayerHeat { scope, window, layer: 0 }),
        ("read: sessions", Query::Sessions { uid: uid(), device: DeviceScope::Own, window }),
        ("read: app usage", Query::AppUsage { uid: uid(), device: DeviceScope::Own, window }),
        ("read: WPM by app", Query::WpmByApp { uid: uid(), device: DeviceScope::Own, window }),
    ];
    // Twice, for what the first read of a page costs.
    for (name, query) in queries.iter().cloned().chain(queries.iter().cloned()) {
        let started = Instant::now();
        let answer = ports.services.query(query).await;
        let failed = answer.err().unwrap_or_default();
        println!("{name:<34} {:>8.1} ms {failed}", millis(started.elapsed()));
    }
}

type Step = Box<dyn FnOnce(&mut Frame, &mut App, &Entity<AnalyzeScreen>)>;

fn tab(tab: AnalysisTab) -> Step {
    Box::new(move |window, cx, screen| screen.update(cx, |s, cx| s.show_tab(tab, window, cx)))
}

fn act(act: impl FnOnce(&mut Frame, &mut App) + 'static) -> Step {
    Box::new(move |window, cx, _| act(window, cx))
}

/// The connected keyboard's TAPPING_TERM, for the advisor.
fn connect() -> Step {
    Box::new(|window, cx, screen| {
        let term = ConnectedTappingTerm { term_ms: 200., reported: true };
        screen.update(cx, |s, cx| s.set_connected_term(Some((seed::UID.to_owned(), term)), window, cx));
    })
}

/// What leads from the Summary to the view `shown`.
fn steps(shown: &str) -> Vec<Step> {
    let view = |id, steps| act(choose(id, "down", steps));
    let distribution = || view("analyze-filter-interval-view-mode", 1);
    let section = |steps| view("analyze-filter-interval-distribution-section", steps);
    match shown {
        "wpm" => vec![tab(AnalysisTab::Wpm)],
        "hours" => vec![tab(AnalysisTab::Wpm), view("analyze-filter-wpm-view-mode", 1)],
        "dialog" => vec![act(click("analyze-filter-chip"))],
        "interval" => vec![tab(AnalysisTab::Interval)],
        "histogram" => vec![tab(AnalysisTab::Interval), distribution()],
        "duration" => vec![tab(AnalysisTab::Interval), distribution(), section(1)],
        "tapping" => vec![tab(AnalysisTab::Interval), connect(), distribution(), section(2)],
        "activity" => vec![tab(AnalysisTab::Activity)],
        "sessions" => vec![tab(AnalysisTab::Activity), view("analyze-filter-activity-metric", 2)],
        "calendar" => vec![tab(AnalysisTab::Activity), view("analyze-filter-activity-view", 1)],
        "byapp" => vec![tab(AnalysisTab::ByApp)],
        "heatmap" => vec![tab(AnalysisTab::KeyHeatmap)],
        "bonded" => vec![tab(AnalysisTab::KeyHeatmap), act(click("analyze-keyheatmap-layer-1"))],
        "speed" => vec![tab(AnalysisTab::KeyHeatmap), act(click("analyze-keyheatmap-mode-speed"))],
        "ergonomics" => vec![tab(AnalysisTab::Ergonomics)],
        "learning" => {
            vec![tab(AnalysisTab::Ergonomics), view("analyze-filter-ergonomics-view-mode", 1)]
        }
        "bigrams" => vec![tab(AnalysisTab::Bigrams)],
        "trigram" => vec![tab(AnalysisTab::Bigrams), act(click("analyze-bigrams-gram-toggle-3"))],
        "layer" => vec![tab(AnalysisTab::Layer)],
        "store" => vec![
            act(click("analyze-filter-store-toggle")),
            act(click("analyze-filter-store-save-input")),
            act(|window, cx| window.input("Work week", cx)),
            act(click("analyze-filter-store-save-submit")),
        ],
        "export" => vec![
            act(click("analyze-filter-store-toggle")),
            act(click("analyze-filter-store-export-current-csv")),
        ],
        "fingers" => vec![tab(AnalysisTab::Ergonomics), act(click("analyze-finger-assignment-open"))],
        "popover" => vec![
            tab(AnalysisTab::Ergonomics),
            act(click("analyze-finger-assignment-open")),
            act(|window, cx| {
                window.render_frame(cx);
                window.click_at("analyze-finger-board", point(px(80.), px(80.)), cx);
            }),
        ],
        "split" => vec![tab(AnalysisTab::Wpm), act(click("analyze-split-toggle"))],
        "comparison" => {
            vec![tab(AnalysisTab::LayoutComparison), view("analyze-layout-comparison-target-select", 1)]
        }
        _ => Vec::new(),
    }
}

async fn bench(ports: AnalyzePorts, cx: &mut AsyncApp) -> gpui_kit::Result<()> {
    reads(&ports).await;
    let started = Instant::now();
    let shown = cx.update(|cx| open(ports, cx)).await?;
    settle(&shown.1, cx).await?;
    let ready = started.elapsed();
    let drawn = shown.0.update(cx, |_, window, cx| frame(window, cx))?;
    println!("{:<34} ready in {:>8.1} ms   frame {:>6.2} ms", "open (summary)", millis(ready), millis(drawn));
    cx.background_executor().timer(Duration::from_millis(500)).await;
    timed("tab: WPM", &shown, cx, click("analyze-tab-wpm")).await?;
    sweep("pointer over the trend", &shown, cx)?;
    timed("tab: Summary", &shown, cx, click("analyze-tab-summary")).await?;
    timed("tab: WPM again", &shown, cx, click("analyze-tab-wpm")).await?;
    timed("filter: time of day", &shown, cx, choose("analyze-filter-wpm-view-mode", "down", 1)).await?;
    sweep("pointer over the hours", &shown, cx)?;
    timed("filter: time series", &shown, cx, choose("analyze-filter-wpm-view-mode", "up", 1)).await?;
    // Saving the dialog as it is: every query is held already.
    shown.0.update(cx, |_, window, cx| click("analyze-filter-chip")(window, cx))?;
    cx.background_executor().timer(Duration::from_millis(500)).await;
    timed("dialog: save unchanged", &shown, cx, click("analyze-filter-modal-apply")).await?;
    timed("filter: 1 min granularity", &shown, cx, choose("analyze-filter-granularity", "down", 1)).await?;
    sweep("pointer, 1 min buckets", &shown, cx)?;
    // What the steps above include: the driver draws everything anew.
    let full = shown.0.update(cx, |_, window, cx| {
        let started = Instant::now();
        window.render_frame(cx);
        started.elapsed()
    })?;
    println!("{:<34} {:>6.2} ms", "full redraw, 1 min buckets", millis(full));
    timed("filter: auto granularity", &shown, cx, choose("analyze-filter-granularity", "up", 1)).await?;
    timed("tab: Summary", &shown, cx, click("analyze-tab-summary")).await?;
    timed("tab: Interval", &shown, cx, click("analyze-tab-interval")).await?;
    sweep("pointer over the quartiles", &shown, cx)?;
    timed("filter: distribution", &shown, cx, choose("analyze-filter-interval-view-mode", "down", 1)).await?;
    timed("tab: Activity", &shown, cx, click("analyze-tab-activity")).await?;
    sweep("pointer over the grid", &shown, cx)?;
    timed("filter: calendar", &shown, cx, choose("analyze-filter-activity-view", "down", 1)).await?;
    timed("tab: By App", &shown, cx, click("analyze-tab-byApp")).await?;
    timed("tab: Heatmap", &shown, cx, click("analyze-tab-keyHeatmap")).await?;
    sweep("pointer over the keyboard", &shown, cx)?;
    timed("heatmap: second layer", &shown, cx, click("analyze-keyheatmap-layer-1")).await?;
    timed("heatmap: speed", &shown, cx, click("analyze-keyheatmap-mode-speed")).await?;
    timed("heatmap: duration", &shown, cx, click("analyze-keyheatmap-mode-duration")).await?;
    timed("tab: Ergonomics", &shown, cx, click("analyze-tab-ergonomics")).await?;
    sweep("pointer over the finger bars", &shown, cx)?;
    let learning = choose("analyze-filter-ergonomics-view-mode", "down", 1);
    timed("ergonomics: learning", &shown, cx, learning).await?;
    timed("tab: Bigrams", &shown, cx, click("analyze-tab-bigrams")).await?;
    sweep("pointer over the tables", &shown, cx)?;
    timed("bigrams: sort", &shown, cx, click("analyze-bigrams-top-sort-avgIki")).await?;
    timed("bigrams: triples", &shown, cx, click("analyze-bigrams-gram-toggle-3")).await?;
    timed("tab: Layer", &shown, cx, click("analyze-tab-layer")).await?;
    timed("tab: Layout Comparison", &shown, cx, click("analyze-tab-layoutComparison")).await?;
    let target = choose("analyze-layout-comparison-target-select", "down", 1);
    timed("comparison: a target", &shown, cx, target).await?;
    sweep("pointer over the comparison", &shown, cx)?;
    Ok(())
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mode = args.next().unwrap_or_else(|| "wpm".to_owned());
    let Some(user_data) = args.next().map(PathBuf::from) else {
        eprintln!("give the mode and a data directory");
        std::process::exit(2);
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(err) => {
            eprintln!("no runtime: {err}");
            std::process::exit(1);
        }
    };
    if mode == "seed" {
        if let Err(err) = write_data(&runtime, &user_data) {
            eprintln!("the data could not be written: {err}");
            std::process::exit(1);
        }
        return;
    }
    let ports = ports(&runtime, &user_data);
    gpui_kit::application().with_assets(Assets).with_quit_mode(QuitMode::Explicit).run(move |cx| {
        app::init(cx);
        let shown = mode.strip_prefix("dark-").unwrap_or(&mode).to_owned();
        let dark = mode.starts_with("dark-");
        theme::set_selection(if dark { ThemeSelection::Dark } else { ThemeSelection::Light }, cx);
        if shown == "bench" {
            cx.spawn(async move |cx| {
                let result = bench(ports, cx).await;
                cx.update(|cx| cx.quit());
                result
            })
            .detach_and_log_err(cx);
            return;
        }
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let opened = open(ports, cx);
        cx.spawn(async move |cx| {
            let (window, screen) = opened.await?;
            settle(&screen, cx).await?;
            for step in steps(&shown) {
                window.update(cx, |_, window, cx| step(window, cx, &screen))?;
                settle(&screen, cx).await?;
            }
            let done: gpui_kit::Result<()> = Ok(());
            done
        })
        .detach_and_log_err(cx);
    });
}
