// SPDX-License-Identifier: GPL-2.0-or-later
//! The area under the filters: the view of the tab, or why there is none.
//! It is a view of its own, drawn again only when what it shows changes.

use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, EventEmitter, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div, prelude::*,
};
use pipette_analyze::SummaryItem;
use pipette_analyze::filters::AnalyzeFilters;
use pipette_analyze::profile::PROFILE_WINDOW_DAYS;
use pipette_analyze::streak::{AchievementRow, GoalPair};
use pipette_stats::LocalZone;

use super::bigrams::BigramSorts;
use super::bigrams_view::{BigramsEvent, BigramsView};
use super::chart::{ChartData, ChartTip, chart};
use super::comparison::ComparisonView;
use super::goal::{GoalConfirmed, GoalEditor};
use super::heatmap::HeatmapModel;
use super::heatmap_view::{FilterEdit, HeatmapView};
use super::model::Model;
use super::stat;
use super::summary::{Streak, SummaryModel};
use super::wpm::WpmModel;
use crate::components::{Button, Modal, ModalHeader, RemStyled as _};
use crate::i18n::{Args, Translate as _};
use crate::metrics::{LINE_SM, MODAL_GOAL, TEXT_SM, TEXT_XS, rem, space};
use crate::theme::ActivePalette as _;

/// The least height of a view's chart; the view scrolls below it.
const CHART_HEIGHT: f32 = 320.;

#[derive(Clone, Default)]
pub enum Content {
    /// Waiting, with the message to show.
    Loading(&'static str),
    SelectKeyboard,
    Error(SharedString),
    #[default]
    Empty,
    Model(Arc<Model>),
}

pub enum PaneEvent {
    /// A click on a series of a legend.
    ToggleSeries(SharedString),
    /// A click on a column of the Bigrams tables.
    Sort(BigramSorts),
    SaveGoal(GoalPair),
    /// A change of the filters from inside a view.
    Edit(Rc<dyn Fn(&mut AnalyzeFilters)>),
}

impl PaneEvent {
    pub fn edit(change: impl Fn(&mut AnalyzeFilters) + 'static) -> Self {
        Self::Edit(Rc::new(change))
    }
}

pub struct PaneView {
    content: Content,
    pub(super) tip: Entity<ChartTip>,
    pub(super) zone: LocalZone,
    goal: Option<(Entity<GoalEditor>, Subscription)>,
    heatmap: Entity<HeatmapView>,
    bigrams: Entity<BigramsView>,
    pub(super) comparison_board: Entity<ComparisonView>,
    history_open: bool,
    scroll: ScrollHandle,
    _events: [Subscription; 2],
}

impl EventEmitter<PaneEvent> for PaneView {}

pub(super) fn message<V>(id: &'static str, text: SharedString, cx: &Context<V>) -> AnyElement {
    div()
        .id(id)
        .test_support()
        .role(Role::Status)
        .aria_label(text.clone())
        .py(space(6.))
        .flex()
        .justify_center()
        .text_size(TEXT_SM)
        .line_height(LINE_SM)
        .text_color(cx.palette().content_muted)
        .child(text)
        .into_any_element()
}

/// The cards of `items` under the title `title`.
fn block(
    title: SharedString,
    id: &'static str,
    items: &[SummaryItem],
    cx: &Context<PaneView>,
) -> gpui_kit::Div {
    let title = div()
        .text_size(TEXT_SM)
        .line_height(LINE_SM)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(cx.palette().content)
        .child(title);
    div().flex().flex_col().gap(space(2.)).flex_shrink_0().child(title).child(stat::grid(id, items, None, cx))
}

impl PaneView {
    pub fn new(tip: Entity<ChartTip>, zone: LocalZone, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let heatmap = cx.new(|_| HeatmapView::new());
        let events = cx.subscribe(&heatmap, |_, _, event: &FilterEdit, cx| {
            cx.emit(PaneEvent::Edit(Rc::clone(&event.0)));
        });
        let bigrams = cx.new(|cx| BigramsView::new(tip.clone(), window, cx));
        let bigram_events = cx.subscribe(&bigrams, |_, _, event: &BigramsEvent, cx| match event {
            BigramsEvent::Edit(edit) => cx.emit(PaneEvent::Edit(Rc::clone(edit))),
            BigramsEvent::Sort(sorts) => cx.emit(PaneEvent::Sort(*sorts)),
        });
        let comparison = cx.new(|_| ComparisonView::new());
        Self {
            content: Content::Empty,
            tip,
            zone,
            goal: None,
            heatmap,
            bigrams,
            comparison_board: comparison,
            history_open: false,
            scroll: ScrollHandle::new(),
            _events: [events, bigram_events],
        }
    }

