// SPDX-License-Identifier: GPL-2.0-or-later
//! The Analyze screen in a headless window over stand-in services: fixed
//! rows, a record of the queries asked and of the settings written.

#![allow(dead_code)] // each test uses a part of it

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use gpui_kit::base::Root;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    App, AppContext as _, ElementId, Entity, TestAppContext, VisualTestContext, Window, WindowHandle, px,
    size,
};
use pipette_analyze::bigram::BigramEntry;
use pipette_analyze::ergonomics::HeatCell;
use pipette_analyze::labels::DeviceInfos;
use pipette_analyze::layout_comparison::TargetResult;
use pipette_analyze::snapshot::KeymapSnapshot;
use pipette_js_json::Value;
use pipette_session::{
    AnalyzeUpdate, KeyboardFiles, ManualClock, NewFileDefaults, SettingsChange, SettingsText, WriteOutcome,
    patch_settings_file,
};
use pipette_stats::LocalZone;
use pipette_stats::locale::Locale;
use pipette_typing_analytics::bigram_aggregate::DurationTotal;
use pipette_typing_analytics_db::{
    BksMinuteRow, DailySummary, KeyboardSummary, LayerUsageRow, MatrixCellDailyRow, MatrixCellRow,
    MinuteStatsRow, NamedTotals, PeakRecords, RemoteDeviceInfo, RolloverMinuteRow, SessionRow,
};
use pipette_ui::analyze::{
    AnalyzePage, AnalyzePorts, AnalyzeScreen, AnalyzeServices, AnalyzeSettings, Answer, ConditionChange,
    ConditionError, Data, Query, SavedCondition, SavedConditions, StoredSettings,
};
use tokio::sync::oneshot;

/// 2026-10-19 02:49 UTC.
pub const NOW: u64 = 1_792_378_140_000;
const DAY: f64 = 86_400_000.0;

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn json(text: &str) -> Value {
    pipette_js_json::parse(text).expect("json")
}

fn keyboard(uid: &str, name: &str) -> KeyboardSummary {
    KeyboardSummary { uid: uid.into(), product_name: name.into(), vendor_id: 1., product_id: 2. }
}

fn day(date: &str, keystrokes: f64, active_ms: f64) -> DailySummary {
    DailySummary { date: Some(date.into()), keystrokes, active_ms }
}

fn minute(ago_ms: f64, keystrokes: f64) -> MinuteStatsRow {
    let at = ((NOW as f64 - ago_ms) / 60_000.0).floor() * 60_000.0;
    MinuteStatsRow {
        minute_ms: at,
        keystrokes,
        active_ms: 60_000.0,
        interval_min_ms: None,
        interval_p25_ms: None,
        interval_p50_ms: None,
        interval_p75_ms: None,
        interval_max_ms: None,
        poll_p50_ms: None,
        poll_p95_ms: None,
    }
}

/// Two layers of one row: a mod-tap key and a letter.
const KEYMAP: &str = r#"{"uid":"kb1","productName":"Board One","savedAt":1,"layers":2,"matrix":{"rows":1,"cols":2},
"keymap":[[["LSFT_T(KC_A)","KC_B"]],[["KC_C","KC_D"]]],
"layout":{"keys":[{"x":0,"y":0,"row":0,"col":0},{"x":1,"y":0,"row":0,"col":1}]}}"#;

/// The rows of the keyboard `uid`: the second one types half as much.
/// Two pairs, or one triple.
fn ngrams(trigram: bool) -> Vec<BigramEntry> {
    let entry = |id: &str, count: f64, avg: f64| BigramEntry {
        ngram_id: id.into(),
        count,
        hist: [0., 0., 0., count, 0., 0., 0., 0.],
        avg_iki: Some(avg),
        sd: Some(20.),
        overlap_count: Some(1.),
        overlap_n: Some(4.),
    };
    if trigram {
        vec![entry("5_5_5", 30., 150.)]
    } else {
        // Mod-tap A to B (two keys), and B twice.
        vec![entry("8708_5", 40., 180.), entry("5_5", 10., 120.)]
    }
}

