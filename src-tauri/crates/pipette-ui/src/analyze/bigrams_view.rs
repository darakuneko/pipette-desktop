// SPDX-License-Identifier: GPL-2.0-or-later
//! The Bigrams tab's quadrants. It keeps the two interval thresholds, which
//! are typed, and draws the model it was last shown.

use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::base::Button as BaseButton;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    AnyElement, Context, Entity, EventEmitter, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, TestSupportExt as _, Window, div,
};
use pipette_analyze::bigram::{
    ClassRow, FingerSort, RankingRow, SortKey, SortState, list_limit_options, parse_pair_interval_threshold,
};
use pipette_analyze::filters::AnalyzeFilters;

use super::bigrams::{BigramSorts, BigramsModel, Body, Fingers, Pairs, Tables};
use super::chart::{ChartTip, hbar};
use super::model::Model;
use super::pane::message;
use crate::components::{
    Button, ButtonVariant, NumberEvent, NumberInput, NumberState, RemStyled as _, Select, SelectOption,
    SelectOptions, Tooltip, new_number_state,
};
use crate::i18n::{Args, Translate as _};
use crate::metrics::{LINE_XS, RADIUS, TEXT_XS, rem, space};
use crate::theme::ActivePalette as _;

/// The largest threshold the input takes.
const MOST_MS: i64 = 1_000_000_000;

pub enum BigramsEvent {
    Edit(Rc<dyn Fn(&mut AnalyzeFilters)>),
    Sort(BigramSorts),
}

pub struct BigramsView {
    model: Option<Arc<Model>>,
    tip: Entity<ChartTip>,
    /// The thresholds over the finger chart and the interval ranking.
    thresholds: [Entity<NumberState>; 2],
    /// The threshold the inputs were last given.
    shown_threshold: i64,
    _events: [Subscription; 2],
}

impl EventEmitter<BigramsEvent> for BigramsView {}

/// The two rankings.
#[derive(Clone, Copy, PartialEq)]
enum Ranking {
    Top,
    Slow,
}

fn threshold_of(text: &str, _: i64) -> i64 {
    parse_pair_interval_threshold(text) as i64
}

fn edit(change: impl Fn(&mut AnalyzeFilters) + 'static) -> BigramsEvent {
    BigramsEvent::Edit(Rc::new(change))
}

impl BigramsView {
    pub fn new(tip: Entity<ChartTip>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let thresholds = [0, 1].map(|_| {
            let state = new_number_state(window, cx, 0, 0..=MOST_MS);
            state.update(cx, |state, _| state.read_by(threshold_of));
            state
        });
        let events = [0, 1].map(|index| {
            cx.subscribe(&thresholds[index], |_, _, event: &NumberEvent, cx| {
                if let NumberEvent::Commit(value) = event {
                    let value = *value as f64;
                    cx.emit(edit(move |f| f.bigrams.pair_interval_threshold_ms = value));
                }
            })
        });
        Self { model: None, tip, thresholds, shown_threshold: 0, _events: events }
    }

    pub fn show(&mut self, model: Arc<Model>, window: &mut Window, cx: &mut Context<Self>) {
        if let Model::Bigrams(bigrams) = model.as_ref() {
            let threshold = bigrams.filters.pair_interval_threshold_ms as i64;
            if threshold != self.shown_threshold {
                self.shown_threshold = threshold;
                for state in &self.thresholds {
                    state.update(cx, |state, cx| state.set_value(threshold, window, cx));
                }
            }
        }
        self.model = Some(model);
        cx.notify();
    }

