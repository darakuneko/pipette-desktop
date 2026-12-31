// SPDX-License-Identifier: GPL-2.0-or-later
//! The Analyze screen: one pane with its keyboard, tabs, filters and view.
//!
//! Every change runs [`AnalyzeScreen::refresh`], which takes the answers that
//! came, sends the queries the screen still lacks and, once a view has all of
//! its rows, builds it off the window's thread.

use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{
    AppContext as _, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, StyleRefinement, Styled as _, Subscription, Task, TestSupportExt as _, Window, div,
};
use pipette_analyze::color::Theme;
use pipette_analyze::filters::{AnalysisTab, AnalyzeFilters, pane_prefs, snapshot_applies};
use pipette_analyze::labels::{
    DeviceInfos, FilterConditionInput, filter_condition_labels, run_label, run_label_map,
};
use pipette_analyze::snapshot::MAX_SNAPSHOT_LAYERS;
use pipette_analyze::streak::{GoalPair, GoalSettings, to_local_date, to_local_month};
use pipette_analyze::tapping_term::{ConnectedTappingTerm, tap_hold_position_keys};
use pipette_js_json::{Object, Value};
use pipette_keycodes::KeycodeTable;
use pipette_session::AnalyzeUpdate;
use pipette_typing_analytics_db::KeyboardSummary;

use super::bigrams::BigramSorts;
use super::chart::{ChartTip, color_theme};
use super::filter_modal::{Draft, FilterModal, ModalEvent};
use super::header::{HeaderEvent, HeaderState, HeaderView};
use super::model::{self, Format, Input, Model, Rows};
use super::pane::{Content, PaneEvent, PaneView};
use super::ports::{AnalyzePorts, Data, Query, StoredSettings};
use super::queries::Queries;
use super::state::PaneState;
use crate::components::cached_view;
use crate::i18n::catalog;
use crate::metrics::space;

/// How long a sync that succeeded counts for a keyboard.
const SYNC_AGAIN_AFTER_MS: u64 = 5 * 60_000;
/// How often the local date is read again.
const CLOCK: Duration = Duration::from_secs(60);

pub enum AnalyzeEvent {
    /// The shown keyboard changed.
    Keyboard(Option<String>),
}

pub struct AnalyzeScreen {
    ports: AnalyzePorts,
    format: Format,
    state: PaneState,
    queries: Queries,
    header: Entity<HeaderView>,
    pane: Entity<PaneView>,
    tip: Entity<ChartTip>,
    modal: Option<(Entity<FilterModal>, Subscription)>,
    /// The keyboard to show once the list has it.
    wanted_uid: Option<String>,
    /// The filters saved for a keyboard that is still being read.
    staged: Option<Draft>,
    /// The settings and snapshot answers already taken into the state.
    restored: Option<Arc<Data>>,
    snapshots_taken: Option<Arc<Data>>,
    /// The series switched off in a legend.
    hidden: BTreeSet<String>,
    /// The orders picked in the Bigrams tables.
    sorts: BigramSorts,
    built: Option<(Input, Arc<Model>)>,
    builds: usize,
    building: Option<(Input, Task<()>)>,
    syncing: Option<(String, Task<()>)>,
    /// When each keyboard last synced.
    synced: HashMap<String, u64>,
    today: String,
    /// The theme the shown ramps were computed for.
    theme: Theme,
    /// The connected keyboard and its TAPPING_TERM.
    connected: Option<(String, ConnectedTappingTerm)>,
    _clock: Task<()>,
    _events: [Subscription; 2],
}

impl EventEmitter<AnalyzeEvent> for AnalyzeScreen {}

/// The patch of `analyze` that saves `filters`, made from the stored one.
fn filters_patch(filters: &AnalyzeFilters, analyze: Option<&Value>, month: &str) -> Option<Value> {
    let stored = analyze.and_then(Value::as_object).and_then(|o| o.get("filters"));
    let mut patch = Object::new();
    patch.insert("filters", filters.write_back(stored, month)?);
    Some(patch.into())
}

