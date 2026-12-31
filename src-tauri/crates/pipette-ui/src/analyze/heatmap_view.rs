// SPDX-License-Identifier: GPL-2.0-or-later
//! The Heatmap tab as a view: the keyboards, which keep their drawing caches
//! between frames, the layer and ranking controls and the ranking. A click
//! on a keyboard bonds or splits layers; a pointer on a ranking row marks its
//! keys.

use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _, Window, div, prelude::*,
};
use pipette_analyze::filters::{
    AggregateMode, AnalyzeFilters, HeatmapMode, HeatmapNormalization, KeyGroupFilter,
};
use pipette_analyze::heatmap::{MAX_LAYERS, resolve_keyboard_click, toggle_layer_selection};

use super::heatmap::HeatmapModel;
use super::heatmap::{Panel, Ranking, Shown};
use super::model::Model;
use super::pane::message;
use crate::components::{Button, ButtonVariant, RemStyled as _, Select, SelectOption, SelectOptions};
use crate::i18n::{Args, Translate as _};
use crate::keyboard::{KeyboardView, Slot, keyboard};
use crate::metrics::{RADIUS_MD, TEXT_2XS, TEXT_XS, rem, space};
use crate::theme::{ActivePalette as _, color::with_alpha};

/// A change of the filters the view asks for.
pub struct FilterEdit(pub Rc<dyn Fn(&mut AnalyzeFilters)>);

/// The most rows of a ranking, as choices.
const LIMITS: [u32; 10] = [10, 20, 30, 40, 50, 60, 70, 80, 90, 100];

pub struct HeatmapView {
    model: Option<Arc<Model>>,
    boards: Vec<(u32, Entity<KeyboardView>)>,
    /// The layer picked to be bonded with the next one.
    candidate: Option<u32>,
    /// The ranking row under the pointer: its group and place.
    hovered: Option<(usize, usize)>,
}

impl EventEmitter<FilterEdit> for HeatmapView {}

fn shown(model: Option<&Model>) -> Option<&Shown> {
    match model {
        Some(Model::Heatmap(heatmap)) => match heatmap.as_ref() {
            HeatmapModel::Shown(shown) => Some(shown),
            _ => None,
        },
        _ => None,
    }
}

impl HeatmapView {
    pub fn new() -> Self {
        Self { model: None, boards: Vec::new(), candidate: None, hovered: None }
    }

    /// Takes the model of the tab.
    pub fn show(&mut self, model: Arc<Model>, window: &mut Window, cx: &mut Context<Self>) {
        self.model = Some(model);
        self.hovered = None;
        let mut boards = std::mem::take(&mut self.boards);
        if let Some(shown) = shown(self.model.as_deref()) {
            if self.candidate.is_some_and(|c| !shown.filters.selected_layers.contains(&c)) {
                self.candidate = None;
            }
            for panel in &shown.panels {
                let props = panel.props.clone();
                let at = boards.iter().position(|(layer, _)| *layer == panel.layer);
                let board = match at {
                    Some(at) => {
                        let (_, board) = boards.swap_remove(at);
                        board.update(cx, |board, cx| board.set_props(props, window, cx));
                        board
                    }
                    None => {
                        let id = SharedString::from(format!("analyze-keyheatmap-board-{}", panel.layer));
                        cx.new(|cx| KeyboardView::new(id, props, window, cx))
                    }
                };
                self.boards.push((panel.layer, board));
            }
        }
        cx.notify();
    }

    /// Marks the keys of a ranking row on every keyboard.
    fn hover(&mut self, row: Option<(usize, usize)>, cx: &mut Context<Self>) {
        if self.hovered == row {
            return;
        }
        self.hovered = row;
        let Some(shown) = shown(self.model.as_deref()) else { return };
        let entry = row.and_then(|(group, at)| match &shown.ranking {
            Ranking::Count { entries, .. } => entries.get(group)?.get(at),
            Ranking::Flat { .. } => None,
        });
        for (layer, board) in &self.boards {
            let marked: HashSet<Slot> = entry
                .and_then(|(entry, _)| entry.cells_by_layer.get(layer))
                .into_iter()
                .flatten()
                .filter_map(|pos| {
                    let (row, col) = pos.split_once(',')?;
                    let pos = pipette_layout::MatrixPos::new(row.parse().ok()?, col.parse().ok()?);
                    Some(Slot::Key(pos))
                })
                .collect();
            board.update(cx, |board, cx| {
                let mut marks = board.props().marks.clone();
                marks.highlighted = Arc::new(marked);
                board.set_marks(marks, cx);
            });
        }
        cx.notify();
    }