fn target(id: &str, left: f64) -> TargetResult {
    let shares = |pairs: &[(&str, f64)]| pairs.iter().map(|&(k, v)| (k.to_owned(), v)).collect();
    TargetResult {
        layout_id: id.into(),
        total_events: 100.,
        skipped_events: 0.,
        skip_rate: if id == "colemak-id" { 0.1 } else { 0. },
        finger_load: Some(shares(&[("left-pinky", left), ("right-pinky", 1. - left)])),
        hand_balance: Some((left, 1. - left)),
        row_dist: Some(shares(&[("home", 1.)])),
        home_row_stay: Some(1.),
        cell_counts: shares(&[("0,0", 100. * left), ("0,1", 100. * (1. - left))]),
    }
}

fn answer(query: &Query, analyze: Option<Value>, empty: bool, pairs: bool) -> Data {
    let factor = |uid: &str| if uid == "kb2" { 0.5 } else { 1. };
    match query {
        Query::Keyboards => Data::Keyboards(vec![keyboard("kb1", "Board One"), keyboard("kb2", "Board Two")]),
        Query::Settings { .. } => {
            let layer_names = vec!["Base".into()];
            Data::Settings(StoredSettings { analyze, results: Vec::new(), layer_names })
        }
        Query::Devices { .. } => Data::Devices(DeviceInfos {
            own: Some(RemoteDeviceInfo {
                machine_hash: "aaaaaaaaaaaa".into(),
                os_platform: "linux".into(),
                os_release: "6.1".into(),
            }),
            remotes: vec![RemoteDeviceInfo {
                machine_hash: "bbbbbbbbbbbb".into(),
                os_platform: "win32".into(),
                os_release: "10".into(),
            }],
        }),
        Query::Snapshots { .. } => Data::Snapshots(Vec::new()),
        Query::Snapshot { .. } => Data::Snapshot(KeymapSnapshot::from_value(&json(KEYMAP)).map(Box::new)),
        Query::Apps { .. } => Data::Names(vec!["Code".into(), "Slack".into()]),
        Query::TypingTests { .. } => Data::Names(Vec::new()),
        Query::Runs { .. } => Data::Runs(Vec::new()),
        Query::Daily { scope } if !empty => Data::Daily(vec![
            day("2026-10-18", 2000. * factor(&scope.uid), 300_000.),
            day("2026-10-19", 3384. * factor(&scope.uid), 540_000.),
        ]),
        Query::Daily { .. } => Data::Daily(Vec::new()),
        Query::Minutes { scope, .. } if !empty => Data::Minutes(vec![
            minute(3. * DAY, 250. * factor(&scope.uid)),
            minute(2. * DAY, 300. * factor(&scope.uid)),
            minute(DAY, 350. * factor(&scope.uid)),
        ]),
        Query::Minutes { .. } => Data::Minutes(Vec::new()),
        Query::Backspaces { .. } if !empty => {
            Data::Backspaces(vec![BksMinuteRow { minute_ms: minute(DAY, 1.).minute_ms, backspace_count: 7. }])
        }
        Query::Backspaces { .. } => Data::Backspaces(Vec::new()),
        Query::Peaks { .. } => Data::Peaks(PeakRecords {
            peak_wpm: None,
            lowest_wpm: None,
            peak_keystrokes_per_min: None,
            peak_keystrokes_per_day: None,
            longest_session: None,
        }),
        Query::Bigrams { trigram, .. } => {
            let entries = if pairs { ngrams(*trigram) } else { Vec::new() };
            Data::Bigrams { entries, truncated: false }
        }
        Query::LayerUsage { .. } => Data::LayerUsage(vec![
            LayerUsageRow { layer: 0., keystrokes: 300. },
            LayerUsageRow { layer: 1., keystrokes: 100. },
        ]),
        Query::MatrixDays { .. } => Data::MatrixDays(
            [21., 14., 7., 1.]
                .map(|ago| MatrixCellDailyRow {
                    day_ms: NOW as f64 - ago * DAY,
                    layer: 0.,
                    row: 0.,
                    col: 0.,
                    count: 1200.,
                    tap: 1200.,
                    hold: 0.,
                })
                .to_vec(),
        ),
        Query::KeyLabels => Data::KeyLabels(vec![("colemak-id".into(), "Colemak".into())]),
        Query::Comparison { source, target: to, .. } => {
            Data::Comparison(vec![target(source, 0.6), target(to, 0.4)])
        }
        Query::Rollover { .. } => {
            Data::Rollover(vec![RolloverMinuteRow { minute_ts: minute(DAY, 1.).minute_ms, oc: 3., on: 10. }])
        }
        Query::DurationCells { .. } => Data::DurationCells(vec![DurationTotal {
            row: 0.,
            col: 0.,
            layer: 0.,
            hist: [0., 0., 0., 400., 0., 0., 0., 0.],
            count: 400.,
            sum: 48_000.,
            sum_sq: 5_800_000.,
        }]),
        Query::MatrixCells { .. } => Data::MatrixCells(vec![MatrixCellRow {
            layer: 0.,
            row: 0.,
            col: 0.,
            count: 400.,
            tap: 380.,
            hold: 20.,
        }]),
        Query::LayerHeat { layer, .. } => {
            let count = f64::from(10 * (layer + 1));
            let cell = HeatCell { total: count, tap: 0., hold: 0. };
            Data::LayerHeat([("0,1".to_owned(), cell)].into_iter().collect())
        }
        Query::Sessions { .. } => Data::Sessions(vec![SessionRow {
            id: "s".into(),
            start_ms: NOW as f64 - DAY,
            end_ms: NOW as f64 - DAY + 600_000.,
        }]),
        Query::AppUsage { .. } | Query::WpmByApp { .. } if !empty => Data::Totals(vec![
            NamedTotals { name: "Code".into(), keystrokes: 750., active_ms: 120_000. },
            NamedTotals { name: "Slack".into(), keystrokes: 250., active_ms: 60_000. },
        ]),
        Query::AppUsage { .. } | Query::WpmByApp { .. } => Data::Totals(Vec::new()),
    }
}

