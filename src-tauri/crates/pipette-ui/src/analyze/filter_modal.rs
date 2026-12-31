// SPDX-License-Identifier: GPL-2.0-or-later
//! The dialog that edits every filter at once (AnalyzeFilterModal): the
//! keyboard, its device, the apps or typing tests and runs, the keymap and
//! the period. Nothing changes until Save.

use std::sync::Arc;

use gpui_kit::base::ElementExt as _;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AnyElement, App, Bounds, Context, Entity, EventEmitter, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, SharedString, Styled as _, Subscription, Window, div, prelude::*,
};
use pipette_analyze::filters::{AnalysisTab, AnalyzeFilters, DeviceScope, FilterDimension, default_range};
use pipette_analyze::labels::{
    DeviceInfos, device_name, multi_select_label, prune_selection, run_label, run_label_map, toggle_selection,
};
use pipette_analyze::range::{
    Boundaries, clamp_range_to_boundaries, format_clock, format_picker_range, range_for_snapshot,
    range_from_picked_days, range_with_from_time, range_with_to_time, selectable_days, snapshot_boundaries,
    snapshot_options,
};
use pipette_stats::RangeMs;
use pipette_stats::format::format_date_time_ms;
use pipette_typing_analytics_db::KeyboardSummary;

use super::calendar::{self, Month};
use super::model::Format;
use super::ports::{AnalyzeServices, Data, Query};
use super::queries::Queries;
use super::state::whole;
use crate::components::{
    Button, ButtonVariant, Checkbox, Modal, ModalHeader, ModalHeaderStyle, Popover, PopoverAlign,
    RemStyled as _, Select, SelectOption, SelectOptions, TextInput, new_input_state,
};
use crate::i18n::Translate as _;
use crate::metrics::{MODAL_MD, TEXT_XS, rem, space};
use crate::theme::ActivePalette as _;

/// The edited filters.
#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    pub uid: Option<String>,
    pub device: DeviceScope,
    pub dimension: FilterDimension,
    pub apps: Vec<String>,
    pub tests: Vec<String>,
    pub runs: Vec<String>,
    pub snapshot_saved_at: Option<f64>,
    pub range: RangeMs,
}

impl Draft {
    pub fn new(uid: Option<String>, filters: &AnalyzeFilters, saved_at: Option<f64>, range: RangeMs) -> Self {
        Self {
            uid,
            device: pipette_analyze::filters::primary_device_scope(&filters.device_scopes),
            dimension: filters.filter_dimension,
            apps: filters.app_scopes.clone(),
            tests: filters.typing_test_scopes.clone(),
            runs: filters.run_id_scopes.clone(),
            snapshot_saved_at: saved_at,
            range,
        }
    }

    /// Puts the device and the source filters into `filters`.
    pub fn apply(&self, filters: &mut AnalyzeFilters) {
        filters.device_scopes = vec![self.device.clone()];
        filters.filter_dimension = self.dimension;
        filters.app_scopes = self.apps.clone();
        filters.typing_test_scopes = self.tests.clone();
        filters.run_id_scopes = self.runs.clone();
    }

    /// The filters and period of a keyboard picked anew.
    fn reset(&mut self) {
        let defaults = AnalyzeFilters::defaults("");
        self.device = DeviceScope::Own;
        self.apps = defaults.app_scopes;
        self.tests = defaults.typing_test_scopes;
        self.runs = defaults.run_id_scopes;
        self.snapshot_saved_at = None;
    }
}

pub enum ModalEvent {
    Apply(Draft),
    Close,
}

/// The multi-selects and the period picker, one of which may be open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Picker {
    Apps,
    Tests,
    Runs,
    Period,
}

pub struct FilterModal {
    services: Arc<dyn AnalyzeServices>,
    format: Format,
    now_ms: f64,
    tab: AnalysisTab,
    keyboards: Vec<KeyboardSummary>,
    draft: Draft,
    queries: Queries,
    open: Option<Picker>,
    /// Where the open picker's button was drawn.
    anchor: Bounds<Pixels>,
    month: Month,
    from_time: Entity<InputState>,
    to_time: Entity<InputState>,
    /// The keyboard whose period was set from its keymaps.
    ranged: Option<String>,
    _events: [Subscription; 2],
}

impl EventEmitter<ModalEvent> for FilterModal {}