    fn edit(cx: &mut Context<Self>, change: impl Fn(&mut AnalyzeFilters) + 'static) {
        cx.emit(FilterEdit(Rc::new(change)));
    }

    fn click_panel(&mut self, layer: u32, cx: &mut Context<Self>) {
        let Some(shown) = shown(self.model.as_deref()) else { return };
        let result = resolve_keyboard_click(&shown.filters.groups, layer, self.candidate);
        self.candidate = result.merge_candidate;
        if let Some(groups) = result.groups {
            Self::edit(cx, move |filters| filters.heatmap.groups = groups.clone());
        }
        cx.notify();
    }

    fn toggle_layer(&mut self, layer: u32, cx: &mut Context<Self>) {
        let Some(shown) = shown(self.model.as_deref()) else { return };
        let filters = &shown.filters;
        let Some(result) = toggle_layer_selection(&filters.selected_layers, &filters.groups, layer) else {
            return;
        };
        if result.clear_merge_candidate {
            self.candidate = None;
        }
        Self::edit(cx, move |filters| {
            filters.heatmap.selected_layers = result.selected_layers.clone();
            filters.heatmap.groups = result.groups.clone();
        });
    }

    fn mode_toggle(&self, mode: HeatmapMode, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let buttons: Vec<_> = HeatmapMode::ALL
            .iter()
            .map(|&value| {
                let active = value == mode;
                let variant =
                    if active { ButtonVariant::SegmentActive } else { ButtonVariant::SegmentInactive };
                let id = SharedString::from(format!("analyze-keyheatmap-mode-{}", value.as_str()));
                Button::new(id, cx.t(&format!("analyze.keyHeatmap.modeToggle.{}", value.as_str())))
                    .variant(variant)
                    .pressed(active)
                    .on_click(cx.listener(move |_, _, _, cx| {
                        Self::edit(cx, move |filters| filters.heatmap.mode = value);
                    }))
            })
            .collect();
        div()
            .id("analyze-keyheatmap-mode-toggle")
            .test_support()
            .role(Role::Group)
            .aria_label(cx.t("analyze.keyHeatmap.modeToggle.ariaLabel"))
            .flex()
            .rounded(RADIUS_MD)
            .border_rem(1.)
            .border_color(cx.palette().edge)
            .p(rem(2.))
            .children(buttons)
    }

    fn panels(&self, shown: &Shown, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let palette = cx.palette();
        shown
            .panels
            .iter()
            .filter_map(|panel| {
                let (_, board) = self.boards.iter().find(|(layer, _)| *layer == panel.layer)?;
                Some(
                    self.panel(panel, board, window, cx)
                        .border_color(palette.edge)
                        .map(|this| {
                            let Panel { layer, bonded, .. } = *panel;
                            if self.candidate == Some(layer) {
                                this.border_color(palette.accent).bg(with_alpha(palette.accent, 0.05))
                            } else if bonded {
                                this.border_color(palette.accent)
                            } else {
                                this
                            }
                        })
                        .into_any_element(),
                )
            })
            .collect()
    }

    fn panel(
        &self,
        panel: &Panel,
        board: &Entity<KeyboardView>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> + Styled + StatefulInteractiveElement {
        let layer = panel.layer;
        let number = Args::new().with("i", f64::from(layer));
        let name = cx.t_args("analyze.keyHeatmap.layerOption", &number);
        div()
            .id(SharedString::from(format!("analyze-keyheatmap-layer-panel-{layer}")))
            .test_support()
            .role(Role::Button)
            .aria_label(cx.t_args("analyze.keyHeatmap.bondToggle", &number))
            .aria_selected(self.candidate == Some(layer))
            .tab_index(0)
            .flex()
            .flex_col()
            .items_center()
            .gap(space(1.))
            .p(space(1.))
            .rounded(RADIUS_MD)
            .border_rem(2.)
            .on_click(cx.listener(move |this, _, _, cx| this.click_panel(layer, cx)))
            .child(keyboard(board, window, cx))
            .child(
                div()
                    .text_size(TEXT_XS)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.palette().content_muted)
                    .child(SharedString::from(name.to_uppercase())),
            )
    }

