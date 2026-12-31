// SPDX-License-Identifier: GPL-2.0-or-later
//! The history dialog (HistoryToggle.tsx and TypingTestHistory.tsx): the
//! keyboard's saved results by source, filtered and sorted, their trends and
//! mistakes, and the keystroke timeline of a run.

mod analysis;
mod results;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, TestSupportExt as _, WeakEntity, Window, div, prelude::*,
};
use pipette_i18n::Args;
use pipette_js_json::{Object, Value};
use pipette_stats::zone::LocalZone;
use pipette_typing_test::config::MAX_TYPING_TEST_RESULTS;
use pipette_typing_test::errors::{ErrorClassCounts, sum_error_class_groups};
use pipette_typing_test::history::{
    DEFAULT_PERIOD_FILTER, DistinctCondition, HistoryTab, ModeFilter, PeriodFilter, SortColumn,
    SortDirection, TextChoice, TextSources, TypingTestStats, classify_result_tab, compute_stats,
    derive_distinct_conditions, file_import_texts, filter_results_by_period, filter_tab_results,
    sort_results,
};
use pipette_typing_test::missed::{MissedDetails, aggregate_mistake_totals, build_missed_details};
use pipette_typing_test::results::{TypingTestResult, result_name_chips};
use pipette_typing_test::run_log::RunKeystrokeLog;
use pipette_typing_test::wpm_daily_trend::{DailyWpmPoint, aggregate_wpm_by_day};

use super::result_name;
use super::screen::TypingScreen;
use super::services::TypingServices;
use super::timeline::TimelinePanel;
use super::tip::{self, OnTip, Tip};
use crate::assets::IconName;
use crate::components::{
    IconButton, ListSide, Modal, ModalHeader, ModalHeaderStyle, ModalHeight, RemStyled as _, Select,
    SelectOption, SelectOptions,
};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_LG, LINE_XS, MODAL_2XL, MODAL_WIDE, TEXT_LG, TEXT_SM, TEXT_XS, space};
use crate::theme::ActivePalette as _;

const TABS: [(HistoryTab, &str); 4] = [
    (HistoryTab::Monkeytype, "editor.typingTest.history.tabMonkeytype"),
    (HistoryTab::Tatoeba, "editor.typingTest.history.tabTatoeba"),
    (HistoryTab::Aozora, "editor.typingTest.history.tabAozora"),
    (HistoryTab::Text, "editor.typingTest.history.tabFileImport"),
];