/// An answer held back: its query and what sends it.
pub type Held = (Query, oneshot::Sender<Result<Data, String>>);

#[derive(Default)]
pub struct Stub {
    pub asked: Mutex<Vec<Query>>,
    /// While set, answers wait for [`Stub::release`].
    pub hold: Mutex<bool>,
    pub held: Mutex<Vec<Held>>,
    /// Queries answered with an error.
    pub failing: Mutex<bool>,
    pub empty: Mutex<bool>,
    /// Whether key pairs were recorded.
    pub pairs: Mutex<bool>,
    pub analyze: Mutex<Option<Value>>,
    pub written: Mutex<Vec<String>>,
    /// The saved conditions and their texts.
    pub conditions: Mutex<Vec<(SavedCondition, String)>>,
    pub changes: Mutex<Vec<ConditionChange>>,
    /// While set, every change of the saved conditions fails with it.
    pub refusal: Mutex<Option<ConditionError>>,
}

impl Stub {
    fn answer(&self, query: &Query) -> Result<Data, String> {
        if *lock(&self.failing) && matches!(query, Query::Daily { .. }) {
            return Err("the cache is broken".into());
        }
        let (empty, pairs) = (*lock(&self.empty), *lock(&self.pairs));
        Ok(answer(query, lock(&self.analyze).clone(), empty, pairs))
    }

    /// Answers the held queries that `which` picks.
    pub fn release(&self, which: impl Fn(&Query) -> bool) {
        let held = std::mem::take(&mut *lock(&self.held));
        for (query, send) in held {
            if which(&query) {
                drop(send.send(self.answer(&query)));
            } else {
                lock(&self.held).push((query, send));
            }
        }
    }

    pub fn asked(&self, pick: impl Fn(&Query) -> bool) -> usize {
        lock(&self.asked).iter().filter(|q| pick(q)).count()
    }