    fn gram_toggle(&self, gram: u8, cx: &mut Context<Self>) -> gpui_kit::Div {
        let option = |id: &'static str, key: &str, value: u8, cx: &mut Context<Self>| {
            let active = gram == value;
            let variant = if active { ButtonVariant::SegmentActive } else { ButtonVariant::SegmentInactive };
            Button::new(id, cx.t(key))
                .variant(variant)
                .pressed(active)
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(edit(move |f| f.bigrams.gram = value))))
        };
        let pairs = option("analyze-bigrams-gram-toggle-2", "analyze.bigrams.gramToggle.bigram", 2, cx);
        let triples = option("analyze-bigrams-gram-toggle-3", "analyze.bigrams.gramToggle.trigram", 3, cx);
        let toggle = div()
            .flex()
            .gap(space(0.5))
            .rounded(rem(6.))
            .border_rem(1.)
            .border_color(cx.palette().edge)
            .p(rem(2.))
            .child(pairs)
            .child(triples);
        div().flex().justify_end().flex_shrink_0().child(toggle)
    }

    fn limit(
        &self,
        (id, title): (&'static str, &str),
        value: f64,
        set: fn(&mut AnalyzeFilters, f64),
        cx: &mut Context<Self>,
    ) -> Select {
        let options = list_limit_options(value as u32)
            .into_iter()
            .map(|n| SelectOption::new(n.to_string(), n.to_string()))
            .collect();
        let view = cx.entity();
        // The select has no text of its own; its quadrant names it.
        let label = cx.t(title);
        Select::new(id, label, SelectOptions::new(options), (value as u32).to_string()).on_change(
            move |picked: &SharedString, _, cx| {
                if let Ok(n) = picked.parse::<f64>() {
                    view.update(cx, |_, cx| cx.emit(edit(move |f| set(f, n))));
                }
            },
        )
    }

    fn threshold(&self, id: &'static str, index: usize, cx: &mut Context<Self>) -> gpui_kit::Div {
        let label = cx.t("analyze.bigrams.pairIntervalThreshold.ariaLabel");
        let input = NumberInput::new(id, &self.thresholds[index], label).width(rem(72.));
        div()
            .flex()
            .items_center()
            .gap(space(1.))
            .text_color(cx.palette().content_muted)
            .child(cx.t("analyze.bigrams.pairIntervalThreshold.label"))
            .child(input)
            .child(cx.t("analyze.bigrams.pairIntervalThreshold.suffix"))
    }

    fn finger_sort(&self, sorts: BigramSorts, cx: &mut Context<Self>) -> Select {
        let key = |sort| match sort {
            FingerSort::Desc => "desc",
            FingerSort::Asc => "asc",
        };
        let options = [FingerSort::Desc, FingerSort::Asc]
            .map(|sort| {
                let name = cx.t(&format!("analyze.bigrams.fingerIki.sort.{}", key(sort)));
                SelectOption::new(key(sort), name)
            })
            .into_iter()
            .collect();
        let view = cx.entity();
        let label = cx.t("analyze.bigrams.fingerIki.sortLabel");
        Select::new(
            "analyze-bigrams-finger-sort-select",
            label,
            SelectOptions::new(options),
            key(sorts.finger),
        )
        .on_change(move |picked: &SharedString, _, cx| {
            let finger = if picked.as_ref() == "asc" { FingerSort::Asc } else { FingerSort::Desc };
            view.update(cx, |_, cx| cx.emit(BigramsEvent::Sort(BigramSorts { finger, ..sorts })));
        })
    }

    /// A column's name, which sorts its table on a click.
    fn sort_header(
        &self,
        ranking: Ranking,
        (column, key): (&'static str, SortKey),
        tooltip: Option<SharedString>,
        sorts: BigramSorts,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (prefix, sort): (&str, SortState) = match ranking {
            Ranking::Top => ("top", sorts.top),
            Ranking::Slow => ("slow", sorts.slow),
        };
        let name = cx.t(&format!("analyze.bigrams.column.{column}"));
        let text = SharedString::from(format!("{name}{}", sort.indicator(key)));
        let palette = cx.palette();
        let color = if sort.key == key { palette.content } else { palette.content_muted };
        let id = SharedString::from(format!("analyze-bigrams-{prefix}-sort-{column}"));
        let button = BaseButton::new(id.clone())
            .accessibility_label(text.clone())
            .cursor_pointer()
            .text_color(color)
            .child(text)
            .on_click(cx.listener(move |_, _, _, cx| {
                let next = sort.toggled(key);
                let sorts = match ranking {
                    Ranking::Top => BigramSorts { top: next, ..sorts },
                    Ranking::Slow => BigramSorts { slow: next, ..sorts },
                };
                cx.emit(BigramsEvent::Sort(sorts));
            }));
        let button = button.into_any_element();
        match tooltip {
            Some(tooltip) => Tooltip::new(format!("{id}-tooltip"), tooltip, button).into_any_element(),
            None => button,
        }
    }

    fn ranking(
        &self,
        ranking: Ranking,
        model: &BigramsModel,
        rows: &[RankingRow],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if rows.is_empty() {
            return empty(cx);
        }
        let (prefix, sorts) = (if ranking == Ranking::Top { "top" } else { "slow" }, model.sorts);
        let pairs = model.filters.gram == 2;
        let slow = ranking == Ranking::Slow;
        let average = (model.filters.gram == 3).then(|| cx.t("analyze.bigrams.column.avgIkiTrigramTooltip"));
        let mut head = line(cx)
            .text_color(cx.palette().content_muted)
            .child(rank_cell().child("#"))
            .child(pair_cell().child(cx.t("analyze.bigrams.column.pair")))
            .child(cell().child(self.sort_header(ranking, ("count", SortKey::Count), None, sorts, cx)))
            .child(cell().child(self.sort_header(ranking, ("avgIki", SortKey::AvgIki), average, sorts, cx)))
            .child(cell().child(self.sort_header(ranking, ("sd", SortKey::Sd), None, sorts, cx)));
        if slow {
            head =
                head.child(cell().child(self.sort_header(ranking, ("p95", SortKey::P95), None, sorts, cx)));
        }
        if pairs {
            let tooltip = Some(cx.t("analyze.bigrams.column.rolloverTooltip"));
            let rollover = ("rollover", SortKey::Rollover);
            head = head.child(cell().child(self.sort_header(ranking, rollover, tooltip, sorts, cx)));
        }
        let mono = cx.theme().mono_font_family.clone();
        let palette = cx.palette();
        let body = rows.iter().enumerate().map(|(index, row)| {
            let mut values = vec![&row.cells.count, &row.cells.avg_iki, &row.cells.sd];
            values.extend(slow.then_some(&row.cells.p95));
            values.extend(pairs.then_some(&row.cells.rollover));
            let read_out = [&row.label].into_iter().chain(values.iter().copied());
            let read_out = read_out.map(String::as_str).collect::<Vec<_>>().join(", ");
            line(cx)
                .border_top_rem(1.)
                .border_color(palette.surface_dim)
                .id(("analyze-bigrams-row", index))
                .role(Role::Row)
                .aria_label(read_out)
                .test_support()
                .child(rank_cell().text_color(palette.content_muted).child(format!("{}", index + 1)))
                .child(pair_cell().font_family(mono.clone()).child(SharedString::from(row.label.clone())))
                .children(values.into_iter().map(|v| cell().child(SharedString::from(v.clone()))))
        });
        div()
            .id(SharedString::from(format!("analyze-bigrams-{prefix}-ranking")))
            .test_support()
            .flex()
            .flex_col()
            .w_full()
            .child(head)
            .children(body)
            .into_any_element()
    }

    fn classes(&self, pairs: &Pairs, cx: &mut Context<Self>) -> AnyElement {
        let table = &pairs.classes;
        let palette = cx.palette();
        let column = |key: &str, cx: &Context<Self>| cx.t(&format!("analyze.bigrams.column.{key}"));
        let head = line(cx)
            .text_color(palette.content_muted)
            .child(pair_cell().child(column("class", cx)))
            .child(cell().child(column("avgIki", cx)))
            .child(cell().child(column("count", cx)));
        let section = |key: &str, cx: &Context<Self>| {
            let name = cx.t(&format!("analyze.bigrams.classes.section.{key}"));
            line(cx).text_color(cx.palette().content_muted).child(name)
        };
        let row = |id: &'static str, index: usize, row: &ClassRow, cx: &Context<Self>| {
            let read_out = format!("{}, {}, {}", row.name, row.avg, row.count);
            line(cx)
                .border_top_rem(1.)
                .border_color(palette.surface_dim)
                .id((id, index))
                .role(Role::Row)
                .aria_label(read_out)
                .test_support()
                .child(pair_cell().child(SharedString::from(row.name.clone())))
                .child(cell().child(SharedString::from(row.avg.clone())))
                .child(cell().child(SharedString::from(row.count.clone())))
        };
        let hands: Vec<AnyElement> = match &table.hand_usage {
            Some(rows) => rows
                .iter()
                .enumerate()
                .map(|(i, r)| row("analyze-bigrams-hand", i, r, cx).into_any_element())
                .collect(),
            None => table
                .hand_usage_note
                .clone()
                .map(|text| note("analyze-bigrams-classes-no-snapshot", text.into(), cx))
                .into_iter()
                .collect(),
        };
        let words: Vec<_> = table
            .word_position
            .iter()
            .enumerate()
            .map(|(i, r)| row("analyze-bigrams-word", i, r, cx))
            .collect();
        let deltas = [&table.delta_left, &table.delta_right, &table.delta_initiation];
        let read_out = deltas.map(String::as_str).join(", ");
        let delta = div()
            .id("analyze-bigrams-classes-delta")
            .test_support()
            .aria_label(read_out)
            .flex()
            .flex_wrap()
            .gap_x(space(3.))
            .gap_y(space(1.))
            .py(space(2.))
            .text_color(palette.content_muted)
            .children(deltas.map(|d| SharedString::from(d.clone())));
        let delta = Tooltip::new(
            "analyze-bigrams-classes-delta-tooltip",
            cx.t("analyze.bigrams.classes.deltaTooltip"),
            delta.into_any_element(),
        );
        let excluded = table
            .excluded_note
            .clone()
            .map(|note| div().text_color(palette.content_muted).child(SharedString::from(note)));
        div()
            .id("analyze-bigrams-classes-table")
            .test_support()
            .flex()
            .flex_col()
            .child(head)
            .child(section("handUsage", cx))
            .children(hands)
            .child(section("wordPosition", cx))
            .children(words)
            .child(delta)
            .children(excluded)
            .into_any_element()
    }

    fn tables(&self, model: &BigramsModel, tables: &Tables, cx: &mut Context<Self>) -> AnyElement {
        let capped = |id: &'static str, cx: &Context<Self>| {
            tables.capped.then(|| {
                let limit = pipette_analyze::bigram::ALL_PAIRS_LIMIT.to_string();
                let text = cx.t_args("analyze.bigrams.cappedNotice", &Args::new().with("limit", limit));
                note(id, text, cx)
            })
        };
        let slow_limit = self.limit(
            ("analyze-bigrams-slow-limit-select", "analyze.bigrams.quadrant.slow"),
            model.filters.slow_limit,
            |f, n| f.bigrams.slow_limit = n,
            cx,
        );
        let slow = self.ranking(Ranking::Slow, model, &tables.slow, cx);
        let threshold = self.threshold("analyze-bigrams-slow-threshold-input", 1, cx);
        let slow = quadrant(
            "analyze-bigrams-slow",
            "analyze.bigrams.quadrant.slow",
            vec![threshold.into_any_element(), slow_limit.into_any_element()],
            capped("analyze-bigrams-slow-capped-notice", cx),
            slow,
            cx,
        );
        let top_limit = self.limit(
            ("analyze-bigrams-top-limit-select", "analyze.bigrams.quadrant.top"),
            model.filters.top_limit,
            |f, n| f.bigrams.top_limit = n,
            cx,
        );
        let top = self.ranking(Ranking::Top, model, &tables.top, cx);
        let top = quadrant(
            "analyze-bigrams-top",
            "analyze.bigrams.quadrant.top",
            vec![top_limit.into_any_element()],
            None,
            top,
            cx,
        );
        let row = || div().flex().flex_1().min_h_0().gap(space(3.));
        let body = div().flex().flex_col().flex_1().min_h_0().gap(space(3.));
        let Some(pairs) = &tables.pairs else {
            let body = body.child(row().child(top).child(slow));
            return body.id("analyze-bigrams-content").test_support().into_any_element();
        };
        let finger_limit = self.limit(
            ("analyze-bigrams-finger-limit-select", "analyze.bigrams.quadrant.fingerIki"),
            model.filters.finger_limit,
            |f, n| f.bigrams.finger_limit = n,
            cx,
        );
        let bars = match &pairs.fingers {
            Fingers::Note(text) => note("analyze-bigrams-finger-note", text.clone(), cx),
            Fingers::Bars { data, height } => {
                hbar("analyze-bigrams-finger-bars".into(), data, *height, &self.tip).into_any_element()
            }
        };
        let finger = quadrant(
            "analyze-bigrams-finger",
            "analyze.bigrams.quadrant.fingerIki",
            vec![
                self.threshold("analyze-bigrams-finger-threshold-input", 0, cx).into_any_element(),
                self.finger_sort(model.sorts, cx).into_any_element(),
                finger_limit.into_any_element(),
            ],
            capped("analyze-bigrams-finger-capped-notice", cx),
            bars,
            cx,
        );
        let coverage = pairs
            .classes
            .coverage
            .clone()
            .map(|text| note("analyze-bigrams-classes-coverage", SharedString::from(text), cx));
        let notice = div().flex().flex_col().children(capped("analyze-bigrams-classes-capped-notice", cx));
        let notice = notice.children(coverage).into_any_element();
        let classes = self.classes(pairs, cx);
        let classes = quadrant(
            "analyze-bigrams-classes",
            "analyze.bigrams.quadrant.classes",
            Vec::new(),
            Some(notice),
            classes,
            cx,
        );
        let body = body.child(row().child(top).child(finger)).child(row().child(slow).child(classes));
        body.id("analyze-bigrams-content").test_support().into_any_element()
    }
}

