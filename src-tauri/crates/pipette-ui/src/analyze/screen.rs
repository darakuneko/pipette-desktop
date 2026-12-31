// SPDX-License-Identifier: GPL-2.0-or-later
//! The Analyze screen: one pane with its keyboard, tabs, filters and view.
//!
//! Every change runs [`AnalyzeScreen::refresh`], which takes the answers that
//! came, sends the queries the screen still lacks and, once a view has all of
//! its rows, builds it off the window's thread.

use std::cell::Cell;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{
    AnyView, AppContext as _, Bounds, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, SharedString, StyleRefinement, Styled as _, Subscription, Task,
    TestSupportExt as _, WeakEntity, Window, div,
};
use pipette_analyze::color::Theme;
use pipette_analyze::export::Category;
use pipette_analyze::filters::{
    AnalysisTab, AnalyzeFilters, DeviceScope, FilterSnapshotPayload, FingerAssignments,
    apply_filter_snapshot, filter_snapshot_json, filter_snapshot_summary, pane_prefs, parse_filter_snapshot,
    snapshot_applies,
};
use pipette_analyze::labels::{
    DeviceInfos, FilterConditionInput, FilterConditionLabels, filter_condition_labels, run_label,
    run_label_map,
};
use pipette_analyze::snapshot::{KeymapSnapshot, MAX_SNAPSHOT_LAYERS};
use pipette_analyze::streak::{GoalPair, GoalSettings, to_local_date, to_local_month};
use pipette_analyze::tapping_term::{ConnectedTappingTerm, tap_hold_position_keys};
use pipette_i18n::Args;
use pipette_js_json::{JsString, Object, Value};
use pipette_keyboard_stores::{analyze_filters_sync_unit, settings_sync_unit};
use pipette_keycodes::KeycodeTable;
use pipette_layout::{KleKey, LayoutOptionValues, visible_keys};
use pipette_session::AnalyzeUpdate;
use pipette_stats::format::format_date_time_ms;
use pipette_typing_analytics_db::KeyboardSummary;

use super::bigrams::BigramSorts;
use super::chart::{ChartTip, color_theme};
use super::export::{Conditions, ExportContext};
use super::export_modal::{ExportEvent, ExportModal};
use super::filter_modal::{Draft, FilterModal, ModalEvent};
use super::finger_modal::{FingerEvent, FingerModal};
use super::header::{HeaderEvent, HeaderPart, HeaderState, HeaderView};
use super::model::{self, Format, Input, Model, Rows};
use super::pane::{Content, PaneEvent, PaneView};
use super::ports::{AnalyzePorts, Data, HubRequest, Query, StoredSettings};
use super::queries::Queries;
use super::state::{PaneState, fingers_of, whole};
use super::store_panel::{StoreEvent, StorePanel, Written};
use crate::components::cached_view;
use crate::i18n::{catalog, observe_catalog};
use crate::metrics::space;
use crate::state::hub::analyze::{AnalyzePost, AnalyzeRows, ComparisonRequest};

mod actions;
mod content;
mod saved;

/// How long a sync that succeeded counts for a keyboard.
const SYNC_AGAIN_AFTER_MS: u64 = 5 * 60_000;
/// How often the local date is read again.
const CLOCK: Duration = Duration::from_secs(60);

pub enum AnalyzeEvent {
    /// The shown keyboard changed.
    Keyboard(Option<String>),
    /// The typing test was asked to show the run's keystroke timeline.
    OpenRunTimeline(String),
    Hub(HubRequest),
}

/// A dialog over the pane, closed by dropping it.
struct Dialog {
    view: AnyView,
    _events: Subscription,
}

pub struct AnalyzeScreen {
    ports: AnalyzePorts,
    format: Format,
    state: PaneState,
    queries: Queries,
    /// The tab bar.
    tabs: Entity<HeaderView>,
    /// The chip and the filters of the tab.
    header: Entity<HeaderView>,
    pane: Entity<PaneView>,
    tip: Entity<ChartTip>,
    modal: Option<Dialog>,
    /// The saved conditions, over the pane while open.
    store: Entity<StorePanel>,
    store_open: bool,
    /// The export dialog, while it is open.
    export: WeakEntity<ExportModal>,
    /// What the saved conditions show of the Hub; `None` without one.
    hub: Option<AnalyzeRows>,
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
    /// Of the shown layout comparison.
    skip_rate: Option<f64>,
    /// What is shown was made before a change, and is to be made again at
    /// the next frame, which has a window.
    stale: bool,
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
    _language: Subscription,
    _events: [Subscription; 4],
}

impl EventEmitter<AnalyzeEvent> for AnalyzeScreen {}

fn settings_query(uid: &str) -> Query {
    Query::Settings { uid: uid.to_owned() }
}

impl AnalyzeScreen {
    /// The screen on `uid`'s data, or else on the first keyboard with data.
    pub fn new(
        uid: Option<String>,
        ports: AnalyzePorts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::pane(uid, ports, false, window, cx)
    }

    /// The second pane of the split view, which keeps filters of its own.
    pub fn compare(
        uid: Option<String>,
        ports: AnalyzePorts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::pane(uid, ports, true, window, cx)
    }