    pub fn last_written(&self) -> Value {
        json(lock(&self.written).last().expect("a write"))
    }
}

impl AnalyzeServices for Stub {
    fn query(&self, query: Query) -> Answer<Result<Data, String>> {
        lock(&self.asked).push(query.clone());
        if *lock(&self.hold) {
            let (send, receive) = oneshot::channel();
            lock(&self.held).push((query, send));
            return Box::pin(async move { receive.await.unwrap_or_else(|_| Err("dropped".into())) });
        }
        let answer = self.answer(&query);
        Box::pin(async move { answer })
    }

    fn sync(&self, _: String) -> Answer<bool> {
        Box::pin(async { true })
    }
}

impl SavedConditions for Stub {
    fn list(&self, _: String) -> Answer<Result<Vec<SavedCondition>, ConditionError>> {
        let list = lock(&self.conditions).iter().map(|(entry, _)| entry.clone()).collect();
        Box::pin(async move { Ok(list) })
    }

    fn load(&self, _: String, id: String) -> Answer<Result<String, ConditionError>> {
        let found = lock(&self.conditions).iter().find(|(entry, _)| entry.id == id).map(|(_, j)| j.clone());
        Box::pin(async move { found.ok_or(ConditionError::Failed) })
    }

    fn change(&self, _: String, change: ConditionChange) -> Answer<Result<(), ConditionError>> {
        lock(&self.changes).push(change.clone());
        if let Some(refusal) = *lock(&self.refusal) {
            return Box::pin(async move { Err(refusal) });
        }
        let mut list = lock(&self.conditions);
        match change {
            ConditionChange::Save { json, label, summary, replace } => {
                list.retain(|(entry, _)| Some(&entry.id) != replace.as_ref());
                let id = format!("saved-{}", lock(&self.changes).len());
                let saved_at = "2026-10-19T02:49:00.000Z".to_owned();
                list.insert(0, (SavedCondition { id, label, summary, saved_at, link: None }, json));
            }
            ConditionChange::Rename { id, label } => {
                for (entry, _) in list.iter_mut().filter(|(entry, _)| entry.id == id) {
                    entry.label.clone_from(&label);
                }
            }
            ConditionChange::Delete { id } => list.retain(|(entry, _)| entry.id != id),
        }
        Box::pin(async { Ok(()) })
    }
}

/// One settings file in memory.
struct File(Mutex<Option<String>>);

impl KeyboardFiles for File {
    fn read_settings(&self, _: &str) -> Result<SettingsText, String> {
        Ok(SettingsText { content: lock(&self.0).clone(), etag: String::new() })
    }

    fn write_settings(&self, _: &str, content: &str, _: &str) -> Result<WriteOutcome, String> {
        *lock(&self.0) = Some(content.to_owned());
        Ok(WriteOutcome::Written)
    }

    fn ensure_dir(&self, _: &str) -> Result<(), String> {
        Ok(())
    }

    fn name_if_missing(&self, _: &str, _: &str) {}
}