/// `analyze` with the fields of `patch`, as a write merges them.
fn merged(analyze: Option<&Value>, patch: &Value) -> Value {
    let mut out = analyze.and_then(Value::as_object).cloned().unwrap_or_default();
    if let Some(fields) = patch.as_object() {
        for (key, value) in fields.iter() {
            out.insert(key.clone(), value.clone());
        }
    }
    out.into()
}

fn settings_query(uid: &str) -> Query {
    Query::Settings { uid: uid.to_owned() }
}

/// What a tab says while its rows are read.
fn loading_key(tab: AnalysisTab) -> &'static str {
    match tab {
        AnalysisTab::Bigrams => "analyze.bigrams.loading",
        AnalysisTab::LayoutComparison => "analyze.layoutComparison.loading",
        _ => "common.loading",
    }
}

impl AnalyzeScreen {
    /// The screen on `uid`'s data, or else on the first keyboard with data.
    pub fn new(
        uid: Option<String>,
        ports: AnalyzePorts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let tip = cx.new(|_| ChartTip::default());
        let header = cx.new(|_| HeaderView::new());
        let pane = cx.new(|cx| PaneView::new(tip.clone(), ports.zone.clone(), window, cx));
        let events = [
            cx.subscribe_in(&header, window, Self::on_header),
            cx.subscribe_in(&pane, window, Self::on_pane),
        ];
        let format = Format {
            catalog: catalog(cx).clone(),
            zone: ports.zone.clone(),
            locale: ports.locale,
            table: Arc::new(KeycodeTable::default()),
        };
        let clock = cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(CLOCK).await;
                let Ok(()) = this.update_in(cx, |this, window, cx| {
                    if this.local_date() != this.today {
                        this.refresh(window, cx);
                    }
                }) else {
                    return;
                };
            }
        });
        let now = ports.clock.now_ms() as f64;
        let mut this = Self {
            format,
            state: PaneState::new(now),
            queries: Queries::default(),
            header,
            pane,
            tip,
            modal: None,
            wanted_uid: uid,
            staged: None,
            restored: None,
            snapshots_taken: None,
            hidden: BTreeSet::new(),
            sorts: BigramSorts::default(),
            built: None,
            builds: 0,
            building: None,
            syncing: None,
            synced: HashMap::new(),
            today: to_local_date(&ports.zone, now),
            theme: color_theme(cx),
            connected: None,
            _clock: clock,
            _events: events,
            ports,
        };
        this.refresh(window, cx);
        this
    }

    pub fn uid(&self) -> Option<&str> {
        self.state.uid.as_deref()
    }

    /// The shown tab, filters and period.
    pub fn state(&self) -> &PaneState {
        &self.state
    }

    /// Whether every read of the shown view has been answered and drawn.
    pub fn is_settled(&self) -> bool {
        self.building.is_none()
            && self.syncing.is_none()
            && self.built.is_some()
            && self.state.queries(&self.format.zone, &self.today).iter().all(|q| !self.queries.is_running(q))
    }

    /// How many views have been built from rows.
    pub fn models_built(&self) -> usize {
        self.builds
    }

    /// Shows the keyboard `uid`.
    pub fn show_keyboard(&mut self, uid: String, window: &mut Window, cx: &mut Context<Self>) {
        self.wanted_uid = Some(uid.clone());
        self.select(Some(uid), window, cx);
        self.refresh(window, cx);
    }

    /// The TAPPING_TERM of the connected keyboard `uid`, which the tapping
    /// term advisor diagnoses; `None` when no keyboard is connected.
    pub fn set_connected_term(
        &mut self,
        connected: Option<(String, ConnectedTappingTerm)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.connected != connected {
            self.connected = connected;
            self.refresh(window, cx);
        }
    }

    pub fn show_tab(&mut self, tab: AnalysisTab, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.tab != tab {
            self.state.tab = tab;
            self.clamp();
            self.refresh(window, cx);
        }
    }

    /// Reads everything again, as after the data changed.
    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.queries.clear();
        self.built = None;
        self.building = None;
        self.refresh(window, cx);
    }

    fn now_ms(&self) -> f64 {
        self.ports.clock.now_ms() as f64
    }

    fn local_date(&self) -> String {
        to_local_date(&self.ports.zone, self.now_ms())
    }

    fn keyboards(&self) -> Option<&[KeyboardSummary]> {
        match self.queries.get(&Query::Keyboards).map(Arc::as_ref) {
            Some(Data::Keyboards(list)) => Some(list),
            _ => None,
        }
    }

    fn stored(&self) -> Option<&StoredSettings> {
        let uid = self.state.uid.as_deref()?;
        match self.queries.get(&settings_query(uid)).map(Arc::as_ref) {
            Some(Data::Settings(stored)) => Some(stored),
            _ => None,
        }
    }

    fn saved_ats(&self) -> Option<&Arc<Data>> {
        let uid = self.state.uid.clone()?;
        self.queries.get(&Query::Snapshots { uid })
    }

    fn clamp(&mut self) {
        let now = self.now_ms();
        let data = self.saved_ats().cloned();
        if let Some(Data::Snapshots(saved_ats)) = data.as_deref() {
            self.state.clamp(saved_ats, now);
        }
    }

    /// Changes the shown keyboard and pulls its data.
    fn select(&mut self, uid: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.uid == uid {
            return;
        }
        self.state.select(uid.clone());
        self.restored = None;
        self.snapshots_taken = None;
        self.built = None;
        self.building = None;
        self.pane.update(cx, |pane, _| pane.forget_goal());
        self.sync(window, cx);
        cx.emit(AnalyzeEvent::Keyboard(uid));
    }

    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.syncing = None;
        let Some(uid) = self.state.uid.clone() else { return };
        let now = self.ports.clock.now_ms();
        if self.synced.get(&uid).is_some_and(|&at| now.saturating_sub(at) < SYNC_AGAIN_AFTER_MS) {
            return;
        }
        let answer = self.ports.services.sync(uid.clone());
        let shown = uid.clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let synced = answer.await;
            this.update_in(cx, |this, window, cx| {
                this.syncing = None;
                if synced {
                    let now = this.ports.clock.now_ms();
                    this.synced.insert(shown, now);
                    this.reload(window, cx);
                } else {
                    this.refresh(window, cx);
                }
            })
            .ok();
        });
        self.syncing = Some((uid, task));
    }

    fn send(&mut self, wanted: &[Query], window: &mut Window, cx: &mut Context<Self>) {
        let services = Arc::clone(&self.ports.services);
        self.queries.ensure(wanted, |query| {
            let answer = services.query(query.clone());
            cx.spawn_in(window, async move |this, cx| {
                let result = answer.await;
                this.update_in(cx, |this, window, cx| {
                    if this.queries.finish(&query, result) {
                        this.refresh(window, cx);
                    }
                })
                .ok();
            })
        });
    }

    /// Takes the answers the state depends on.
    fn take_answers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(list) = self.keyboards() {
            let has = |uid: &str| list.iter().any(|kb| kb.uid == uid);
            if !self.state.uid.as_deref().is_some_and(has) {
                let next = self
                    .wanted_uid
                    .clone()
                    .filter(|uid| has(uid))
                    .or_else(|| list.first().map(|kb| kb.uid.clone()));
                self.select(next, window, cx);
            }
        }
        let Some(uid) = self.state.uid.clone() else { return };
        let settings = self.queries.get(&settings_query(&uid)).cloned();
        if let Some(data) = settings
            && !self.restored.as_ref().is_some_and(|seen| Arc::ptr_eq(seen, &data))
            && let Data::Settings(stored) = data.as_ref()
        {
            let month = to_local_month(&self.format.zone, self.now_ms());
            self.state.restore(stored.analyze.as_ref(), &month);
            self.restored = Some(data);
            if let Some(draft) = self.staged.take_if(|draft| draft.uid.as_deref() == Some(&uid)) {
                self.change_filters(cx, |filters| draft.apply(filters));
            }
        }
        if let Some(data) = self.saved_ats().cloned()
            && !self.snapshots_taken.as_ref().is_some_and(|seen| Arc::ptr_eq(seen, &data))
            && let Data::Snapshots(saved_ats) = data.as_ref()
        {
            let now = self.now_ms();
            self.state.take_snapshots(saved_ats, now);
            self.snapshots_taken = Some(data);
        }
        let window = self.state.range.into();
        let snapshot = self.queries.get(&Query::Snapshot { uid: uid.clone(), window }).map(Arc::as_ref);
        if let Some(Data::Snapshot(snapshot)) = snapshot {
            self.state.tap_hold_keys = snapshot
                .as_deref()
                .is_some_and(|k| !tap_hold_position_keys(&self.format.table, k).is_empty());
            self.state.layers = snapshot.as_deref().map_or(0, |k| k.layers.min(MAX_SNAPSHOT_LAYERS) as u32);
        }
        let analyze = self.stored().and_then(|s| s.analyze.as_ref());
        let assigned = pane_prefs(analyze).finger_assignments;
        let mut fingers: Vec<(String, String)> =
            assigned.into_iter().map(|(pos, finger)| (pos, finger.as_str().to_owned())).collect();
        fingers.sort();
        self.state.fingers = fingers;
        self.state.connected_term =
            self.connected.as_ref().filter(|(connected, _)| *connected == uid).map(|(_, term)| *term);
        let devices = self.queries.get(&Query::Devices { uid }).cloned();
        if let Some(Data::Devices(devices)) = devices.as_deref() {
            let remotes: Vec<&str> = devices.remotes.iter().map(|r| r.machine_hash.as_str()).collect();
            if self.state.prune_devices(&remotes) {
                self.save_filters(cx);
            }
        }
    }

    /// Writes a change of `analyze` and shows it at once. `make` is given the
    /// stored `analyze` and answers the fields to set.
    fn save_analyze(&mut self, make: impl Fn(Option<&Value>) -> Option<Value> + Send + Sync + 'static) {
        let Some(uid) = self.state.uid.clone() else { return };
        if let Some(stored) = self.stored()
            && let Some(patch) = make(stored.analyze.as_ref())
        {
            let analyze = Some(merged(stored.analyze.as_ref(), &patch));
            let changed = StoredSettings { analyze, ..stored.clone() };
            let query = settings_query(&uid);
            self.queries.replace(&query, Data::Settings(changed));
            // The state already holds what was written.
            self.restored = self.queries.get(&query).cloned();
        }
        self.ports.settings.change(&uid, AnalyzeUpdate::new(make));
    }

    fn save_filters(&mut self, cx: &mut Context<Self>) {
        let Some(filters) = self.state.filters.clone() else { return };
        let month = to_local_month(&self.format.zone, self.now_ms());
        self.save_analyze(move |analyze| filters_patch(&filters, analyze, &month));
        cx.notify();
    }

    fn change_filters(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut AnalyzeFilters)) {
        let Some(filters) = &mut self.state.filters else { return };
        let before = filters.clone();
        change(filters);
        if *filters != before {
            self.save_filters(cx);
        }
    }

    fn edit_filters(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut AnalyzeFilters),
    ) {
        self.change_filters(cx, change);
        self.clamp();
        self.refresh(window, cx);
    }

    /// Takes the answers, sends what is missing and shows what there is.
    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.today = self.local_date();
        self.theme = color_theme(cx);
        // Answers held from before may change what is asked for.
        let mut wanted = Vec::new();
        for _ in 0..3 {
            self.take_answers(window, cx);
            let mut next = self.state.queries(&self.format.zone, &self.today);
            // A keyboard is read once its data is synced.
            if self.syncing.is_some() {
                next.truncate(1);
            }
            // The slowest read waits for the others: the database answers
            // one read at a time, and one not yet sent holds nothing up.
            let others_running =
                next.iter().any(|q| !matches!(q, Query::Backspaces { .. }) && self.queries.is_running(q));
            let unsent = |q: &Query| matches!(q, Query::Backspaces { .. }) && !self.queries.has(q);
            let new = next.iter().any(|q| !self.queries.has(q) && !unsent(q));
            if others_running || new {
                next.retain(|q| !unsent(q));
            }
            if next == wanted {
                break;
            }
            wanted = next;
            self.send(&wanted, window, cx);
        }
        let content = self.content(&wanted, window, cx);
        let header = self.header_state();
        self.header.update(cx, |view, cx| view.show(header, cx));
        self.pane.update(cx, |pane, cx| pane.show(content, window, cx));
        cx.notify();
    }

    /// The rows of the view among the answers; `None` while one is missing.
    fn rows(&self, wanted: &[Query]) -> Option<Rows> {
        let mut rows = Rows::default();
        for query in wanted {
            let answer = self.queries.get(query).cloned();
            let slot = match query {
                Query::Settings { .. } => &mut rows.settings,
                Query::Snapshot { .. } => &mut rows.snapshot,
                Query::Daily { .. } => &mut rows.daily,
                Query::Minutes { .. } => &mut rows.minutes,
                Query::Backspaces { .. } => &mut rows.backspaces,
                Query::Peaks { .. } => &mut rows.peaks,
                Query::Bigrams { .. } => &mut rows.bigrams,
                Query::Rollover { .. } => &mut rows.rollover,
                Query::DurationCells { .. } => &mut rows.durations,
                Query::MatrixCells { .. } => &mut rows.matrix,
                Query::Sessions { .. } => &mut rows.sessions,
                Query::AppUsage { .. } => &mut rows.usage,
                Query::WpmByApp { .. } => &mut rows.wpm_by_app,
                Query::LayerUsage { .. } => &mut rows.layer_usage,
                Query::MatrixDays { .. } => &mut rows.matrix_days,
                Query::KeyLabels => &mut rows.key_labels,
                Query::Comparison { .. } => &mut rows.comparison,
                Query::LayerHeat { layer, .. } => {
                    rows.layers.push((*layer, answer?));
                    continue;
                }
                // They name things; the view does not wait for them.
                Query::Keyboards | Query::Devices { .. } | Query::Runs { .. } => continue,
                Query::Snapshots { .. } | Query::Apps { .. } | Query::TypingTests { .. } => continue,
            };
            // A view is drawn without the parts that have a loading state of
            // their own, and again once they are in.
            let later = match query {
                Query::Backspaces { .. } | Query::Peaks { .. } | Query::Rollover { .. } => true,
                Query::AppUsage { .. } | Query::WpmByApp { .. } => true,
                // The typing profile of the Summary.
                Query::Minutes { .. } => self.state.tab == AnalysisTab::Summary,
                // Also the tables of the Bigrams tab, under its toggle.
                Query::Bigrams { .. } => {
                    matches!(self.state.tab, AnalysisTab::Summary | AnalysisTab::Bigrams)
                }
                _ => false,
            };
            if answer.is_none() && !later {
                return None;
            }
            *slot = answer;
        }
        Some(rows)
    }

    fn input(&self, rows: Rows) -> Option<Input> {
        let filters = self.state.filters.as_ref()?;
        let effective = filters.effective(Some(self.state.tab));
        Some(Input {
            tab: self.state.tab,
            rows,
            range: self.state.range,
            today: self.today.clone(),
            wpm: effective.wpm.clone(),
            interval: effective.interval.clone(),
            activity: effective.activity.clone(),
            heatmap: effective.heatmap.clone(),
            ergonomics: effective.ergonomics.clone(),
            bigrams: effective.bigrams.clone(),
            sorts: self.sorts,
            base_layer: effective.layer.base_layer,
            layout_comparison: effective.layout_comparison.clone(),
            section: self.state.section(),
            connected_term: self.state.connected_term,
            app_filtered: !effective.app_scopes.is_empty(),
            typing_test_scopes: effective.typing_test_scopes,
            run_id_scopes: effective.run_id_scopes,
            snapshot_applies: snapshot_applies(&effective.device_scopes),
            hidden: self.hidden.clone(),
            theme: self.theme,
        })
    }

    fn content(&mut self, wanted: &[Query], window: &mut Window, cx: &mut Context<Self>) -> Content {
        let error = wanted.iter().find_map(|q| self.queries.error(q));
        if let Some(error) = error {
            return Content::Error(SharedString::from(error.to_owned()));
        }
        if self.keyboards().is_none() {
            return Content::Loading("analyze.loading.keyboards");
        }
        if self.state.uid.is_none() {
            return Content::SelectKeyboard;
        }
        if self.syncing.is_some() {
            return Content::Loading("analyze.loading.syncing");
        }
        let ready = self.restored.is_some() && self.snapshots_taken.is_some();
        let Some(input) = ready.then(|| self.rows(wanted)).flatten().and_then(|rows| self.input(rows)) else {
            if !ready {
                return Content::Loading("analyze.loading.preparing");
            }
            // The keyboards stay while the counts of another layer or mode
            // are read.
            return match &self.built {
                Some((built, model))
                    if built.tab == AnalysisTab::KeyHeatmap
                        && self.state.tab == built.tab
                        && self.state.range == built.range =>
                {
                    Content::Model(Arc::clone(model))
                }
                _ => Content::Loading(loading_key(self.state.tab)),
            };
        };
        if let Some((built, model)) = &self.built
            && built.same(&input)
        {
            self.building = None;
            return Content::Model(Arc::clone(model));
        }
        if !self.building.as_ref().is_some_and(|(building, _)| building.same(&input)) {
            self.build(input.clone(), window, cx);
        }
        // The view of the same tab stays until the next one is built.
        match &self.built {
            Some((built, model)) if built.tab == input.tab => Content::Model(Arc::clone(model)),
            _ => Content::Loading(loading_key(self.state.tab)),
        }
    }

    fn build(&mut self, input: Input, window: &mut Window, cx: &mut Context<Self>) {
        let (given, format) = (input.clone(), self.format.clone());
        let model = cx.background_executor().spawn(async move { model::build(&given, &format) });
        let task = cx.spawn_in(window, async move |this, cx| {
            let model = model.await;
            this.update_in(cx, |this, window, cx| {
                if let Some((input, _)) = this.building.take() {
                    this.built = Some((input, Arc::new(model)));
                    this.builds += 1;
                    this.refresh(window, cx);
                }
            })
            .ok();
        });
        self.building = Some((input, task));
    }

    fn header_state(&self) -> HeaderState {
        let state = &self.state;
        let effective = state.filters.as_ref().map(|f| f.effective(Some(state.tab)));
        let chip = effective.as_ref().map_or_else(|| AnalyzeFilters::defaults(""), Clone::clone);
        let no_devices = DeviceInfos::default();
        let devices = state.uid.clone().and_then(|uid| self.queries.get(&Query::Devices { uid }));
        let devices = match devices.map(Arc::as_ref) {
            Some(Data::Devices(devices)) => devices,
            _ => &no_devices,
        };
        let name = state.uid.as_deref().and_then(|uid| {
            let kb = self.keyboards()?.iter().find(|kb| kb.uid == uid)?;
            Some(if kb.product_name.is_empty() { kb.uid.as_str() } else { kb.product_name.as_str() })
        });
        let history = run_label_map(&self.format.zone, self.stored().map_or(&[][..], |s| &s.results));
        let first_ms = |run_id: &str| {
            state.queries(&self.format.zone, &self.today).iter().find_map(|query| {
                let Some(Data::Runs(runs)) = self.queries.get(query).map(Arc::as_ref) else { return None };
                runs.iter().find(|r| r.run_id == run_id).map(|r| r.first_ms)
            })
        };
        let run_labels: Vec<String> = chip
            .run_id_scopes
            .iter()
            .map(|id| run_label(&self.format.zone, &history, first_ms(id), id))
            .collect();
        let labels = filter_condition_labels(
            &self.format.catalog,
            &self.format.zone,
            &FilterConditionInput {
                keyboard_name: name,
                device_scope: &pipette_analyze::filters::primary_device_scope(&chip.device_scopes),
                devices,
                filter_dimension: chip.filter_dimension,
                app_scopes: &chip.app_scopes,
                typing_test_scopes: &chip.typing_test_scopes,
                run_labels: &run_labels,
                range: state.range,
            },
        );
        let analyze = self.stored().and_then(|s| s.analyze.as_ref());
        HeaderState {
            selected: state.uid.is_some(),
            tab: state.tab,
            chip: Some(labels),
            busy: state.uid.is_some() && (state.filters.is_none() || self.syncing.is_some()),
            filters: state.filters.clone(),
            show_benchmark: pane_prefs(analyze).show_benchmark,
            section: state.section(),
            sections: state.sections(),
            layouts: match self.queries.get(&Query::KeyLabels).map(Arc::as_ref) {
                Some(Data::KeyLabels(layouts)) => layouts.clone(),
                _ => Vec::new(),
            },
        }
    }

    fn on_header(
        &mut self,
        _: &Entity<HeaderView>,
        event: &HeaderEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match *event {
            HeaderEvent::Tab(tab) => self.show_tab(tab, window, cx),
            HeaderEvent::OpenFilters => self.open_filters(window, cx),
            HeaderEvent::Edit(ref edit) => {
                let edit = Rc::clone(edit);
                self.edit_filters(window, cx, move |filters| edit(filters));
            }
            HeaderEvent::ShowBenchmark(on) => {
                self.save_analyze(move |_| {
                    let mut patch = Object::new();
                    patch.insert("showBenchmark", Value::Bool(on));
                    Some(patch.into())
                });
                self.refresh(window, cx);
            }
        }
    }

    fn on_pane(
        &mut self,
        _: &Entity<PaneView>,
        event: &PaneEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            PaneEvent::ToggleSeries(key) => {
                if !self.hidden.remove(key.as_ref()) {
                    self.hidden.insert(key.to_string());
                }
                self.refresh(window, cx);
            }
            PaneEvent::Sort(sorts) => {
                self.sorts = *sorts;
                self.refresh(window, cx);
            }
            PaneEvent::SaveGoal(goal) => self.save_goal(*goal, window, cx),
            PaneEvent::Edit(edit) => {
                let edit = Rc::clone(edit);
                self.edit_filters(window, cx, move |filters| edit(filters));
            }
        }
    }

    fn save_goal(&mut self, goal: GoalPair, window: &mut Window, cx: &mut Context<Self>) {
        let zone = self.format.zone.clone();
        let now = pipette_time::iso_8601_millis(i64::try_from(self.ports.clock.now_ms()).unwrap_or(i64::MAX));
        self.save_analyze(move |analyze| GoalSettings::patch(analyze, &zone, goal, &now));
        self.refresh(window, cx);
    }

    fn open_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // There is nothing to edit until the keyboard's filters are read.
        if self.state.uid.is_some() && self.state.filters.is_none() {
            return;
        }
        let filters = self.state.filters.clone().unwrap_or_else(|| AnalyzeFilters::defaults(""));
        let draft =
            Draft::new(self.state.uid.clone(), &filters, self.state.snapshot_saved_at, self.state.range);
        let keyboards = self.keyboards().map(<[_]>::to_vec).unwrap_or_default();
        let (services, format, now, tab) =
            (Arc::clone(&self.ports.services), self.format.clone(), self.now_ms(), self.state.tab);
        let modal = cx.new(|cx| FilterModal::new(services, format, now, tab, keyboards, draft, window, cx));
        let events = cx.subscribe_in(&modal, window, |this, _, event: &ModalEvent, window, cx| {
            this.modal = None;
            if let ModalEvent::Apply(draft) = event {
                this.apply(draft.clone(), window, cx);
            }
            cx.notify();
        });
        self.modal = Some((modal, events));
        self.tip.update(cx, ChartTip::clear);
        cx.notify();
    }

    fn apply(&mut self, draft: Draft, window: &mut Window, cx: &mut Context<Self>) {
        if draft.uid != self.state.uid {
            // The other keyboard's own period and view settings stay; the
            // edited filters go on top once its settings are read.
            self.wanted_uid = draft.uid.clone();
            self.staged = draft.uid.is_some().then(|| draft.clone());
            self.select(draft.uid, window, cx);
            self.refresh(window, cx);
            return;
        }
        self.state.snapshot_saved_at = draft.snapshot_saved_at;
        self.state.range = draft.range;
        self.edit_filters(window, cx, |filters| draft.apply(filters));
    }
}

impl Render for AnalyzeScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The ramps of the charts are computed for one theme.
        if color_theme(cx) != self.theme {
            cx.defer_in(window, Self::refresh);
        }
        let pane = cached_view(&self.pane, StyleRefinement::default().flex_1().min_h_0().w_full(), window);
        div()
            .id("analyze-view")
            .test_support()
            .flex()
            .flex_col()
            .size_full()
            .gap(space(3.))
            .px(space(8.))
            .pt(space(8.))
            .pb(space(4.))
            .child(self.header.clone())
            .child(pane)
            .child(self.tip.clone())
            .children(self.modal.as_ref().map(|(modal, _)| modal.clone()))
    }
}