    fn layer_toggles(&self, shown: &Shown, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let selected = &shown.filters.selected_layers;
        let buttons: Vec<_> = (0..shown.layers as u32)
            .map(|layer| {
                let active = selected.contains(&layer);
                let variant = if active { ButtonVariant::Primary } else { ButtonVariant::Secondary };
                let name =
                    cx.t_args("analyze.keyHeatmap.layerOption", &Args::new().with("i", f64::from(layer)));
                let id = SharedString::from(format!("analyze-keyheatmap-layer-{layer}"));
                Button::new(id, layer.to_string())
                    .aria_label(name)
                    .variant(variant)
                    .pressed(active)
                    .disabled(!active && selected.len() >= MAX_LAYERS)
                    .text_size(TEXT_XS)
                    .w(rem(32.))
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_layer(layer, cx)))
            })
            .collect();
        div()
            .id("analyze-keyheatmap-layers")
            .test_support()
            .role(Role::Group)
            .aria_label(cx.t("analyze.keyHeatmap.layer"))
            .flex()
            .flex_wrap()
            .justify_end()
            .gap(space(1.))
            .children(buttons)
    }

    /// A select over `options` of values with their names.
    fn select<T: Copy + PartialEq + 'static>(
        &self,
        (id, name): (&'static str, &str),
        options: Vec<(T, SharedString, SharedString)>,
        value: T,
        set: fn(&mut AnalyzeFilters, T),
        cx: &mut Context<Self>,
    ) -> Select {
        let named =
            options.iter().map(|(_, key, name)| SelectOption::new(key.clone(), name.clone())).collect();
        let current =
            options.iter().find(|(v, ..)| *v == value).map_or_else(SharedString::default, |o| o.1.clone());
        let view = cx.entity();
        Select::new(id, cx.t(name), SelectOptions::new(named), current).on_change(
            move |picked: &SharedString, _, cx: &mut App| {
                if let Some(&(value, ..)) = options.iter().find(|(_, key, _)| key == picked) {
                    view.update(cx, |_, cx| Self::edit(cx, move |filters| set(filters, value)));
                }
            },
        )
    }

    fn controls(&self, shown: &Shown, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let filters = &shown.filters;
        let choice = |key: &str, prefix: &str, cx: &Context<Self>| {
            (SharedString::from(key.to_owned()), cx.t(&format!("{prefix}.{key}")))
        };
        let count = (filters.mode == HeatmapMode::Count).then(|| {
            let normalizations = HeatmapNormalization::ALL
                .iter()
                .map(|&v| {
                    let (key, name) = choice(v.as_str(), "analyze.filters.normalizationOption", cx);
                    (v, key, name)
                })
                .collect();
            let modes = AggregateMode::ALL
                .iter()
                .map(|&v| {
                    let (key, name) = choice(v.as_str(), "analyze.keyHeatmap.ranking.aggregateOption", cx);
                    (v, key, name)
                })
                .collect();
            [
                self.select(
                    ("analyze-keyheatmap-normalization", "analyze.filters.normalization"),
                    normalizations,
                    filters.normalization,
                    |f, v| f.heatmap.normalization = v,
                    cx,
                ),
                self.select(
                    ("analyze-keyheatmap-aggregate", "analyze.keyHeatmap.ranking.aggregate"),
                    modes,
                    filters.aggregate_mode,
                    |f, v| f.heatmap.aggregate_mode = v,
                    cx,
                ),
            ]
        });
        let groups = KeyGroupFilter::ALL
            .iter()
            .map(|&v| {
                let (key, name) = choice(v.as_str(), "analyze.keyHeatmap.ranking.keyGroupOption", cx);
                (v, key, name)
            })
            .collect();
        let group = self.select(
            ("analyze-keyheatmap-keygroup", "analyze.keyHeatmap.ranking.keyGroup"),
            groups,
            filters.key_group_filter,
            |f, v| f.heatmap.key_group_filter = v,
            cx,
        );
        let limits = LIMITS
            .iter()
            .map(|&n| (n, SharedString::from(n.to_string()), SharedString::from(n.to_string())))
            .collect();
        let limit = self.select(
            ("analyze-keyheatmap-frequent-used-n", "analyze.keyHeatmap.ranking.frequentUsedN"),
            limits,
            filters.frequent_used_n as u32,
            |f, n| f.heatmap.frequent_used_n = f64::from(n),
            cx,
        );
        let title = cx.t("analyze.keyHeatmap.ranking.frequentUsed");
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(space(2.))
            .child(
                div()
                    .text_size(TEXT_XS)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.palette().content_muted)
                    .child(SharedString::from(title.to_uppercase())),
            )
            .children(count.into_iter().flatten())
            .child(group)
            .child(limit)
    }

    fn ranking(&self, shown: &Shown, cx: &mut Context<Self>) -> AnyElement {
        match &shown.ranking {
            Ranking::Count { groups, entries, show_layer } => {
                self.count_ranking(shown, groups, entries, *show_layer, cx)
            }
            Ranking::Flat { entries, value_name, empty } => flat_ranking(entries, value_name, empty, cx),
        }
    }

    fn count_ranking(
        &self,
        shown: &Shown,
        groups: &[SharedString],
        entries: &[Vec<(pipette_analyze::heatmap::RankingEntry, SharedString)>],
        show_layer: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = cx.palette();
        let longest = entries.iter().map(Vec::len).max().unwrap_or(0);
        let rows = (shown.filters.frequent_used_n as usize).min(longest.max(1));
        // The key, the layer where a group has several, the matrix, the count.
        let width = if show_layer { 432. } else { 352. };
        let column = |cells: Vec<(f32, bool, SharedString)>| {
            div().flex().w(rem(width)).gap(space(2.)).px(space(2.)).py(space(1.)).children(
                cells.into_iter().map(|(w, right, text)| {
                    div().w(rem(w)).truncate().when(right, |this| this.text_right()).child(text)
                }),
            )
        };
        let cells = |key: SharedString, layer: SharedString, matrix: SharedString, count: SharedString| {
            let mut cells = vec![(112., false, key)];
            if show_layer {
                cells.push((72., false, layer));
            }
            cells.push((128., false, matrix));
            cells.push((80., true, count));
            cells
        };
        let number = |n: usize| {
            div().w(rem(40.)).px(space(2.)).py(space(1.)).text_right().child(SharedString::from(if n == 0 {
                String::new()
            } else {
                n.to_string()
            }))
        };
        let head = |key: &str, cx: &Context<Self>| {
            SharedString::from(cx.t(&format!("analyze.keyHeatmap.ranking.{key}")).to_uppercase())
        };
        let names =
            cells(head("colKey", cx), head("colLayer", cx), head("colMatrix", cx), head("colCount", cx));
        let header = div()
            .flex()
            .flex_col()
            .text_color(palette.content_muted)
            .font_weight(FontWeight::SEMIBOLD)
            .child(div().flex().child(number(0)).children(groups.iter().map(|group| {
                div().w(rem(width)).px(space(2.)).py(space(1.)).truncate().child(group.clone())
            })))
            .child(
                div()
                    .flex()
                    .text_size(TEXT_2XS)
                    .border_bottom_rem(1.)
                    .border_color(palette.edge)
                    .child(number(0))
                    .children(groups.iter().map(|_| column(names.clone()))),
            );
        let table =
            div().id("analyze-keyheatmap-ranking").test_support().flex().flex_col().text_size(TEXT_XS);
        if longest == 0 {
            let empty = cx.t("analyze.keyHeatmap.ranking.emptyFrequentUsed");
            return table
                .child(header)
                .child(message("analyze-keyheatmap-ranking-empty", empty, cx))
                .into_any_element();
        }
        let body = (0..rows).map(|at| {
            let entries = entries.iter().enumerate().map(|(group, entries)| {
                let Some((entry, count)) = entries.get(at) else {
                    return div().w(rem(width)).into_any_element();
                };
                let row = column(cells(
                    entry.key_label.clone().into(),
                    entry.layer_label.clone().into(),
                    entry.matrix_label.clone().into(),
                    count.clone(),
                ));
                let spoken = format!("{} {} {count}", entry.key_label, entry.matrix_label);
                row.id(SharedString::from(format!("analyze-keyheatmap-rank-{group}-{at}")))
                    .test_support()
                    .aria_label(spoken)
                    .text_color(palette.content)
                    .when(self.hovered == Some((group, at)), |this| this.bg(with_alpha(palette.accent, 0.1)))
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        if *hovered {
                            this.hover(Some((group, at)), cx);
                        } else if this.hovered == Some((group, at)) {
                            this.hover(None, cx);
                        }
                    }))
                    .into_any_element()
            });
            div()
                .flex()
                .when(at % 2 == 1, |this| this.bg(with_alpha(palette.surface_dim, 0.4)))
                .child(number(at + 1).text_color(palette.content_muted))
                .children(entries)
        });
        table.child(header).children(body).into_any_element()
    }
}

