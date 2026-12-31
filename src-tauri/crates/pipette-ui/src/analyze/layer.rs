// SPDX-License-Identifier: GPL-2.0-or-later
//! The Layer tab: beside each other the keystrokes of each layer and how
//! often a layer key reached it.

use std::sync::Arc;

use gpui_kit::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div,
};
use pipette_analyze::chart::Axis;
use pipette_analyze::color::{Color, Token};
use pipette_analyze::filters::LayerViewMode;
use pipette_analyze::layer::{LayerChart, LayerChartInput, layer_chart, layer_chart_height, layer_label};

use super::chart::{HBar, HBarData, hbar};
use super::model::{Format, Input};
use super::pane::{PaneEvent, PaneView, message};
use crate::components::{Select, SelectOption, SelectOptions};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_SM, TEXT_SM, TEXT_XS, space};
use crate::theme::ActivePalette as _;

/// The room of the layer names.
const NAMES: f32 = 120.;

pub enum Column {
    /// Why there is nothing to draw: the key of the notice.
    Empty(&'static str),
    Shown {
        data: Arc<HBarData>,
        height: f32,
    },
}

pub struct LayerModel {
    pub keystrokes: Column,
    pub activations: Column,
    /// The picked base layer and the names of the layers to pick from, when
    /// there is more than one.
    pub base: Option<(u32, Vec<SharedString>)>,
}

fn column(chart: LayerChart) -> Column {
    if let Some(key) = chart.empty_key {
        return Column::Empty(key);
    }
    let bars = chart.bars;
    let axis = Axis::from_zero(bars.iter().map(|b| b.value), true).unwrap_or_else(|| Axis::fixed(0., 1.));
    let ticks = axis.ticks.iter().map(|&v| pipette_stats::js::number(v).into()).collect();
    let height = layer_chart_height(bars.len()) as f32;
    let color = Color::Token(Token::Accent);
    let data = HBarData {
        names: bars.iter().map(|b| SharedString::from(b.axis_label.clone())).collect(),
        bars: bars.iter().map(|b| vec![HBar { from: 0., to: b.value, color }]).collect(),
        axis,
        ticks,
        tooltips: chart.tooltips,
        names_width: NAMES,
        font: 11.,
        ends: Vec::new(),
        row_lines: true,
    };
    Column::Shown { data: Arc::new(data), height }
}

pub fn build(input: &Input, format: &Format) -> LayerModel {
    let snapshot = input.keymap();
    let layer_names = input.rows.stored().map_or(&[][..], |s| &s.layer_names);
    let chart = |view_mode| {
        column(layer_chart(
            &format.catalog,
            format.locale,
            &LayerChartInput {
                view_mode,
                rows: input.rows.layer_usage(),
                cells: input.rows.matrix(),
                snapshot,
                layer_names,
                base_layer: input.base_layer,
            },
        ))
    };
    let layers = snapshot.map_or(0, |s| s.layers);
    let base = (layers > 1).then(|| {
        let names = (0..layers as u32).map(|i| layer_label(&format.catalog, i).into()).collect();
        (input.base_layer, names)
    });
    LayerModel {
        keystrokes: chart(LayerViewMode::Keystrokes),
        activations: chart(LayerViewMode::Activations),
        base,
    }
}

impl PaneView {
    fn base_layer(&self, base: u32, names: &[SharedString], cx: &mut Context<Self>) -> gpui_kit::Div {
        let label = cx.t("analyze.filters.layerBaseLayer");
        let options = names
            .iter()
            .enumerate()
            .map(|(layer, name)| SelectOption::new(layer.to_string(), name.clone()))
            .collect();
        let view = cx.entity();
        let select = Select::new(
            "analyze-filter-layer-base-layer",
            label.clone(),
            SelectOptions::new(options),
            base.to_string(),
        )
        .on_change(move |picked: &SharedString, _, cx| {
            if let Ok(layer) = picked.parse::<u32>() {
                view.update(cx, |_, cx| {
                    cx.emit(PaneEvent::edit(move |filters| filters.layer.base_layer = layer));
                });
            }
        });
        div()
            .flex()
            .items_center()
            .gap(space(1.5))
            .text_size(TEXT_XS)
            .font_weight(FontWeight::NORMAL)
            .text_color(cx.palette().content_muted)
            .child(label)
            .child(select)
    }

    fn layer_column(
        &self,
        (id, title): (&'static str, &str),
        column: &Column,
        control: Option<gpui_kit::Div>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let heading = div()
            .flex()
            .items_center()
            .gap(space(3.))
            .text_size(TEXT_SM)
            .line_height(LINE_SM)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(cx.palette().content_secondary)
            .child(cx.t(title))
            .children(control);
        let body = match column {
            Column::Empty(key) => {
                let id = if id == "analyze-layer-keystrokes" {
                    "analyze-layer-keystrokes-empty"
                } else {
                    "analyze-layer-activations-empty"
                };
                message(id, cx.t(key), cx)
            }
            Column::Shown { data, height } => {
                hbar(format!("{id}-chart").into(), data, *height, &self.tip).into_any_element()
            }
        };
        div()
            .id(id)
            .test_support()
            .flex()
            .flex_col()
            .flex_1()
            .gap(space(2.))
            .h_full()
            .min_w_0()
            .overflow_y_scroll()
            .child(heading)
            .child(body)
            .into_any_element()
    }

    pub(super) fn layer(&self, model: &LayerModel, cx: &mut Context<Self>) -> AnyElement {
        let base = model.base.as_ref().map(|(base, names)| self.base_layer(*base, names, cx));
        let keystrokes = ("analyze-layer-keystrokes", "analyze.layer.title");
        let keystrokes = self.layer_column(keystrokes, &model.keystrokes, None, cx);
        let activations = ("analyze-layer-activations", "analyze.layer.activationsTitle");
        let activations = self.layer_column(activations, &model.activations, base, cx);
        div().flex().h_full().gap(space(4.)).child(keystrokes).child(activations).into_any_element()
    }
}
