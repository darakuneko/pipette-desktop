// SPDX-License-Identifier: GPL-2.0-or-later
//! The saved search conditions and the export: what the panel asks of the
//! screen, and the conditions both are made of.

use super::*;

impl AnalyzeScreen {
    /// The conditions of the shown view, as a saved entry and an export say
    /// them.
    fn conditions_in_words(&self) -> Conditions {
        let labels = self.condition_labels();
        let effective = self.state.filters.as_ref().map(|f| f.effective(Some(self.state.tab)));
        let apps = effective.as_ref().map_or(&[][..], |f| &f.app_scopes);
        let app = match apps {
            [] => self.format.catalog.t("analyze.filters.appOption.none", &Args::new()),
            apps => apps.join(", "),
        };
        let applies = effective.as_ref().is_some_and(|f| snapshot_applies(&f.device_scopes));
        let latest = match self.saved_ats().map(Arc::as_ref) {
            Some(Data::Snapshots(saved_ats)) => saved_ats.iter().copied().reduce(f64::max),
            _ => None,
        };
        let keymap = match self.keymap().filter(|_| applies) {
            None => "—".to_owned(),
            Some(_) => match self.state.snapshot_saved_at.filter(|&at| Some(at) != latest) {
                Some(at) => format_date_time_ms(&self.format.zone, at),
                None => self.format.catalog.t("analyze.snapshotTimeline.current", &Args::new()),
            },
        };
        Conditions { device: labels.device_label, app, keymap, range: labels.period_label }
    }

    /// What an export would write now; `None` until the keyboard's filters
    /// are read.
    fn export_context(&self) -> Option<ExportContext> {
        let filters = self.state.filters.as_ref()?.effective(Some(self.state.tab));
        let scope = self.state.scope()?;
        let kb = self.keyboards()?.iter().find(|kb| kb.uid == scope.uid)?;
        let machine = match &scope.device {
            DeviceScope::All => "all".to_owned(),
            DeviceScope::Hash(hash) => hash.clone(),
            DeviceScope::Own => {
                let uid = scope.uid.clone();
                match self.queries.get(&Query::Devices { uid }).map(Arc::as_ref) {
                    Some(Data::Devices(devices)) => {
                        devices.own.as_ref().map_or_else(String::new, |own| own.machine_hash.clone())
                    }
                    _ => String::new(),
                }
            }
        };
        let window = self.state.range.into();
        let snapshot = self.queries.get(&Query::Snapshot { uid: scope.uid.clone(), window });
        let snapshot = snapshot.filter(|_| snapshot_applies(&filters.device_scopes)).cloned();
        let analyze = self.stored().and_then(|s| s.analyze.as_ref());
        Some(ExportContext {
            keyboard_name: kb.product_name.clone(),
            machine,
            range: self.state.range,
            fingers: pane_prefs(analyze).finger_assignments,
            snapshot,
            conditions: self.conditions_in_words(),
            scope,
            filters,
        })
    }

    /// Brings the panel and an open export dialog up to what is shown.
    pub(super) fn follow_saved(&mut self, cx: &mut Context<Self>) {
        let uid = self.state.uid.clone();
        let exportable = uid.is_some() && self.state.filters.is_some();
        self.store.update(cx, |store, cx| {
            store.set_keyboard(uid, cx);
            store.set_exportable(exportable, cx);
        });
        if let Some(modal) = self.export.upgrade()
            && let Some(context) = self.export_context()
        {
            modal.update(cx, |modal, cx| modal.set_context(context, cx));
        }
    }

    pub(super) fn set_store_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.store_open != open {
            self.store_open = open;
            self.store.update(cx, |store, cx| store.set_open(open, cx));
            self.refresh(window, cx);
        }
    }

    pub(super) fn on_store(
        &mut self,
        _: &Entity<StorePanel>,
        event: &StoreEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            StoreEvent::Submit { label, replace } => {
                self.save_condition(label.clone(), replace.clone(), cx);
            }
            StoreEvent::Load(id) => self.load_condition(id.clone(), false, window, cx),
            StoreEvent::Export(id) => self.load_condition(id.clone(), true, window, cx),
            StoreEvent::ExportShown => self.open_export(window, cx),
            StoreEvent::Close => self.set_store_open(false, window, cx),
        }
    }

    fn save_condition(&mut self, label: String, replace: Option<String>, cx: &mut Context<Self>) {
        let Some(filters) = self.state.filters.clone() else { return };
        let (tab, range) = (self.state.tab, self.state.range);
        let month = to_local_month(&self.format.zone, self.now_ms());
        let words = self.conditions_in_words();
        let summary = filter_snapshot_summary(&words.device, &words.app, &words.keymap, &words.range);
        let written: Written =
            Box::new(move |previous| (filter_snapshot_json(tab, range, &filters, previous, &month), summary));
        self.store.update(cx, |store, cx| store.save(label, replace, written, cx));
    }

    /// Loads the condition `id` over the shown filters, onto the Summary; then
    /// opens its export when `export` asks.
    fn load_condition(&mut self, id: String, export: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(uid) = self.state.uid.clone() else { return };
        let answer = self.ports.conditions.load(uid.clone(), id);
        self.store.update(cx, |store, cx| store.set_loading(true, cx));
        cx.spawn_in(window, async move |this, cx| {
            let answer = answer.await;
            this.update_in(cx, |this, window, cx| {
                this.store.update(cx, |store, cx| store.set_loading(false, cx));
                // Another keyboard was chosen meanwhile.
                if this.state.uid.as_deref() != Some(&uid) {
                    return;
                }
                let read = answer
                    .map_err(|err| format!("{err:?}"))
                    .and_then(|text| parse_filter_snapshot(&text).map_err(|err| err.key().to_owned()));
                match read {
                    Ok(payload) => {
                        this.apply_condition(&payload, window, cx);
                        if export {
                            this.open_export(window, cx);
                        }
                    }
                    Err(err) => log::warn!("[analyze] a saved condition could not be loaded: {err}"),
                }
            })
            .ok();
        })
        .detach();
    }

    fn apply_condition(
        &mut self,
        payload: &FilterSnapshotPayload,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(filters) = &mut self.state.filters else { return };
        *filters = apply_filter_snapshot(filters, payload);
        self.state.range = whole(payload.range);
        // A change of tab keeps the period within the picked keymap's time.
        if self.state.tab != AnalysisTab::Summary {
            self.state.tab = AnalysisTab::Summary;
            self.clamp();
        }
        self.save_filters(cx);
        self.refresh(window, cx);
    }

    fn open_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(context) = self.export_context() else { return };
        let services = Arc::clone(&self.ports.services);
        let format = self.format.clone();
        let modal = cx.new(|_| ExportModal::new(services, format, context));
        self.export = modal.downgrade();
        let events = cx.subscribe_in(&modal, window, |this, _, _: &ExportEvent, _, cx| {
            this.modal = None;
            cx.notify();
        });
        self.open(modal.into(), events, cx);
    }
}