    pub fn show(&mut self, content: Content, window: &mut Window, cx: &mut Context<Self>) {
        let unchanged = match (&self.content, &content) {
            (Content::Loading(a), Content::Loading(b)) => a == b,
            (Content::SelectKeyboard, Content::SelectKeyboard) | (Content::Empty, Content::Empty) => true,
            (Content::Error(a), Content::Error(b)) => a == b,
            (Content::Model(a), Content::Model(b)) => Arc::ptr_eq(a, b),
            _ => false,
        };
        if unchanged {
            return;
        }
        // The bubble and its marks are about the chart that goes.
        self.tip.update(cx, ChartTip::clear);
        if let Content::Model(model) = &content
            && let Model::Summary(summary) = model.as_ref()
            && let Some(streak) = &summary.streak
        {
            self.follow_goal(streak.goal, window, cx);
        }
        if let Content::Model(model) = &content
            && matches!(model.as_ref(), Model::Heatmap(_))
        {
            let model = Arc::clone(model);
            self.heatmap.update(cx, |heatmap, cx| heatmap.show(model, window, cx));
        }
        if let Content::Model(model) = &content {
            match model.as_ref() {
                Model::Bigrams(_) => {
                    let model = Arc::clone(model);
                    self.bigrams.update(cx, |bigrams, cx| bigrams.show(model, window, cx));
                }
                Model::Comparison(shown) => {
                    let board = shown.board();
                    self.comparison_board.update(cx, |view, cx| view.show(board, window, cx));
                }
                _ => {}
            }
        }
        self.content = content;
        cx.notify();
    }

    /// Forgets the typed goal, as when another keyboard is shown.
    pub fn forget_goal(&mut self) {
        self.goal = None;
        self.history_open = false;
    }

    fn follow_goal(&mut self, goal: GoalPair, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((editor, _)) = &self.goal {
            editor.update(cx, |editor, cx| editor.set_saved(goal, window, cx));
            return;
        }
        let editor = cx.new(|cx| GoalEditor::new(goal, window, cx));
        let events = cx.subscribe(&editor, |_, _, event: &GoalConfirmed, cx| {
            cx.emit(PaneEvent::SaveGoal(event.0));
        });
        self.goal = Some((editor, events));
    }

    fn streak(&self, streak: &Streak, cx: &mut Context<Self>) -> AnyElement {
        let editor = self.goal.as_ref().map(|(editor, _)| editor.clone().into_any_element());
        let open = Button::new("analyze-streak-goal-history-open", cx.t("analyze.streakGoal.historyButton"))
            .text_size(TEXT_XS)
            .on_click(cx.listener(|this, _, _, cx| {
                this.history_open = true;
                cx.notify();
            }));
        let title = div()
            .flex()
            .items_center()
            .gap(space(3.))
            .text_size(TEXT_SM)
            .line_height(LINE_SM)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(cx.palette().content)
            .child(cx.t("analyze.streakGoal.sectionTitle"))
            .child(open);
        div()
            .flex()
            .flex_col()
            .gap(space(2.))
            .flex_shrink_0()
            .child(title)
            .child(stat::grid("analyze-streak-goal", &streak.items, editor, cx))
            .into_any_element()
    }

    fn history(&self, rows: &[AchievementRow], cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let view = cx.entity();
        let close = move |_: &mut Window, cx: &mut gpui_kit::App| {
            view.update(cx, |this, cx| {
                this.history_open = false;
                cx.notify();
            });
        };
        let title = cx.t("analyze.streakGoal.historyTitle");
        let columns = ["period", "goal", "days", "total", "average"];
        let row = |cells: [SharedString; 5], color| {
            div()
                .flex()
                .gap(space(3.))
                .py(space(2.))
                .border_bottom_rem(1.)
                .border_color(palette.edge)
                .children(cells.into_iter().enumerate().map(|(i, cell)| {
                    // Each heading on one line; "TOTAL KEYSTROKES" is the widest.
                    let width = [180., 200., 40., 140., 70.][i];
                    let cell_box = div().w(rem(width)).whitespace_nowrap().text_color(color);
                    cell_box.when(i > 1, |this| this.text_right()).child(cell)
                }))
        };
        let body = if rows.is_empty() {
            message("analyze-goal-achievements-empty", cx.t("analyze.streakGoal.historyEmpty"), cx)
        } else {
            let head = columns.map(|c| {
                SharedString::from(cx.t(&format!("analyze.streakGoal.historyColumn.{c}")).to_uppercase())
            });
            div()
                .id("analyze-goal-achievements-table")
                .test_support()
                .flex()
                .flex_col()
                .text_size(TEXT_XS)
                .child(row(head, palette.content_muted))
                .children(rows.iter().map(|a| {
                    let cells = [&a.period, &a.goal, &a.days, &a.total, &a.average];
                    row(cells.map(|c| SharedString::from(c.clone())), palette.content)
                }))
                .into_any_element()
        };
        Modal::new("analyze-goal-achievements", title.clone())
            .width(MODAL_GOAL)
            .on_close(close.clone())
            .child(ModalHeader::new(title, "analyze-goal-achievements-close", close))
            .child(div().px(space(5.)).py(space(3.)).child(body))
            .into_any_element()
    }