impl FilterModal {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        services: Arc<dyn AnalyzeServices>,
        format: Format,
        now_ms: f64,
        tab: AnalysisTab,
        keyboards: Vec<KeyboardSummary>,
        draft: Draft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let from_time = new_input_state(window, cx);
        let to_time = new_input_state(window, cx);
        let watch = |state: &Entity<InputState>, end: bool, window: &mut Window, cx: &mut Context<Self>| {
            cx.subscribe_in(state, window, move |this: &mut Self, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.take_time(end, window, cx);
                }
            })
        };
        let events = [watch(&from_time, false, window, cx), watch(&to_time, true, window, cx)];
        let month = Month::of(&format.zone, draft.range.from_ms);
        let ranged = draft.uid.clone();
        let mut this = Self {
            services,
            format,
            now_ms,
            tab,
            keyboards,
            draft,
            queries: Queries::default(),
            open: None,
            anchor: Bounds::default(),
            month,
            from_time,
            to_time,
            ranged,
            _events: events,
        };
        this.refresh(window, cx);
        this
    }

    fn wanted(&self) -> Vec<Query> {
        let Some(uid) = self.draft.uid.clone() else { return Vec::new() };
        let window = whole(self.draft.range).into();
        let device = self.draft.device.clone();
        let mut out = vec![
            Query::Devices { uid: uid.clone() },
            Query::Snapshots { uid: uid.clone() },
            Query::Settings { uid: uid.clone() },
        ];
        match self.draft.dimension {
            FilterDimension::App => out.push(Query::Apps { uid, device, window }),
            FilterDimension::TypingTest => {
                out.push(Query::TypingTests { uid: uid.clone(), device: device.clone(), window });
                if !self.draft.tests.is_empty() {
                    out.push(Query::Runs { uid, device, window, tests: self.draft.tests.clone() });
                }
            }
        }
        out
    }

    fn answer<'a>(&'a self, wanted: &[Query], pick: impl Fn(&Query) -> bool) -> Option<&'a Data> {
        wanted.iter().find(|q| pick(q)).and_then(|q| self.queries.get(q)).map(Arc::as_ref)
    }

    fn saved_ats(&self, wanted: &[Query]) -> Option<&[f64]> {
        match self.answer(wanted, |q| matches!(q, Query::Snapshots { .. }))? {
            Data::Snapshots(saved_ats) => Some(saved_ats),
            _ => None,
        }
    }

    /// The names offered by the multi-select `picker`, each with its id.
    fn options(&self, wanted: &[Query], picker: Picker) -> Option<Vec<(String, String)>> {
        let data = self.answer(wanted, |q| match picker {
            Picker::Apps => matches!(q, Query::Apps { .. }),
            Picker::Tests => matches!(q, Query::TypingTests { .. }),
            Picker::Runs => matches!(q, Query::Runs { .. }),
            Picker::Period => false,
        })?;
        match data {
            Data::Names(names) => Some(names.iter().map(|n| (n.clone(), n.clone())).collect()),
            Data::Runs(runs) => {
                let results = match self.answer(wanted, |q| matches!(q, Query::Settings { .. })) {
                    Some(Data::Settings(stored)) => stored.results.as_slice(),
                    _ => &[],
                };
                let history = run_label_map(&self.format.zone, results);
                Some(
                    runs.iter()
                        .map(|run| {
                            let label =
                                run_label(&self.format.zone, &history, Some(run.first_ms), &run.run_id);
                            (run.run_id.clone(), label)
                        })
                        .collect(),
                )
            }
            _ => None,
        }
    }

    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = self.wanted();
        self.settle(&wanted, window, cx);
        // Settling may change what is asked for.
        let wanted = self.wanted();
        let services = Arc::clone(&self.services);
        self.queries.ensure(&wanted, |query| {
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
        cx.notify();
    }

    /// Fits the draft to the answers: the period of a keyboard picked anew,
    /// and without the choices that are no longer offered.
    fn settle(&mut self, wanted: &[Query], window: &mut Window, cx: &mut Context<Self>) {
        if let Some(saved_ats) = self.saved_ats(wanted)
            && self.ranged != self.draft.uid
        {
            let latest = saved_ats.iter().copied().reduce(f64::max);
            self.ranged = self.draft.uid.clone();
            match latest {
                Some(latest) => {
                    self.draft.snapshot_saved_at = Some(latest);
                    self.draft.range = whole(RangeMs::new(latest, self.now_ms));
                }
                None => self.draft.range = whole(default_range(self.now_ms)),
            }
            self.month = Month::of(&self.format.zone, self.draft.range.from_ms);
            self.show_times(window, cx);
        }
        let pruned = |picker, selected: &[String]| {
            let options = self.options(wanted, picker)?;
            if options.is_empty() {
                return None;
            }
            let ids: Vec<&str> = options.iter().map(|o| o.0.as_str()).collect();
            prune_selection(&ids, selected)
        };
        let apps = pruned(Picker::Apps, &self.draft.apps);
        let tests = pruned(Picker::Tests, &self.draft.tests);
        let runs = pruned(Picker::Runs, &self.draft.runs);
        if let Some(apps) = apps {
            self.draft.apps = apps;
        }
        if let Some(tests) = tests {
            self.draft.tests = tests;
        }
        if let Some(runs) = runs {
            self.draft.runs = runs;
        }
    }

    fn change(&mut self, window: &mut Window, cx: &mut Context<Self>, change: impl FnOnce(&mut Draft)) {
        change(&mut self.draft);
        self.refresh(window, cx);
    }

    fn boundaries(&self) -> Option<Boundaries> {
        let wanted = self.wanted();
        let saved_ats = self.saved_ats(&wanted)?;
        snapshot_boundaries(self.draft.snapshot_saved_at, saved_ats, self.now_ms)
    }

    fn show_times(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (state, ms) in [
            (self.from_time.clone(), self.draft.range.from_ms),
            (self.to_time.clone(), self.draft.range.to_ms),
        ] {
            let text = format_clock(&self.format.zone, ms);
            state.update(cx, |state, cx| state.set_value(text, window, cx));
        }
    }

    /// Takes a typed time; one that is none shows the period's again.
    fn take_time(&mut self, end: bool, window: &mut Window, cx: &mut Context<Self>) {
        let state = if end { &self.to_time } else { &self.from_time };
        let text = state.read(cx).value();
        let (zone, range) = (&self.format.zone, self.draft.range);
        let next = match end {
            false => range_with_from_time(zone, range, &text, self.boundaries()),
            true => range_with_to_time(zone, range, &text, self.boundaries(), self.now_ms),
        };
        if let Some(next) = next {
            self.draft.range = whole(next);
        }
        self.show_times(window, cx);
        self.refresh(window, cx);
    }

    fn pick_day(&mut self, day: f64, window: &mut Window, cx: &mut Context<Self>) {
        let (zone, range) = (&self.format.zone, self.draft.range);
        let (from, to) = calendar::pick(zone, range, day);
        if let Some(next) = range_from_picked_days(zone, range, from, to, self.boundaries(), self.now_ms) {
            self.draft.range = whole(next);
            self.show_times(window, cx);
            self.refresh(window, cx);
        }
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        let mut draft = self.draft.clone();
        draft.range = whole(clamp_range_to_boundaries(draft.range, self.boundaries()));
        cx.emit(ModalEvent::Apply(draft));
    }

    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.draft.dimension = FilterDimension::App;
        self.draft.reset();
        self.ranged = None;
        self.refresh(window, cx);
    }

    fn open_picker(&mut self, picker: Picker, window: &mut Window, cx: &mut Context<Self>) {
        self.open = (self.open != Some(picker)).then_some(picker);
        if picker == Picker::Period {
            self.month = Month::of(&self.format.zone, self.draft.range.from_ms);
            self.show_times(window, cx);
        }
        cx.notify();
    }

    /// The button that opens `picker`, which notes where it was drawn.
    fn trigger(
        &self,
        picker: Picker,
        id: &'static str,
        text: SharedString,
        name: SharedString,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let view = cx.entity();
        let open = self.open == Some(picker);
        div()
            .child(
                Button::new(id, text)
                    .aria_label(name)
                    .expanded(open)
                    .text_size(TEXT_XS)
                    .max_w(rem(320.))
                    .on_click(cx.listener(move |this, _, window, cx| this.open_picker(picker, window, cx))),
            )
            .on_prepaint(move |bounds, _, cx| {
                view.update(cx, |this, cx| {
                    if this.open == Some(picker) && this.anchor != bounds {
                        this.anchor = bounds;
                        cx.notify();
                    }
                });
            })
            .into_any_element()
    }

    fn popover(&self, id: &'static str, name: SharedString, cx: &mut Context<Self>) -> Popover {
        let view = cx.entity();
        Popover::new(id, name, self.anchor).align(PopoverAlign::End).consume_outside_press().on_close(
            move |_, cx| {
                view.update(cx, |this, cx| {
                    this.open = None;
                    cx.notify();
                });
            },
        )
    }

    /// The multi-select `picker` over `selected`.
    #[allow(clippy::too_many_arguments)]
    fn multi_select(
        &self,
        wanted: &[Query],
        picker: Picker,
        (id, name, prefix): (&'static str, &str, &'static str),
        selected: &[String],
        set: fn(&mut Draft, Vec<String>),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let options = self.options(wanted, picker).unwrap_or_default();
        let labels: Vec<&str> = selected
            .iter()
            .map(|id| options.iter().find(|o| o.0 == *id).map_or(id.as_str(), |o| o.1.as_str()))
            .collect();
        let text = SharedString::from(multi_select_label(&self.format.catalog, prefix, &labels));
        let name = cx.t(name);
        let trigger = self.trigger(picker, id, text, name.clone(), cx);
        let popover = (self.open == Some(picker)).then(|| {
            let none =
                Button::new(SharedString::from(format!("{id}-option-none")), cx.t(&format!("{prefix}.none")))
                    .text_size(TEXT_XS)
                    .disabled(selected.is_empty())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.change(window, cx, |draft| set(draft, Vec::new()));
                    }));
            let boxes = options.into_iter().map(|(value, label)| {
                let view = cx.entity();
                let checked = selected.contains(&value);
                let selected = selected.to_vec();
                Checkbox::new(SharedString::from(format!("{id}-option-{value}")), label, checked).on_change(
                    move |_, window, cx| {
                        let next = toggle_selection(&selected, &value);
                        view.update(cx, |this, cx| this.change(window, cx, |draft| set(draft, next)));
                    },
                )
            });
            let boxes: Vec<Checkbox> = boxes.collect();
            self.popover("analyze-multi-select", name, cx).child(
                div()
                    .id("analyze-multi-select-list")
                    .flex()
                    .flex_col()
                    .gap(space(1.))
                    .p(space(2.))
                    .min_w(rem(200.))
                    .max_h(rem(288.))
                    .overflow_y_scroll()
                    .text_size(TEXT_XS)
                    .child(none)
                    .children(boxes),
            )
        });
        div().child(trigger).children(popover).into_any_element()
    }

    fn period(&self, wanted: &[Query], cx: &mut Context<Self>) -> AnyElement {
        let zone = &self.format.zone;
        let range = self.draft.range;
        let text = SharedString::from(format!("{} ▾", format_picker_range(zone, range)));
        let name = cx.t("analyze.filters.period");
        let trigger = self.trigger(Picker::Period, "analyze-filter-range", text, name.clone(), cx);
        let popover = (self.open == Some(Picker::Period)).then(|| {
            let bounds = self
                .saved_ats(wanted)
                .and_then(|s| snapshot_boundaries(self.draft.snapshot_saved_at, s, self.now_ms));
            let (view, months) = (cx.entity(), cx.entity());
            let grid = calendar::grid(
                zone,
                self.month,
                range,
                selectable_days(zone, bounds, self.now_ms),
                std::rc::Rc::new(move |day, window, cx| {
                    view.update(cx, |this, cx| this.pick_day(day, window, cx));
                }),
                std::rc::Rc::new(move |month, _, cx| {
                    months.update(cx, |this, cx| {
                        this.month = month;
                        cx.notify();
                    });
                }),
                cx,
            );
            let date = |ms: f64| zone.parts(ms).map_or_else(String::new, |p| p.date().replace('-', "/"));
            let time = |id: &'static str, state: &Entity<InputState>, name: &SharedString| {
                div().w(rem(72.)).child(TextInput::new(id, state, name.clone()).compact())
            };
            let times = div()
                .flex()
                .items_center()
                .gap(space(2.))
                .pt(space(2.))
                .border_top_rem(1.)
                .border_color(cx.palette().edge)
                .text_size(TEXT_XS)
                .text_color(cx.palette().content_secondary)
                .child(date(range.from_ms))
                .child(time("analyze-filter-range-from", &self.from_time, &name))
                .child("—")
                .child(date(range.to_ms))
                .child(time("analyze-filter-range-to", &self.to_time, &name));
            self.popover("analyze-filter-range-popover", name, cx).child(
                div().flex().flex_col().items_center().gap(space(2.)).p(space(3.)).child(grid).child(times),
            )
        });
        div().child(trigger).children(popover).into_any_element()
    }

    fn row(label: Option<SharedString>, control: impl IntoElement, cx: &App) -> gpui_kit::Div {
        let palette = cx.palette();
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(space(3.))
            .py(space(2.5))
            .border_color(palette.edge_subtle)
            .text_size(TEXT_XS)
            .text_color(palette.content_muted)
            .children(label)
            .child(control)
    }

    fn keyboard_row(&self, cx: &mut Context<Self>) -> gpui_kit::Div {
        let mut options: Vec<SelectOption> = self
            .keyboards
            .iter()
            .map(|kb| {
                let name = if kb.product_name.is_empty() { &kb.uid } else { &kb.product_name };
                SelectOption::new(kb.uid.clone(), name.clone())
            })
            .collect();
        if self.keyboards.is_empty() {
            options.push(SelectOption::new("", cx.t("analyze.noKeyboards")));
        } else if self.draft.uid.is_none() {
            options.insert(0, SelectOption::new("", cx.t("analyze.selectKeyboard")));
        }
        let view = cx.entity();
        let select = Select::new(
            "analyze-filter-keyboard",
            cx.t("analyze.filters.keyboard"),
            SelectOptions::new(options),
            self.draft.uid.clone().unwrap_or_default(),
        )
        .disabled(self.keyboards.is_empty())
        .on_change(move |uid: &SharedString, window, cx| {
            let uid = (!uid.is_empty()).then(|| uid.to_string());
            view.update(cx, |this, cx| {
                if this.draft.uid != uid {
                    this.draft.uid = uid;
                    this.draft.reset();
                    this.ranged = None;
                    this.refresh(window, cx);
                }
            });
        });
        Self::row(Some(cx.t("analyze.filters.keyboard")), select, cx)
    }

    fn device_row(&self, wanted: &[Query], cx: &mut Context<Self>) -> gpui_kit::Div {
        let none = DeviceInfos::default();
        let devices = match self.answer(wanted, |q| matches!(q, Query::Devices { .. })) {
            Some(Data::Devices(devices)) => devices,
            _ => &none,
        };
        let own = devices
            .own
            .as_ref()
            .map_or_else(|| cx.t("analyze.filters.deviceOption.own"), |info| device_name(info).into());
        let mut options = vec![SelectOption::new("own", own)];
        options.extend(
            devices
                .remotes
                .iter()
                .map(|info| SelectOption::new(format!("hash:{}", info.machine_hash), device_name(info))),
        );
        options.push(SelectOption::new("all", cx.t("analyze.filters.deviceOption.all")));
        let view = cx.entity();
        let select = Select::new(
            "analyze-filter-device",
            cx.t("analyze.filters.device"),
            SelectOptions::new(options),
            self.draft.device.select_value(),
        )
        .on_change(move |picked: &SharedString, window, cx| {
            if let Some(device) = DeviceScope::from_select_value(picked) {
                view.update(cx, |this, cx| this.change(window, cx, |draft| draft.device = device));
            }
        });
        Self::row(Some(cx.t("analyze.filters.device")), select, cx)
    }

    fn source_row(&self, wanted: &[Query], cx: &mut Context<Self>) -> gpui_kit::Div {
        let label = Some(cx.t("analyze.filters.sourceLabel"));
        if self.tab == AnalysisTab::ByApp {
            return Self::row(label, div().child(cx.t("analyze.filters.sourceDisabledByApp")), cx);
        }
        let dimension = |id: &'static str, key: &str, value: FilterDimension, cx: &mut Context<Self>| {
            let active = self.draft.dimension == value;
            let variant = if active { ButtonVariant::SegmentActive } else { ButtonVariant::SegmentInactive };
            Button::new(id, cx.t(key)).variant(variant).pressed(active).on_click(cx.listener(
                move |this, _, window, cx| this.change(window, cx, |draft| draft.dimension = value),
            ))
        };
        let app = dimension("analyze-filter-dimension-app", "analyze.filters.app", FilterDimension::App, cx);
        let test = dimension(
            "analyze-filter-dimension-typingTest",
            "analyze.filters.typingTest",
            FilterDimension::TypingTest,
            cx,
        );
        let toggle = div()
            .flex()
            .rounded(rem(6.))
            .border_rem(1.)
            .border_color(cx.palette().edge)
            .p(rem(2.))
            .child(app)
            .child(test);
        let pickers = match self.draft.dimension {
            FilterDimension::App => vec![self.multi_select(
                wanted,
                Picker::Apps,
                ("analyze-filter-app", "analyze.filters.app", "analyze.filters.appOption"),
                &self.draft.apps,
                |draft, apps| draft.apps = apps,
                cx,
            )],
            FilterDimension::TypingTest => {
                let mut pickers = vec![self.multi_select(
                    wanted,
                    Picker::Tests,
                    (
                        "analyze-filter-typing-test",
                        "analyze.filters.typingTest",
                        "analyze.filters.typingTestOption",
                    ),
                    &self.draft.tests,
                    |draft, tests| draft.tests = tests,
                    cx,
                )];
                if !self.draft.tests.is_empty() {
                    pickers.push(self.multi_select(
                        wanted,
                        Picker::Runs,
                        ("analyze-filter-run", "analyze.filters.run", "analyze.filters.runOption"),
                        &self.draft.runs,
                        |draft, runs| draft.runs = runs,
                        cx,
                    ));
                }
                pickers
            }
        };
        Self::row(
            label,
            div().flex().min_w_0().items_center().gap(space(2.)).child(toggle).children(pickers),
            cx,
        )
    }

    fn keymap_row(&self, saved_ats: &[f64], cx: &mut Context<Self>) -> gpui_kit::Div {
        let listed = snapshot_options(saved_ats, self.draft.snapshot_saved_at);
        let option = |at: f64, name: SharedString| SelectOption::new(format!("{at}"), name);
        let mut options: Vec<SelectOption> = listed
            .latest
            .map(|at| option(at, cx.t("analyze.snapshotTimeline.current")))
            .into_iter()
            .collect();
        options.extend(
            listed.older.iter().map(|&at| option(at, format_date_time_ms(&self.format.zone, at).into())),
        );
        let view = cx.entity();
        let select = Select::new(
            "analyze-snapshot-timeline",
            cx.t("analyze.snapshotTimeline.title"),
            SelectOptions::new(options),
            listed.selected.map_or_else(String::new, |at| format!("{at}")),
        )
        .on_change(move |picked: &SharedString, window, cx| {
            let Ok(at) = picked.parse::<f64>() else { return };
            view.update(cx, |this, cx| {
                let wanted = this.wanted();
                let Some(range) =
                    this.saved_ats(&wanted).and_then(|s| range_for_snapshot(at, s, this.now_ms))
                else {
                    return;
                };
                this.draft.snapshot_saved_at = Some(at);
                this.draft.range = whole(range);
                this.show_times(window, cx);
                this.refresh(window, cx);
            });
        });
        Self::row(Some(cx.t("analyze.snapshotTimeline.title")), select, cx)
    }
}