/// The ranking of the averages.
fn flat_ranking(
    entries: &[[SharedString; 3]],
    value_name: &SharedString,
    empty: &SharedString,
    cx: &Context<HeatmapView>,
) -> AnyElement {
    let palette = cx.palette();
    let row = |rank: SharedString, cells: [SharedString; 3]| {
        let [key, value, count] = cells;
        let cell =
            |w: f32, text: SharedString| div().w(rem(w)).px(space(2.)).py(space(1.)).truncate().child(text);
        div()
            .flex()
            .child(cell(40., rank).text_right().text_color(palette.content_muted))
            .child(cell(112., key))
            .child(cell(96., value).text_right())
            .child(cell(96., count).text_right())
    };
    let upper = |text: SharedString| SharedString::from(text.to_uppercase());
    let header = row(
        SharedString::default(),
        [
            upper(cx.t("analyze.keyHeatmap.ranking.colKey")),
            upper(value_name.clone()),
            upper(cx.t("analyze.keyHeatmap.ranking.colCount")),
        ],
    )
    .text_size(TEXT_2XS)
    .font_weight(FontWeight::SEMIBOLD)
    .text_color(palette.content_muted)
    .border_bottom_rem(1.)
    .border_color(palette.edge);
    let table = div().id("analyze-keyheatmap-ranking").test_support().flex().flex_col().text_size(TEXT_XS);
    if entries.is_empty() {
        return table
            .child(header)
            .child(message("analyze-keyheatmap-ranking-empty", empty.clone(), cx))
            .into_any_element();
    }
    let body = entries.iter().enumerate().map(|(at, cells)| {
        let spoken = cells.join(" ");
        row((at + 1).to_string().into(), cells.clone())
            .id(SharedString::from(format!("analyze-keyheatmap-rank-0-{at}")))
            .test_support()
            .aria_label(spoken)
            .when(at % 2 == 1, |this| this.bg(with_alpha(palette.surface_dim, 0.4)))
    });
    table.child(header).children(body).into_any_element()
}