const PERIODS: [(PeriodFilter, &str); 5] = [
    (PeriodFilter::Week, "editor.typingTest.history.period1Week"),
    (PeriodFilter::Month, "editor.typingTest.history.period1Month"),
    (PeriodFilter::Quarter, "editor.typingTest.history.period3Months"),
    (PeriodFilter::Year, "editor.typingTest.history.period1Year"),
    (PeriodFilter::All, "editor.typingTest.history.periodAll"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    Results,
    Analysis,
}

/// What the results and filters chosen show.
#[derive(Default)]
struct Shown {
    /// The results of the period in the tab.
    tab: Vec<TypingTestResult>,
    texts: Vec<TextChoice>,
    /// The text filter in effect.
    text: String,
    /// The rows after the tab's filter, and those of the table.
    filtered: Vec<TypingTestResult>,
    sorted: Vec<TypingTestResult>,
    stats: TypingTestStats,
    trend: Vec<DailyWpmPoint>,
    conditions: Vec<DistinctCondition>,
    /// The condition in effect.
    condition: String,
    mistakes: Object,
    errors: Option<ErrorClassCounts>,
}

/// The timeline opened over the history.
struct Timeline {
    run_id: String,
    result: Option<TypingTestResult>,
    state: TimelineState,
}

enum TimelineState {
    Loading,
    Failed,
    Shown(Entity<TimelinePanel>),
}

struct Rename {
    date: String,
    input: Entity<InputState>,
    _enter: Subscription,
}

pub(super) struct HistoryDialog {
    screen: WeakEntity<TypingScreen>,
    services: Arc<dyn TypingServices>,
    uid: String,
    device_name: String,
    /// The keyboard's saved results, newest first.
    results: Vec<TypingTestResult>,
    sources: TextSources,
    /// When the dialog was opened: the periods end here.
    opened_ms: f64,
    zone: LocalZone,
    tab: HistoryTab,
    view: View,
    mode_filter: ModeFilter,
    text_filter: String,
    period: PeriodFilter,
    condition: String,
    sort: (SortColumn, SortDirection),
    shown: Shown,
    confirm_delete: Option<String>,
    /// The last CSV export did not reach a file.
    export_failed: bool,
    rename: Option<Rename>,
    timeline: Option<Timeline>,
    /// The runs with a saved keystroke log.
    run_ids: HashSet<String>,
    /// What each log read says was typed for the mistakes, `None` while
    /// being read or when unreadable.
    details: HashMap<String, Option<MissedDetails>>,
    tip: Option<Tip>,
    table_scroll: ScrollHandle,
    analysis_scroll: ScrollHandle,
    missed_scroll: ScrollHandle,
}

impl HistoryDialog {
    pub(super) fn new(
        screen: WeakEntity<TypingScreen>,
        services: Arc<dyn TypingServices>,
        uid: String,
        device_name: String,
        results: Vec<TypingTestResult>,
        now_ms: f64,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut dialog = Self {
            screen,
            services,
            uid,
            device_name,
            results,
            sources: TextSources::new(),
            opened_ms: now_ms,
            zone: LocalZone::system(),
            tab: HistoryTab::Monkeytype,
            view: View::Results,
            mode_filter: ModeFilter::All,
            text_filter: "all".to_owned(),
            period: DEFAULT_PERIOD_FILTER,
            condition: String::new(),
            sort: (SortColumn::Date, SortDirection::Desc),
            shown: Shown::default(),
            confirm_delete: None,
            export_failed: false,
            rename: None,
            timeline: None,
            run_ids: HashSet::new(),
            details: HashMap::new(),
            tip: None,
            table_scroll: ScrollHandle::new(),
            analysis_scroll: ScrollHandle::new(),
            missed_scroll: ScrollHandle::new(),
        };
        dialog.read_sources(cx);
        dialog.read_run_ids(cx);
        dialog.derive(cx);
        dialog
    }

    pub(super) fn set_results(&mut self, results: Vec<TypingTestResult>, cx: &mut Context<Self>) {
        self.results = results;
        self.derive(cx);
    }

    /// Reads which text each catalog work came from.
    fn read_sources(&self, cx: &mut Context<Self>) {
        let answer = self.services.texts();
        cx.spawn(async move |this, cx| {
            let Ok(metas) = answer.await else { return };
            let sources: TextSources = metas
                .iter()
                .filter_map(|meta| {
                    let meta = meta.as_object()?;
                    let id = meta.get("id").and_then(Value::as_str)?;
                    let source = meta.get("source")?.as_object()?;
                    let provider = source.get("provider").and_then(Value::as_str)?;
                    Some((id.to_owned(), provider.to_owned()))
                })
                .collect();
            let _ = this.update(cx, |this, cx| {
                this.sources = sources;
                this.derive(cx);
            });
        })
        .detach();
    }

    fn read_run_ids(&self, cx: &mut Context<Self>) {
        let answer = self.services.run_log_ids(self.uid.clone());
        cx.spawn(async move |this, cx| {
            let Ok(ids) = answer.await else { return };
            let _ = this.update(cx, |this, cx| {
                this.run_ids = ids.into_iter().collect();
                this.derive(cx);
            });
        })
        .detach();
    }

    /// Recomputes what shows.
    fn derive(&mut self, cx: &mut Context<Self>) {
        let period = filter_results_by_period(&self.results, self.period, self.opened_ms, &self.zone);
        let tab: Vec<TypingTestResult> =
            period.iter().filter(|r| classify_result_tab(r, &self.sources) == self.tab).cloned().collect();
        let (filtered, text) =
            filter_tab_results(&period, self.tab, self.mode_filter, &self.text_filter, &self.sources);
        let conditions = derive_distinct_conditions(&tab, &|key| cx.t(key).to_string());
        let condition = conditions
            .iter()
            .find(|c| c.key == self.condition)
            .or_else(|| conditions.first())
            .map(|c| c.key.clone())
            .unwrap_or_default();
        self.shown = Shown {
            texts: file_import_texts(&period, self.tab, &self.sources),
            text,
            sorted: sort_results(&filtered, self.sort.0, self.sort.1),
            stats: compute_stats(&filtered),
            trend: aggregate_wpm_by_day(&filtered, &self.zone),
            filtered,
            condition,
            conditions,
            mistakes: aggregate_mistake_totals(&tab),
            errors: sum_error_class_groups(&tab),
            tab,
        };
        if self.view == View::Analysis {
            self.read_details(cx);
        }
        self.tip = None;
        cx.notify();
    }

    /// Reads the logs of the tab's runs for the ranking of mistakes.
    fn read_details(&mut self, cx: &mut Context<Self>) {
        let wanted: Vec<String> = self
            .shown
            .tab
            .iter()
            .filter_map(TypingTestResult::run_id)
            .filter(|id| self.run_ids.contains(*id) && !self.details.contains_key(*id))
            .map(str::to_owned)
            .collect();
        for run_id in wanted {
            self.details.insert(run_id.clone(), None);
            let answer = self.services.run_log(self.uid.clone(), run_id.clone());
            cx.spawn(async move |this, cx| {
                let log = answer.await.ok().flatten().and_then(|v| RunKeystrokeLog::from_value(&v));
                let _ = this.update(cx, |this, cx| {
                    this.details.insert(run_id, log.map(|log| build_missed_details(&log)));
                    cx.notify();
                });
            })
            .detach();
        }
    }

    /// Opens the timeline of a run over the history.
    pub(super) fn open_timeline(&mut self, run_id: String, cx: &mut Context<Self>) {
        let result = self.results.iter().find(|r| r.run_id() == Some(run_id.as_str())).cloned();
        self.timeline = Some(Timeline { run_id: run_id.clone(), result, state: TimelineState::Loading });
        let answer = self.services.run_log(self.uid.clone(), run_id.clone());
        cx.spawn(async move |this, cx| {
            let log = answer.await.ok().flatten().and_then(|v| RunKeystrokeLog::from_value(&v));
            let _ = this.update(cx, |this, cx| {
                let Some(timeline) = this.timeline.as_mut().filter(|t| t.run_id == run_id) else { return };
                timeline.state = match log {
                    Some(log) => {
                        let result = timeline.result.clone();
                        TimelineState::Shown(cx.new(|cx| TimelinePanel::new(Rc::new(log), result, cx)))
                    }
                    None => TimelineState::Failed,
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn close_timeline(&mut self, cx: &mut Context<Self>) {
        self.timeline = None;
        cx.notify();
    }

    fn start_rename(&mut self, date: String, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.results.iter().find(|r| r.date() == date).and_then(|r| r.name()).unwrap_or_default();
        let name = name.to_owned();
        let input = cx.new(|cx| InputState::new(window, cx));
        input.update(cx, |input, cx| input.set_value(name, window, cx));
        let enter = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.save_rename(window, cx);
            }
        });
        self.rename = Some(Rename { date, input, _enter: enter });
        cx.notify();
    }

    fn save_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rename) = self.rename.take() else { return };
        let name = rename.input.read(cx).value().trim().to_owned();
        // Handed to the store before the dialog goes on.
        let results = self.screen.update(cx, |screen, cx| screen.rename_result(&rename.date, &name, cx));
        if let Ok(results) = results {
            self.set_results(results, cx);
        }
        window.refresh();
    }

    fn delete(&mut self, date: &str, cx: &mut Context<Self>) {
        self.confirm_delete = None;
        let results = self.screen.update(cx, |screen, cx| screen.delete_result(date, cx));
        if let Ok(results) = results {
            self.set_results(results, cx);
        }
    }

    fn export(&mut self, cx: &mut Context<Self>) {
        let csv = pipette_typing_test::history::build_results_csv(&self.shown.filtered);
        let slug = pipette_typing_test::history::export_filter_slug(
            self.tab,
            self.mode_filter,
            &self.shown.text,
            &self.shown.texts,
        );
        let base = if self.device_name.is_empty() {
            "typing-test-history".to_owned()
        } else {
            format!("{}_typing-test-history", self.device_name)
        };
        let name = if slug.is_empty() { base } else { format!("{base}_{slug}") };
        let start = std::env::home_dir().unwrap_or_else(|| PathBuf::from("."));
        let chosen = cx.prompt_for_new_path(&start, Some(&format!("{name}.csv")));
        let services = Arc::clone(&self.services);
        self.export_failed = false;
        cx.notify();
        cx.spawn(async move |this, cx| {
            // Nothing is written when the dialog is closed.
            let written = match chosen.await {
                Ok(Ok(Some(path))) => {
                    let written = services.export_csv(path.clone(), csv).await;
                    if !written {
                        log::warn!("[typing-test] the CSV could not be written to {}", path.display());
                    }
                    written
                }
                // No dialog, as without a desktop portal.
                Ok(Err(err)) => {
                    log::warn!("[typing-test] no place could be chosen for the CSV: {err:#}");
                    false
                }
                Ok(Ok(None)) | Err(_) => true,
            };
            // Gone with the dialog.
            let _ = this.update(cx, |this, cx| {
                this.export_failed = !written;
                cx.notify();
            });
        })
        .detach();
    }

    /// Takes what a chart shows under the pointer.
    fn on_tip(&self, cx: &mut Context<Self>) -> OnTip {
        let dialog = cx.entity().downgrade();
        Rc::new(move |source, next, cx| {
            // Gone with the dialog.
            let _ = dialog.update(cx, |this, cx| {
                if tip::take(&mut this.tip, source, next) {
                    cx.notify();
                }
            });
        })
    }

    fn select_view(&mut self, view: View, cx: &mut Context<Self>) {
        self.view = view;
        self.derive(cx);
    }

    /// A choice of a header or filter select.
    fn select(
        &self,
        id: &'static str,
        label: &str,
        choices: Vec<(String, SharedString)>,
        value: String,
        take: fn(&mut Self, &str),
        cx: &mut Context<Self>,
    ) -> Select {
        let options =
            SelectOptions::new(choices.into_iter().map(|(id, name)| SelectOption::new(id, name)).collect());
        let dialog = cx.entity();
        Select::new(id, cx.t(label), options, value).opens(ListSide::Below).on_change(move |chosen, _, cx| {
            dialog.update(cx, |this, cx| {
                take(this, chosen);
                this.confirm_delete = None;
                this.derive(cx);
            });
        })
    }

    fn header(&self, cx: &mut Context<Self>) -> gpui_kit::Div {
        let palette = cx.palette();
        let tabs = [
            (View::Results, "typing-history-results", "editor.typingTest.history.tabResults"),
            (View::Analysis, "typing-history-analysis", "editor.typingTest.history.tabAnalysis"),
        ]
        .map(|(view, id, key)| {
            let active = self.view == view;
            div()
                .id(id)
                .px(space(1.))
                .pb(space(1.))
                .border_bottom_rem(2.)
                .border_color(if active { palette.accent } else { palette.edge.opacity(0.) })
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .when(active, |tab| tab.font_weight(FontWeight::MEDIUM).text_color(palette.accent))
                .when(!active, |tab| {
                    tab.text_color(palette.content_muted).hover(|style| style.text_color(palette.content))
                })
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| this.select_view(view, cx)))
                .child(cx.t(key))
                .test_support()
        });
        let choices = |list: &[(HistoryTab, &str)], cx: &Context<Self>| {
            list.iter().map(|(tab, key)| (tab.as_str().to_owned(), cx.t(key))).collect()
        };
        let source = choices(&TABS, cx);
        let source = self.select(
            "typing-history-source",
            "editor.typingTest.history.sourceFilterLabel",
            source,
            self.tab.as_str().to_owned(),
            |this, chosen| this.tab = HistoryTab::parse(chosen).unwrap_or(HistoryTab::Monkeytype),
            cx,
        );
        let condition = (self.view == View::Analysis && !self.shown.conditions.is_empty()).then(|| {
            let choices =
                self.shown.conditions.iter().map(|c| (c.key.clone(), c.label.clone().into())).collect();
            self.select(
                "typing-history-condition",
                "editor.typingTest.history.conditionFilterLabel",
                choices,
                self.shown.condition.clone(),
                |this, chosen| this.condition = chosen.to_owned(),
                cx,
            )
        });
        let periods = PERIODS.iter().map(|(p, key)| (p.as_str().to_owned(), cx.t(key))).collect();
        let period = self.select(
            "typing-history-period",
            "editor.typingTest.history.periodFilterLabel",
            periods,
            self.period.as_str().to_owned(),
            |this, chosen| this.period = PeriodFilter::parse(chosen).unwrap_or(DEFAULT_PERIOD_FILTER),
            cx,
        );
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(space(3.))
            .border_bottom_rem(1.)
            .border_color(palette.edge.opacity(0.6))
            .children(tabs)
            .child(
                div()
                    .flex()
                    .ml_auto()
                    .mb(space(1.))
                    .items_center()
                    .gap(space(2.))
                    .child(source)
                    .children(condition)
                    .child(period),
            )
    }

    fn rename_modal(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let rename = self.rename.as_ref()?;
        let result = self.results.iter().find(|r| r.date() == rename.date)?;
        let device = Some(self.device_name.as_str()).filter(|name| !name.is_empty());
        let chips = result_name_chips(result, &|key| cx.t(key).to_string(), device, &self.zone);
        let dialog = cx.entity();
        let save = {
            let dialog = dialog.clone();
            Rc::new(move |window: &mut Window, cx: &mut gpui_kit::App| {
                dialog.update(cx, |this, cx| this.save_rename(window, cx));
            })
        };
        let close = Rc::new(move |_: &mut Window, cx: &mut gpui_kit::App| {
            dialog.update(cx, |this, cx| {
                this.rename = None;
                cx.notify();
            });
        });
        Some(result_name::modal(&rename.input, chips, save, close, cx))
    }

    fn timeline_modal(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let timeline = self.timeline.as_ref()?;
        let palette = cx.palette();
        let title = cx.t("editor.typingTest.history.timeline.modalTitle");
        let dialog = cx.entity();
        let close = move || {
            let dialog = dialog.clone();
            move |_: &mut Window, cx: &mut gpui_kit::App| dialog.update(cx, HistoryDialog::close_timeline)
        };
        let body = match &timeline.state {
            TimelineState::Loading => div()
                .text_size(TEXT_SM)
                .text_color(palette.content_muted)
                .child(cx.t("editor.typingTest.history.timeline.loading"))
                .into_any_element(),
            TimelineState::Failed => div()
                .id("typing-timeline-error")
                .text_size(TEXT_SM)
                .text_color(palette.danger)
                .child(cx.t("editor.typingTest.history.timeline.error"))
                .test_support()
                .into_any_element(),
            TimelineState::Shown(panel) => panel.clone().into_any_element(),
        };
        Some(
            Modal::new("typing-timeline", title.clone())
                .width(MODAL_WIDE)
                .height(ModalHeight::Fraction(0.8))
                .on_close(close())
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .gap(space(3.))
                        .p(space(6.))
                        .child(
                            ModalHeader::new(title, "typing-timeline-close", close())
                                .style(ModalHeaderStyle::Plain),
                        )
                        .child(body),
                )
                .into_any_element(),
        )
    }
}

