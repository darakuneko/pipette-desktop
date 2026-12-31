// SPDX-License-Identifier: GPL-2.0-or-later
//! What the screen shows for the answers it has: the header's state and the
//! view, built off the window's thread once all of its rows are in.

use super::*;

/// What a tab says while its rows are read.
fn loading_key(tab: AnalysisTab) -> &'static str {
    match tab {
        AnalysisTab::Bigrams => "analyze.bigrams.loading",
        AnalysisTab::LayoutComparison => "analyze.layoutComparison.loading",
        _ => "common.loading",
    }
}

impl AnalyzeScreen {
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

    pub(super) fn content(
        &mut self,
        wanted: &[Query],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Content {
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

    /// The conditions the chip sums up.
    pub(super) fn condition_labels(&self) -> FilterConditionLabels {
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
        filter_condition_labels(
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
        )
    }

    pub(super) fn header_state(&self) -> HeaderState {
        let state = &self.state;
        let labels = self.condition_labels();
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
            store_open: self.store_open,
            // The one filtered run of the connected keyboard can be seen in
            // its typing test.
            run: state
                .filters
                .as_ref()
                .map(|f| f.effective(Some(state.tab)))
                .filter(|_| self.connected.as_ref().is_some_and(|(uid, _)| Some(uid) == state.uid.as_ref()))
                .and_then(|f| match f.run_id_scopes.as_slice() {
                    [run_id] => Some(run_id.clone()),
                    _ => None,
                }),
            fingers: matches!(
                state.tab,
                AnalysisTab::Summary
                    | AnalysisTab::Ergonomics
                    | AnalysisTab::Bigrams
                    | AnalysisTab::LayoutComparison
            ) && state.layers > 0
                && state.filters.as_ref().is_some_and(|f| snapshot_applies(&f.device_scopes)),
            layouts: match self.queries.get(&Query::KeyLabels).map(Arc::as_ref) {
                Some(Data::KeyLabels(layouts)) => layouts.clone(),
                _ => Vec::new(),
            },
        }
    }
}