impl AnalyzeSettings for Stub {
    /// Writes as the session does, over the `analyze` the stub holds.
    fn change(&self, uid: &str, update: AnalyzeUpdate) {
        let mut stored = json(r#"{"_rev":1,"keyboardLayout":"qwerty","autoAdvance":true,"layerNames":[]}"#);
        if let (Value::Object(o), Some(analyze)) = (&mut stored, lock(&self.analyze).clone()) {
            o.insert("analyze", analyze);
        }
        let file = File(Mutex::new(Some(pipette_js_json::stringify(&stored))));
        let defaults = NewFileDefaults { keyboard_layout: None, auto_advance: None };
        patch_settings_file(&file, uid, &SettingsChange::Analyze(update), &defaults, NOW)
            .expect("a valid change");
        let written = json(&lock(&file.0).clone().expect("written"));
        let analyze = written.as_object().and_then(|o| o.get("analyze")).cloned();
        if let Some(analyze) = &analyze {
            lock(&self.written).push(pipette_js_json::stringify(analyze));
        }
        *lock(&self.analyze) = analyze;
    }
}

pub struct Fixture {
    pub window: WindowHandle<Root>,
    /// The pane, or the page's first one.
    pub screen: Entity<AnalyzeScreen>,
    pub stub: Arc<Stub>,
}

fn ports(cx: &mut TestAppContext, stub: Stub) -> (Arc<Stub>, AnalyzePorts) {
    cx.update(pipette_ui::app::init);
    let stub = Arc::new(stub);
    let ports = AnalyzePorts {
        services: Arc::clone(&stub) as Arc<dyn AnalyzeServices>,
        settings: Arc::clone(&stub) as Arc<dyn AnalyzeSettings>,
        conditions: Arc::clone(&stub) as Arc<dyn SavedConditions>,
        clock: Arc::new(ManualClock::new(NOW)),
        zone: LocalZone::utc(),
        locale: Locale::from_tag("en-US"),
    };
    (stub, ports)
}

pub fn open_with(cx: &mut TestAppContext, stub: Stub) -> Fixture {
    let (stub, ports) = ports(cx, stub);
    let mut screen = None;
    let window = cx.open_window(size(px(1440.), px(1024.)), |window, cx| {
        let view = cx.new(|cx| AnalyzeScreen::new(None, ports, window, cx));
        screen = Some(view.clone());
        Root::new(view, window, cx)
    });
    let fixture = Fixture { window, screen: screen.expect("built"), stub };
    VisualTestContext::from_window(window.into(), cx).update(|window, _| window.activate_window());
    fixture.frame(cx);
    fixture
}

pub fn open(cx: &mut TestAppContext) -> Fixture {
    open_with(cx, Stub::default())
}

/// The whole page, with its footer.
pub fn open_page(cx: &mut TestAppContext, stub: Stub) -> (Fixture, Entity<AnalyzePage>) {
    let (stub, ports) = ports(cx, stub);
    let mut page = None;
    let window = cx.open_window(size(px(1440.), px(1024.)), |window, cx| {
        let view = cx.new(|cx| AnalyzePage::new(None, ports, window, cx));
        page = Some(view.clone());
        Root::new(view, window, cx)
    });
    let page = page.expect("built");
    let screen = cx.update(|cx| page.read(cx).first_pane().clone());
    let fixture = Fixture { window, screen, stub };
    VisualTestContext::from_window(window.into(), cx).update(|window, _| window.activate_window());
    fixture.frame(cx);
    (fixture, page)
}

impl Fixture {
    pub fn with<R>(&self, cx: &mut TestAppContext, act: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        let result = cx.update_window(self.window.into(), |_, window, cx| act(window, cx)).expect("open");
        cx.run_until_parked();
        result
    }

    pub fn frame(&self, cx: &mut TestAppContext) {
        cx.run_until_parked();
        self.with(cx, |window, cx| window.render_frame(cx));
        self.with(cx, |window, cx| window.render_frame(cx));
    }

    pub fn exists(&self, cx: &mut TestAppContext, id: impl Into<ElementId>) -> bool {
        let id = id.into();
        self.with(cx, |window, _| window.try_find(id).is_some())
    }

    pub fn label(&self, cx: &mut TestAppContext, id: impl Into<ElementId>) -> String {
        let id = id.into();
        self.with(cx, |window, _| window.find(id).label().unwrap_or_default().to_owned())
    }

    pub fn click(&self, cx: &mut TestAppContext, id: impl Into<ElementId>) {
        let id = id.into();
        self.with(cx, |window, cx| window.click(id, cx));
        self.frame(cx);
    }

    pub fn hover(&self, cx: &mut TestAppContext, id: impl Into<ElementId>) {
        let id = id.into();
        self.with(cx, |window, cx| window.hover(id, cx));
        self.frame(cx);
    }

    /// Picks the option at `down` steps below the current one of a select.
    pub fn choose(&self, cx: &mut TestAppContext, id: &'static str, keys: &[&'static str]) {
        self.click(cx, id);
        for key in keys {
            self.with(cx, |window, cx| window.press(key, cx));
            self.frame(cx);
        }
    }
}