/// A line of a quadrant.
fn note<V>(id: &'static str, text: SharedString, cx: &Context<V>) -> AnyElement {
    div()
        .text_color(cx.palette().content_muted)
        .child(text.clone())
        .id(id)
        .role(Role::Status)
        .aria_label(text)
        .test_support()
        .into_any_element()
}

fn empty<V>(cx: &Context<V>) -> AnyElement {
    note("analyze-bigrams-quadrant-empty", cx.t("analyze.bigrams.empty"), cx)
}

/// One row of a table.
fn line<V>(_: &Context<V>) -> gpui_kit::Div {
    div().flex().items_center().w_full().py(space(1.))
}

fn rank_cell() -> gpui_kit::Div {
    div().w(rem(32.)).flex_shrink_0().px(space(1.)).flex().justify_end()
}

fn pair_cell() -> gpui_kit::Div {
    div().flex_1().min_w_0().px(space(2.)).truncate()
}

fn cell() -> gpui_kit::Div {
    div().flex_1().min_w_0().px(space(2.)).flex().justify_end()
}

/// A card of the grid: its name, its controls, a notice and what scrolls
/// under them.
fn quadrant<V: 'static>(
    id: &'static str,
    title: &str,
    controls: Vec<AnyElement>,
    notice: Option<AnyElement>,
    body: AnyElement,
    cx: &Context<V>,
) -> gpui_kit::Div {
    let palette = cx.palette();
    let title = div().font_weight(FontWeight::MEDIUM).text_color(palette.content).child(cx.t(title));
    let head = div().flex().flex_wrap().items_center().gap(space(2.)).child(title).children(controls);
    div()
        .flex()
        .flex_col()
        .flex_1()
        .gap(space(2.))
        .min_w_0()
        .min_h_0()
        .rounded(RADIUS)
        .border_rem(1.)
        .border_color(palette.edge)
        .p(space(2.))
        .text_size(TEXT_XS)
        .line_height(LINE_XS)
        .child(head)
        .children(notice)
        .child(div().id(id).test_support().flex_1().min_h_0().overflow_y_scroll().child(body))
}

impl Render for BigramsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.model.clone();
        let Some(Model::Bigrams(model)) = model.as_deref() else { return div().into_any_element() };
        let body = match &model.body {
            Body::Loading => message("analyze-bigrams-loading", cx.t("analyze.bigrams.loading"), cx),
            Body::Empty => message("analyze-bigrams-empty", cx.t("analyze.bigrams.empty"), cx),
            Body::Tables(tables) => self.tables(model, tables, cx),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .gap(space(2.))
            .child(self.gram_toggle(model.filters.gram, cx))
            .child(body)
            .id("analyze-bigrams-root")
            .test_support()
            .into_any_element()
    }
}