impl Render for HistoryDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let title = cx.t("editor.typingTest.history.title");
        let screen = self.screen.clone();
        let close = move || {
            let screen = screen.clone();
            move |window: &mut Window, cx: &mut gpui_kit::App| {
                let _ = screen.update(cx, |screen, cx| screen.close_dialog(window, cx));
            }
        };
        let retention = Args::new().with("max", MAX_TYPING_TEST_RESULTS);
        let close_button = {
            let close = close();
            IconButton::new("typing-history-close", IconName::X, cx.t("common.close"))
                .on_click(move |_, window, cx| close(window, cx))
        };
        let heading = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .mb(space(4.))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(space(2.))
                    .child(
                        div()
                            .text_size(TEXT_LG)
                            .line_height(LINE_LG)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.content)
                            .child(title.clone()),
                    )
                    .child(
                        div()
                            .pb(space(0.5))
                            .text_size(TEXT_XS)
                            .line_height(LINE_XS)
                            .text_color(palette.content_muted)
                            .child(cx.t_args("editor.typingTest.history.retentionNote", &retention)),
                    ),
            )
            .child(close_button);
        let body = match self.view {
            View::Results => self.results_view(window, cx),
            View::Analysis => self.analysis_view(window, cx),
        };
        let bubble = self.tip.as_ref().map(|shown| tip::bubble(shown, cx));
        let rename = self.rename_modal(cx);
        let timeline = self.timeline_modal(cx);
        let header = self.header(cx);
        Modal::new("typing-history", title)
            .width(MODAL_2XL)
            .wide()
            .height(ModalHeight::Fraction(0.8))
            .on_close(close())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .p(space(6.))
                    .child(heading)
                    .child(
                        div().flex().flex_col().flex_1().min_h_0().gap(space(3.)).child(header).child(body),
                    )
                    .children(bubble)
                    .children(rename)
                    .children(timeline),
            )
    }
}