    fn pane(
        uid: Option<String>,
        ports: AnalyzePorts,
        second: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let tip = cx.new(|_| ChartTip::default());
        let toggle: Rc<Cell<Bounds<Pixels>>> = Rc::default();
        let part = |part| {
            let toggle = Rc::clone(&toggle);
            move |_: &mut Context<HeaderView>| HeaderView::new(part, toggle)
        };
        let tabs = cx.new(part(HeaderPart::Tabs));
        let header = cx.new(part(HeaderPart::Filters));
        let store = cx.new(|cx| {
            let conditions = Arc::clone(&ports.conditions);
            StorePanel::new(conditions, ports.zone.clone(), toggle, window, cx)
        });
        let pane = cx.new(|cx| PaneView::new(tip.clone(), ports.zone.clone(), window, cx));
        let events = [
            cx.subscribe_in(&tabs, window, Self::on_header),
            cx.subscribe_in(&header, window, Self::on_header),
            cx.subscribe_in(&pane, window, Self::on_pane),
            cx.subscribe_in(&store, window, Self::on_store),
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
        // Views built in the other language are built again.
        let language = observe_catalog(cx, |this: &mut Self, cx| {
            this.format.catalog = catalog(cx).clone();
            this.built = None;
            this.building = None;
            cx.notify();
            this.stale = true;
        });
        let now = ports.clock.now_ms() as f64;
        let mut state = PaneState::new(now);
        state.second = second;
        let mut this = Self {
            format,
            state,
            queries: Queries::default(),
            tabs,
            header,
            pane,
            tip,
            modal: None,
            store,
            store_open: false,
            export: WeakEntity::new_invalid(),
            hub: None,
            wanted_uid: uid,
            staged: None,
            restored: None,
            snapshots_taken: None,
            hidden: BTreeSet::new(),
            sorts: BigramSorts::default(),
            built: None,
            builds: 0,
            skip_rate: None,
            building: None,
            syncing: None,
            synced: HashMap::new(),
            today: to_local_date(&ports.zone, now),
            theme: color_theme(cx),
            connected: None,
            _clock: clock,
            _language: language,
            stale: false,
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

    /// The share of presses the shown layout comparison could not place;
    /// `None` while none is shown.
    pub fn skip_rate(&self) -> Option<f64> {
        self.skip_rate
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

    /// Reads again what a sync, or another writer, rewrote of the shown
    /// keyboard: its saved conditions, its settings or the key labels.
    pub fn sync_applied(&mut self, unit: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(uid) = self.state.uid.clone() else { return };
        if unit == analyze_filters_sync_unit(&uid) {
            self.store.update(cx, |store, cx| store.read(cx));
        } else if unit == settings_sync_unit(&uid) {
            self.queries.forget(|query| matches!(query, Query::Settings { .. }));
            self.refresh(window, cx);
        } else if unit.starts_with("key-labels") {
            self.queries.forget(|query| matches!(query, Query::KeyLabels | Query::Comparison { .. }));
            self.refresh(window, cx);
        }
    }

    /// Reads everything again, as after the data changed.
    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.queries.clear();
        self.built = None;
        self.building = None;
        self.store.update(cx, |store, cx| store.read(cx));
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

    /// The keymap of the shown period, once read.
    fn keymap(&self) -> Option<&KeymapSnapshot> {
        let uid = self.state.uid.clone()?;
        let window = self.state.range.into();
        match self.queries.get(&Query::Snapshot { uid, window }).map(Arc::as_ref) {
            Some(Data::Snapshot(snapshot)) => snapshot.as_deref(),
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

    /// Whether the shown keyboard's settings and keymap times are read: until
    /// then there are no conditions to edit, save or load. Keymap times that
    /// cannot be read hold nothing up.
    fn ready(&self) -> bool {
        let unreadable = |uid: &str| self.queries.error(&Query::Snapshots { uid: uid.to_owned() }).is_some();
        self.restored.is_some()
            && (self.snapshots_taken.is_some() || self.state.uid.as_deref().is_some_and(unreadable))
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
        self.state.fingers = fingers_of(&pane_prefs(analyze).finger_assignments);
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
        self.skip_rate = match &content {
            Content::Model(model) => match model.as_ref() {
                Model::Comparison(comparison) => comparison.skip_rate(),
                _ => None,
            },
            _ => None,
        };
        self.follow_saved(cx);
        let header = self.header_state();
        for part in [&self.tabs, &self.header] {
            part.update(cx, |view, cx| view.show(header.clone(), cx));
        }
        self.pane.update(cx, |pane, cx| pane.show(content, window, cx));
        cx.notify();
    }
}

impl Render for AnalyzeScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The ramps of the charts are computed for one theme.
        if std::mem::take(&mut self.stale) || color_theme(cx) != self.theme {
            cx.defer_in(window, Self::refresh);
        }
        let pane = cached_view(&self.pane, StyleRefinement::default().flex_1().min_h_0().w_full(), window);
        let under_tabs = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .relative()
            .pt(space(3.))
            .gap(space(3.))
            .child(self.header.clone())
            .child(pane)
            // Over the filters and the view.
            .children(
                self.store_open
                    .then(|| div().absolute().top_0().bottom_0().right_0().child(self.store.clone())),
            );
        div()
            .id("analyze-view")
            .test_support()
            .flex()
            .flex_col()
            .size_full()
            .child(self.tabs.clone())
            .child(under_tabs)
            .child(self.tip.clone())
            .children(self.modal.as_ref().map(|dialog| dialog.view.clone()))
    }
}