    fn summary(&self, model: &SummaryModel, cx: &mut Context<Self>) -> AnyElement {
        let days = Args::new().with("days", PROFILE_WINDOW_DAYS.to_string());
        let today = cx.t("analyze.summary.today.sectionTitle");
        let today = block(today, "analyze-today-summary", &model.today, cx);
        let week = cx.t("analyze.summary.weeklyReport.sectionTitle");
        let week = block(week, "analyze-weekly-report", &model.week, cx);
        let profile = cx.t_args("analyze.summary.profile.sectionTitle", &days);
        let profile = block(profile, "analyze-typing-profile", &model.profile, cx);
        div()
            .flex()
            .flex_col()
            .gap(space(3.))
            .child(today)
            .child(week)
            .child(profile)
            .children(model.streak.as_ref().map(|streak| self.streak(streak, cx)))
            .children(
                model
                    .streak
                    .as_ref()
                    .filter(|_| self.history_open)
                    .map(|streak| self.history(&streak.achievements, cx)),
            )
            .into_any_element()
    }

    fn wpm(&self, model: &WpmModel, cx: &mut Context<Self>) -> AnyElement {
        let cards = stat::grid("analyze-wpm-summary", &model.items, None, cx);
        let Some(data) = &model.chart else {
            return message("analyze-wpm-empty", cx.t("analyze.noData"), cx);
        };
        div()
            .flex()
            .flex_col()
            .gap(space(2.))
            .size_full()
            .child(div().flex_1().min_h(rem(CHART_HEIGHT)).child(self.chart("analyze-wpm-chart", data, cx)))
            .child(cards)
            .into_any_element()
    }

    fn heatmap(&self, model: &HeatmapModel, cx: &mut Context<Self>) -> AnyElement {
        match model {
            HeatmapModel::NoSnapshot => {
                message("analyze-keyheatmap-empty", cx.t("analyze.keyHeatmap.noSnapshot"), cx)
            }
            HeatmapModel::NoLayout => {
                message("analyze-keyheatmap-nolayout", cx.t("analyze.keyHeatmap.noLayout"), cx)
            }
            HeatmapModel::Shown(_) => self.heatmap.clone().into_any_element(),
        }
    }

    /// A chart as large as its parent, with a legend that switches series.
    pub(super) fn chart(
        &self,
        id: &'static str,
        data: &Arc<ChartData>,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let view = cx.weak_entity();
        let toggle = Rc::new(move |key: &SharedString, _: &mut Window, cx: &mut gpui_kit::App| {
            if let Some(view) = view.upgrade() {
                view.update(cx, |_, cx| cx.emit(PaneEvent::ToggleSeries(key.clone())));
            }
        });
        div().size_full().child(chart(id.into(), data, &self.tip, Some(toggle), cx))
    }
}

impl Render for PaneView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = self.content.clone();
        let body = match &content {
            Content::Empty => div().into_any_element(),
            Content::Loading(key) => message("analyze-loading", cx.t(key), cx),
            Content::SelectKeyboard => message("analyze-select-keyboard", cx.t("analyze.selectKeyboard"), cx),
            Content::Error(error) => message("analyze-error", error.clone(), cx),
            Content::Model(model) => match model.as_ref() {
                Model::Summary(summary) => self.summary(summary, cx),
                Model::Wpm(wpm) => self.wpm(wpm, cx),
                Model::Interval(interval) => self.interval(interval, cx),
                Model::Activity(activity) => self.activity(activity, cx),
                Model::ByApp(by_app) => self.by_app(by_app, cx),
                Model::Heatmap(heatmap) => self.heatmap(heatmap, cx),
                Model::Ergonomics(ergonomics) => self.ergonomics(ergonomics, cx),
                Model::Bigrams(_) => self.bigrams.clone().into_any_element(),
                Model::Layer(layer) => self.layer(layer, cx),
                Model::Comparison(comparison) => self.comparison(comparison, cx),
            },
        };
        div()
            .id("analyze-chart")
            .test_support()
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(body)
    }
}