impl Render for FilterModal {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let wanted = self.wanted();
        let mut rows = vec![self.keyboard_row(cx)];
        if self.draft.uid.is_some() {
            rows.push(self.device_row(&wanted, cx));
            rows.push(self.source_row(&wanted, cx));
            if let Some(saved_ats) = self.saved_ats(&wanted).filter(|s| !s.is_empty()).map(<[f64]>::to_vec) {
                rows.push(self.keymap_row(&saved_ats, cx));
            }
            let period = self.period(&wanted, cx);
            rows.push(Self::row(Some(cx.t("analyze.filters.period")), period, cx));
        }
        // A line between the rows.
        let rows: Vec<_> = rows
            .into_iter()
            .enumerate()
            .map(|(index, row)| row.when(index > 0, |row| row.border_top_rem(1.)))
            .collect();
        let title = cx.t("analyze.filters.editConditions");
        let view = cx.entity();
        let close = move |_: &mut Window, cx: &mut App| {
            view.update(cx, |_, cx| cx.emit(ModalEvent::Close));
        };
        let footer = div()
            .flex()
            .justify_end()
            .gap(space(2.))
            .mt(space(5.))
            .pt(space(4.))
            .border_top_rem(1.)
            .border_color(cx.palette().edge)
            .child(
                Button::new("analyze-filter-modal-reset", cx.t("common.reset"))
                    .on_click(cx.listener(|this, _, window, cx| this.reset(window, cx))),
            )
            .child(
                Button::new("analyze-filter-modal-apply", cx.t("common.save"))
                    .variant(ButtonVariant::Primary)
                    .on_click(cx.listener(|this, _, _, cx| this.apply(cx))),
            );
        Modal::new("analyze-filter-modal", title.clone()).width(MODAL_MD).on_close(close.clone()).child(
            div()
                .p(space(6.))
                .font_weight(FontWeight::NORMAL)
                .child(
                    ModalHeader::new(title, "analyze-filter-modal-close", close)
                        .style(ModalHeaderStyle::Plain),
                )
                .child(div().flex().flex_col().children(rows))
                .child(footer),
        )
    }
}
