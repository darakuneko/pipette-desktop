// SPDX-License-Identifier: GPL-2.0-or-later
//! What the user does on the screen, and the writes of the keyboard's
//! settings it leads to.

use super::*;

/// The patch of `analyze` that saves `filters`, made from the stored one.
fn filters_patch(
    field: &str,
    filters: &AnalyzeFilters,
    analyze: Option<&Value>,
    month: &str,
) -> Option<Value> {
    let stored = analyze.and_then(Value::as_object).and_then(|o| o.get(field));
    let mut patch = Object::new();
    patch.insert(field, filters.write_back(stored, month)?);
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

impl AnalyzeScreen {
    /// Writes a change of `analyze` and shows it at once. `make` is given the
    /// stored `analyze` and answers the fields to set.
    pub(super) fn save_analyze(
        &mut self,
        make: impl Fn(Option<&Value>) -> Option<Value> + Send + Sync + 'static,
    ) {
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

    pub(super) fn save_filters(&mut self, cx: &mut Context<Self>) {
        let Some(filters) = self.state.filters.clone() else { return };
        let month = to_local_month(&self.format.zone, self.now_ms());
        let field = self.state.filters_field();
        self.save_analyze(move |analyze| filters_patch(field, &filters, analyze, &month));
        cx.notify();
    }

    pub(super) fn change_filters(
        &mut self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut AnalyzeFilters),
    ) {
        let Some(filters) = &mut self.state.filters else { return };
        let before = filters.clone();
        change(filters);
        // The rankings of the other n-gram start from their own order.
        let another_gram = filters.bigrams.gram != before.bigrams.gram;
        if *filters != before {
            self.save_filters(cx);
        }
        if another_gram {
            let fresh = BigramSorts::default();
            self.sorts = BigramSorts { top: fresh.top, slow: fresh.slow, ..self.sorts };
        }
    }

    pub(super) fn edit_filters(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut AnalyzeFilters),
    ) {
        self.change_filters(cx, change);
        self.clamp();
        self.refresh(window, cx);
    }

    pub(super) fn on_header(
        &mut self,
        _: &Entity<HeaderView>,
        event: &HeaderEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match *event {
            HeaderEvent::Tab(tab) => self.show_tab(tab, window, cx),
            HeaderEvent::Fingers => self.open_fingers(window, cx),
            HeaderEvent::OpenRunTimeline(ref run_id) => {
                cx.emit(AnalyzeEvent::OpenRunTimeline(run_id.clone()));
            }
            HeaderEvent::ToggleStore => self.set_store_open(!self.store_open, window, cx),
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

    pub(super) fn on_pane(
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

    pub(super) fn open(&mut self, view: AnyView, events: Subscription, cx: &mut Context<Self>) {
        self.modal = Some(Dialog { view, _events: events });
        self.tip.update(cx, ChartTip::clear);
        cx.notify();
    }

    fn open_fingers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let layout = self.keymap().and_then(|keymap| keymap.layout.as_ref());
        let keys: Arc<[KleKey]> = match layout {
            Some(layout) => visible_keys(&layout.keys, &LayoutOptionValues::default()).into(),
            None => Arc::from(Vec::new()),
        };
        let analyze = self.stored().and_then(|s| s.analyze.as_ref());
        let assigned = pane_prefs(analyze).finger_assignments;
        let (catalog, theme) = (self.format.catalog.clone(), self.theme);
        let shown = assigned.clone();
        let modal = cx.new(|cx| FingerModal::new(catalog, theme, keys, assigned, window, cx));
        let events = cx.subscribe_in(&modal, window, move |this, _, event: &FingerEvent, window, cx| {
            this.modal = None;
            if let FingerEvent::Save(assigned) = event {
                this.save_fingers(&shown, assigned, window, cx);
            }
            cx.notify();
        });
        self.open(modal.into(), events, cx);
    }

    /// Saves what the dialog changed of the `shown` assignments, on top of the
    /// stored ones: those are not what was shown when the settings could not
    /// be read, or when a sync has brought others meanwhile. A key without one
    /// takes the finger its place suggests.
    fn save_fingers(
        &mut self,
        shown: &FingerAssignments,
        assigned: &FingerAssignments,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = |pos: &str| JsString::from(pos);
        let set: Vec<(JsString, Value)> = assigned
            .iter()
            .filter(|(pos, finger)| shown.get(*pos) != Some(*finger))
            .map(|(pos, finger)| (text(pos), Value::from(finger.as_str())))
            .collect();
        let removed: Vec<JsString> =
            shown.keys().filter(|pos| !assigned.contains_key(*pos)).map(|pos| text(pos)).collect();
        self.save_analyze(move |analyze| {
            let stored = analyze.and_then(Value::as_object).and_then(|a| a.get("fingerAssignments"));
            let mut fingers: Object = stored
                .and_then(Value::as_object)
                .map(|stored| {
                    stored
                        .iter()
                        .filter(|(pos, _)| !removed.contains(pos))
                        .map(|(pos, finger)| (pos.clone(), finger.clone()))
                        .collect()
                })
                .unwrap_or_default();
            for (pos, finger) in &set {
                fingers.insert(pos.clone(), finger.clone());
            }
            let mut patch = Object::new();
            patch.insert("fingerAssignments", Value::Object(fingers));
            Some(patch.into())
        });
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
        self.open(modal.into(), events, cx);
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