impl Render for HeatmapView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.model.clone();
        let Some(shown) = shown(model.as_deref()) else { return div().into_any_element() };
        let panels = self.panels(shown, window, cx);
        let grid = match panels.len() {
            1 => div().flex().justify_center().children(panels),
            _ => {
                let centred = panels.into_iter().map(|panel| div().flex().justify_center().child(panel));
                div().grid().grid_cols(2).gap(space(2.)).children(centred)
            }
        };
        let toggle = self.mode_toggle(shown.filters.mode, cx);
        let notes = shown
            .notes
            .iter()
            .map(|note| div().text_size(TEXT_2XS).text_color(cx.palette().content_muted).child(note.clone()));
        let notes = div()
            .id("analyze-keyheatmap-notes")
            .test_support()
            .aria_label(shown.notes.join(" "))
            .flex()
            .flex_col()
            .gap(rem(2.))
            .children(notes);
        div()
            .id("analyze-keyheatmap-chart")
            .test_support()
            .flex()
            .flex_col()
            .gap(space(3.))
            .child(div().flex().justify_end().child(toggle))
            .child(grid)
            .child(self.layer_toggles(shown, cx))
            .child(self.controls(shown, cx))
            .children((!shown.notes.is_empty()).then_some(notes))
            .child(self.ranking(shown, cx))
            .into_any_element()
    }
}
