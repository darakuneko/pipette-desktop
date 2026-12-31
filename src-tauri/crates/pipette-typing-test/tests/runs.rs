// SPDX-License-Identifier: GPL-2.0-or-later
//! Replays the whole runs recorded from the TypeScript hooks
//! (scripts/port-goldens/pipette-typing-test-runs.ts) and compares after
//! every event: the state, the guides, the figures, the analytics events and
//! the saved results and run logs.

mod common;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

use common::*;
use pipette_js_json::{JsString, Object, Value};
use pipette_keycodes::KeycodeTable;
use pipette_stats::LocalZone;
use pipette_typing_test::config::{InputMethod, TypingTestConfig};
use pipette_typing_test::entropy::Entropy;
use pipette_typing_test::host::{
    AnalyticsKeyboard, Event, HostOptions, HostSetup, MatrixPoll, Outcome, TypingTestHost,
};
use pipette_typing_test::kana_input::{KanaGuide, KanaUnit};
use pipette_typing_test::key::{KeyEvent, PhysicalKey};
use pipette_typing_test::matrix::layers::MatrixKey;
use pipette_typing_test::memory::TypingTestMemory;
use pipette_typing_test::results::TypingTestResult;
use pipette_typing_test::run_log::RunKeystrokeLog;
use pipette_typing_test::run_state::{RunStatus, TypingTestState};
use pipette_typing_test::typing_test::{Load, PendingRun, Resource};
use pipette_typing_test::view_model::LineSnapshot;
use pipette_typing_test::weak_spot::timing::extract_token_intervals;
use pipette_typing_test::words::library::TextLibrary;
use pipette_typing_test::words::weighting::WeakSpotInputMethod;

/// The recorded draws, shared with the host that takes them.
#[derive(Clone, Default)]
struct Draws(Arc<Mutex<Replay>>);

impl Entropy for Draws {
    fn random(&mut self) -> f64 {
        self.0.lock().expect("draws").random()
    }

    fn run_id(&mut self) -> String {
        self.0.lock().expect("draws").run_id()
    }
}

/// What the hooks showed, as the recorder flattens it.
type Flat = BTreeMap<String, Value>;

fn put(flat: &mut Flat, prefix: &str, value: Option<Value>) {
    let Some(Value::Object(object)) = value else {
        flat.insert(prefix.to_owned(), Value::Null);
        return;
    };
    flat.insert(prefix.to_owned(), Value::Bool(true));
    for (key, value) in object.iter() {
        flat.insert(format!("{prefix}.{}", key.to_string_lossy()), value.clone());
    }
}

fn object<const N: usize>(entries: [(&str, Value); N]) -> Value {
    Value::Object(entries.into_iter().collect::<Object>())
}

fn strings_value(items: &[JsString]) -> Value {
    Value::Array(items.iter().cloned().map(Value::String).collect())
}

fn optional(value: Option<f64>) -> Value {
    value.map_or(Value::Null, Value::Number)
}

fn kana_unit(unit: &KanaUnit) -> Value {
    let strokes = unit.strokes.as_ref().map_or(Value::Null, |strokes| {
        Value::Array(
            strokes
                .iter()
                .map(|s| object([("code", s.key.code().into()), ("shift", s.shift.into())]))
                .collect(),
        )
    });
    object([
        ("char", Value::String(unit.char.clone())),
        ("strokes", strokes),
        ("needsShift", unit.needs_shift.into()),
    ])
}

fn kana_value(guide: KanaGuide) -> Value {
    let units = |units: &[KanaUnit]| Value::Array(units.iter().map(kana_unit).collect());
    object([
        ("remaining", units(guide.remaining())),
        ("kanaCompleted", Value::Number(guide.kana_completed as f64)),
        ("words", Value::Array(guide.words.iter().map(|w| units(w)).collect())),
        ("lineCount", Value::Number(guide.line_count)),
        ("showRow", guide.show_row.into()),
    ])
}

/// The metrics as React memoizes them: each keeps its value until what it
/// is computed from changes.
#[derive(Default)]
struct Memo {
    values: HashMap<&'static str, (String, Value)>,
    ticks: u32,
}

impl Memo {
    fn update(&mut self, test: &TypingTestHost, now: f64) {
        let state = test.state();
        let m = test.metrics(now);
        let (start, end, tick) = (state.start_time, state.end_time, self.ticks);
        let timed = format!("{start:?}{end:?}{}{tick}", state.correct_chars);
        let entries = [
            ("wpm", timed.clone(), Value::Number(m.wpm)),
            ("kpm", timed, Value::Number(m.kpm)),
            (
                "accuracy",
                format!("{}|{}", state.correct_chars, state.incorrect_chars),
                Value::Number(m.accuracy),
            ),
            (
                "kspc",
                format!("{}{}{}", state.kspc_uncomputable, state.total_keystrokes, state.confirmed_chars),
                optional(m.kspc),
            ),
            ("elapsedSeconds", format!("{start:?}{end:?}{tick}"), Value::Number(m.elapsed_seconds)),
            (
                "remainingSeconds",
                format!("{:?}{start:?}{end:?}{tick}", test.config()),
                optional(m.remaining_seconds),
            ),
        ];
        for (name, deps, value) in entries {
            if self.values.get(name).is_none_or(|(old, _)| *old != deps) {
                self.values.insert(name, (deps, value));
            }
        }
    }

    fn value(&self) -> Value {
        Value::Object(self.values.iter().map(|(name, (_, v))| (*name, v.clone())).collect())
    }
}

#[derive(Default)]
struct Outputs {
    events: Vec<String>,
    results: Vec<String>,
    renames: Vec<(String, String)>,
    logs: Vec<(String, String)>,
    flushes: Vec<String>,
    rec_keystrokes: u32,
    memory_cleared: u32,
}

impl Outputs {
    fn value(&self) -> Value {
        let texts = |items: &[String]| Value::Array(items.iter().map(|s| Value::from(s.as_str())).collect());
        let pairs = |items: &[(String, String)]| {
            Value::Array(
                items.iter().map(|(a, b)| Value::Array(vec![a.as_str().into(), b.as_str().into()])).collect(),
            )
        };
        object([
            ("events", texts(&self.events)),
            ("results", texts(&self.results)),
            ("renames", pairs(&self.renames)),
            ("logs", pairs(&self.logs)),
            ("flushes", texts(&self.flushes)),
            ("recKeystrokes", Value::Number(self.rec_keystrokes.into())),
            ("memoryCleared", Value::Number(self.memory_cleared.into())),
        ])
    }
}

struct Run<'a> {
    data: &'a Value,
    scenario: &'a Value,
    host: TypingTestHost,
    draws: Draws,
    saved_memory: Option<TypingTestMemory>,
    keycodes: Arc<KeycodeTable>,
    keymap: HashMap<(u32, u32, u32), u16>,
    memo: Memo,
    out: Outputs,
    /// The pauses that kept romaji keystrokes.
    memory_romaji: usize,
}

impl Run<'_> {
    /// Sends one event and keeps what the application would do with it.
    fn send(&mut self, event: Event<'_>, now: f64) -> Load {
        let outcome = self.host.handle(event, at(now));
        self.take(outcome)
    }

    fn take(&mut self, outcome: Outcome) -> Load {
        self.out.events.extend(outcome.events.iter().map(pipette_js_json::stringify));
        self.out.rec_keystrokes += outcome.rec_keystrokes;
        self.out.results.extend(outcome.save_result.map(|r| pipette_js_json::stringify(&r.to_value())));
        self.out.renames.extend(outcome.rename);
        self.out.flushes.extend(outcome.flush_uid);
        self.out.logs.extend(outcome.save_log.map(|(uid, log)| (uid, log.to_json())));
        if outcome.clear_memory && self.saved_memory.take().is_some() {
            self.out.memory_cleared += 1;
        }
        if outcome.save_memory.is_some() {
            self.saved_memory = outcome.save_memory;
        }
        outcome.load
    }

    /// What follows a change of the test: the render.
    fn after_change(&mut self, now: f64) {
        let state = self.host.state();
        let lines = LineSnapshot {
            run_id: state.run_id.clone(),
            word_count: state.words.len(),
            lines: opt_number(get(self.scenario, "lineWidth")).map(|width| {
                let width = width as usize;
                (0..state.words.len()).collect::<Vec<_>>().chunks(width).map(<[usize]>::to_vec).collect()
            }),
        };
        self.send(Event::Lines(Some(lines)), now);
        self.memo.update(&self.host, now);
    }

    /// Loads what a run waits for, as the application would.
    fn finish_load(&mut self, mut load: Load, now: f64) {
        while let Load::Needs(pending) = load {
            let pending: PendingRun = *pending;
            let ticket = pending.ticket;
            let library = self.host.library_mut();
            match &pending.resource {
                Resource::Language(name) if name == "broken" => {
                    self.send(Event::LoadFailed(Box::new(pending)), now);
                    return;
                }
                Resource::Language(name) => {
                    let data = get(get(self.data, "languages"), name);
                    library.insert_language(name, data);
                }
                Resource::TatoebaPack(name) => {
                    let data = get(get(self.data, "tatoeba"), name);
                    library.insert_tatoeba_pack(name, data);
                }
                Resource::FileImport(id) => {
                    let record = get(get(self.data, "fileImports"), id);
                    library.insert_file_import(ticket, id, record);
                }
            }
            load = self.send(Event::Loaded(Box::new(pending)), now);
        }
    }

    fn run_step(&mut self, event: Event<'_>, now: f64) {
        let load = self.send(event, now);
        self.finish_load(load, now);
    }

    fn apply(&mut self, step: &Value, now: f64) {
        let data_text = || js(get(step, "data"));
        match text(get(step, "op")) {
            "none" => {}
            "key" => {
                let code = get(step, "code").as_str();
                let event = KeyEvent {
                    key: text(get(step, "key")).to_owned(),
                    code: code.map(|c| PhysicalKey::from_code(c).unwrap_or(PhysicalKey::Unidentified)),
                    ctrl: boolean(get(step, "ctrl")),
                    alt: boolean(get(step, "alt")),
                    meta: boolean(get(step, "meta")),
                    shift: boolean(get(step, "shift")),
                    repeat: false,
                };
                self.run_step(Event::Key(event), now);
            }
            "compositionStart" => self.run_step(Event::CompositionStart, now),
            "compositionUpdate" => self.run_step(Event::CompositionUpdate(data_text()), now),
            "compositionEnd" => self.run_step(Event::CompositionEnd(data_text()), now),
            "insert" => self.run_step(Event::InsertedText(js(get(step, "text"))), now),
            "restart" => self.run_step(Event::Restart { countdown: false }, now),
            "restartWithCountdown" => self.run_step(Event::Restart { countdown: true }, now),
            "setConfig" => {
                let config = TypingTestConfig::from_value(get(step, "config")).expect("config");
                self.run_step(Event::SetConfig(config), now);
            }
            "setLanguage" => {
                let language = text(get(step, "language")).to_owned();
                self.run_step(Event::SetLanguage(language), now);
            }
            "setBaseLayer" => self.run_step(Event::SetBaseLayer(number(get(step, "layer")) as u32), now),
            "setFocus" => self.run_step(Event::Focus(boolean(get(step, "focused"))), now),
            "pause" => {
                let outcome = self.host.handle(Event::Pause, at(now));
                let written = outcome.save_memory.as_ref().map(|memory| {
                    let mut recorded = memory.clone();
                    if !recorded.romaji_keystrokes.is_empty() {
                        self.memory_romaji += 1;
                        recorded.romaji_keystrokes = "".into();
                    }
                    pipette_js_json::stringify(&recorded.to_value())
                });
                assert_eq!(written.as_deref(), get(step, "memory").as_str(), "pause at {now}");
                self.take(outcome);
            }
            "restore" => {
                let parsed = pipette_js_json::parse(text(get(step, "memory"))).expect("memory");
                let memory = TypingTestMemory::from_value(&parsed).expect("memory");
                self.run_step(Event::Restore { memory, resume: boolean(get(step, "resume")) }, now);
            }
            "name" => self.run_step(Event::Name(text(get(step, "name")).to_owned()), now),
            "reset" => self.run_step(Event::MatrixReset { held: None }, now),
            "frame" => {
                let pressed: BTreeSet<MatrixKey> = array(get(step, "pressed"))
                    .iter()
                    .map(|k| (number(&array(k)[0]) as u32, number(&array(k)[1]) as u32))
                    .collect();
                let (keymap, keycodes) = (self.keymap.clone(), self.keycodes.clone());
                let poll = MatrixPoll {
                    pressed: &pressed,
                    keymap: &keymap,
                    keycodes: &keycodes,
                    tapping_term_ms: opt_number(get(self.scenario, "tappingTerm")),
                    ambient: boolean(get(step, "ambient")),
                };
                self.run_step(Event::Matrix(poll), now);
            }
            other => panic!("unknown op {other}"),
        }
    }

    fn observe(&mut self, zone_now: f64) -> Flat {
        let mut flat = Flat::new();
        put(&mut flat, "state", Some(self.host.state().to_value()));
        let romaji = self.host.romaji_guide().map(|g| {
            let due = g.next_word_due;
            let mut guide = object([
                ("typed", Value::String(g.typed)),
                ("remaining", Value::String(g.remaining)),
                ("kanaCompleted", Value::Number(g.kana_completed as f64)),
                ("words", strings_value(&g.words)),
                ("lineCount", Value::Number(g.line_count)),
                ("showRow", g.show_row.into()),
            ]);
            // Left out unless set, as the recorded guides have it.
            if due && let Value::Object(guide) = &mut guide {
                guide.insert("nextWordDue", Value::Bool(true));
            }
            guide
        });
        put(&mut flat, "romaji", romaji);
        put(&mut flat, "kana", self.host.kana_guide().map(kana_value));
        let gate = self.host.weak_spot_gate(at(zone_now));
        let mut entries: Object =
            [("applicable", Value::Bool(gate.applicable)), ("status", gate.status.as_str().into())]
                .into_iter()
                .collect();
        if let Some(tokens) = &gate.top_weak_tokens {
            entries.insert("topWeakTokens", strings_value(tokens));
        }
        if let Some(count) = gate.weak_token_count {
            entries.insert("weakTokenCount", Value::Number(count as f64));
        }
        put(&mut flat, "gate", Some(Value::Object(entries)));
        put(&mut flat, "metrics", Some(self.memo.value()));
        flat.insert("config".into(), self.host.config().to_value());
        flat.insert("language".into(), self.host.language().into());
        flat.insert("languageLoading".into(), self.host.is_language_loading().into());
        flat.insert("effectiveLayer".into(), Value::Number(self.host.effective_layer().into()));
        let finished = self.host.finished_result().map(|r| pipette_js_json::stringify(&r.to_value()));
        flat.insert("finishedResult".into(), finished.map_or(Value::Null, Value::from));
        let log = self.host.last_finished_log().map(|l| l.run_id.as_str().into());
        flat.insert("lastLog".into(), log.unwrap_or(Value::Null));
        flat
    }
}

/// Where the runs here differ from the recorded ones on purpose.
#[derive(Debug, Default)]
struct Differences {
    /// The finished run shows and renames its own result. The TypeScript
    /// takes the newest of the history, which is another run's until the
    /// history is read again.
    own_result: usize,
    /// Run logs that join characters to presses otherwise: a character whose
    /// press was not seen is dropped instead of going to a later press.
    pairing: usize,
    /// An IME commit is ignored in kana input, as in romaji input, so it
    /// neither becomes input nor stays as composition text.
    kana_ime: usize,
    /// A wrong key while ん waits is a mistake of the next word's first
    /// kana.
    single_n_mistake: usize,
    /// The run a mistake moved in.
    moved_mistake: Option<String>,
    /// The guide spells nn for a final ん before a word that starts with a
    /// vowel, n or y, which a single "n" cannot be confirmed by.
    single_n_guide: usize,
    /// The single "n" of a run's last word finishes it, one key before the
    /// recording, and the rest of that run follows from it.
    single_n_finish: usize,
    /// The run that finished so.
    finished_early: Option<String>,
    /// A paused test keeps the romaji of its half-typed word.
    memory_romaji: usize,
}

/// Whether `got` is `want` with its final ん spelled by two keys.
fn spells_nn(want: &str, got: &str) -> bool {
    let n = got.chars().last().filter(|c| matches!(c, 'n' | 'N'));
    n.is_some_and(|n| got.strip_suffix(n) == Some(want))
}

/// Whether the run here finished on the single "n" of its last word while
/// the recorded one waits for a second.
fn finished_on_single_n(expected: &Flat, state: &TypingTestState) -> bool {
    let waiting = expected.get("state.status").and_then(Value::as_str) == Some("running");
    let Some(last) = state.word_results.last().filter(|_| waiting && state.status == RunStatus::Finished)
    else {
        return false;
    };
    let (word, typed) = (last.word.to_string_lossy(), last.typed.to_string_lossy());
    word.ends_with(['ん', 'ン']) && typed.ends_with('n') && !typed.ends_with("nn")
}

/// A run log without what joining characters to presses decides, the
/// keystrokes of all words together.
fn log_without_pairing(log: &str) -> (Value, Vec<String>) {
    let mut log = pipette_js_json::parse(log).expect("log");
    let mut keystrokes = Vec::new();
    let Value::Object(object) = &mut log else { panic!("not a log") };
    let words = array(object.get("words").expect("words")).to_vec();
    let words = words.into_iter().map(|word| {
        for stroke in array(get(&word, "keystrokes")) {
            let fields = ["pressMs", "releaseMs", "keycode", "row", "col", "overlapped"];
            keystrokes.push(fields.map(|f| pipette_js_json::stringify(get(stroke, f))).join(" "));
        }
        let kept = word.as_object().into_iter().flat_map(Object::iter);
        Value::Object(
            kept.filter(|(k, _)| k.as_str() != Some("keystrokes"))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        )
    });
    let words = Value::Array(words.collect());
    object.insert("words", words);
    keystrokes.sort();
    (log, keystrokes)
}

impl Differences {
    /// Counts a difference that has a stated reason; panics on any other.
    fn explain(&mut self, at: &str, key: &str, want: &Value, got: &Value, host: &TypingTestHost) {
        let shown = || {
            let (want, got) = (pipette_js_json::stringify(want), pipette_js_json::stringify(got));
            format!("{at}: {key}\n  want {want}\n  got  {got}")
        };
        let kana = host.config().romaji.as_ref().and_then(|r| r.input_method) == Some(InputMethod::Kana);
        match key {
            "finishedResult" => {
                let result = got.as_str().map(|r| pipette_js_json::parse(r).expect("result"));
                let run_id = result.as_ref().map(|r| text(get(r, "runId")));
                assert_eq!(run_id, Some(host.state().run_id.as_str()), "{}", shown());
                self.own_result += 1;
            }
            "renames" => {
                let date = host.finished_result().map(TypingTestResult::date);
                let renamed = array(got).iter().map(|r| array(r)[0].as_str());
                assert!(renamed.eq([date]), "{}", shown());
                self.own_result += 1;
            }
            "logs" => {
                let logs = |v: &Value| {
                    let entries = array(v).iter().map(|e| {
                        let log = log_without_pairing(text(&array(e)[1]));
                        (text(&array(e)[0]).to_owned(), log)
                    });
                    entries.collect::<Vec<_>>()
                };
                assert!(logs(want) == logs(got), "{}", shown());
                self.pairing += 1;
            }
            "state.currentInput" if kana => {
                assert_eq!(got.as_str(), Some(""), "{}", shown());
                self.kana_ime += 1;
            }
            "state.compositionText" if kana => {
                assert_eq!(got.as_str(), Some(""), "{}", shown());
                self.kana_ime += 1;
            }
            "romaji.words" => {
                let (want, got) = (array(want), array(got));
                let longer = want.len() == got.len()
                    && want.iter().zip(got).all(|(w, g)| w == g || spells_nn(text(w), text(g)));
                assert!(longer, "{}", shown());
                self.single_n_guide += 1;
            }
            // The wrong key counts against the next word, not the waiting ん:
            // from then on the tally of that run is another one.
            "state.romajiSegmentErred" => {
                self.moved_mistake = Some(host.state().run_id.clone());
                self.single_n_mistake += 1;
            }
            "state.mistakes" if self.moved_mistake.as_ref() == Some(&host.state().run_id) => {
                self.single_n_mistake += 1;
            }
            "results" if self.moved_mistake.as_ref() == Some(&host.state().run_id) => {
                let without = |results: &Value| {
                    let results = array(results).iter().map(|r| {
                        let result = pipette_js_json::parse(text(r)).expect("result");
                        let mut result = result.as_object().expect("result").clone();
                        result.remove("mistakes");
                        Value::Object(result)
                    });
                    results.collect::<Vec<_>>()
                };
                assert!(without(want) == without(got), "{}", shown());
                self.single_n_mistake += 1;
            }
            "romaji.nextWordDue" => {
                assert_eq!(*got, Value::Bool(true), "{}", shown());
                self.single_n_guide += 1;
            }
            "romaji.remaining" => {
                assert!(spells_nn(text(want), text(got)), "{}", shown());
                self.single_n_guide += 1;
            }
            _ => panic!("{}", shown()),
        }
    }
}

#[derive(Default)]
struct Coverage {
    differences: Differences,
    events: usize,
    results: usize,
    logs: usize,
    logged_keystrokes: usize,
    analytics: usize,
    finished: usize,
    statuses: BTreeSet<&'static str>,
}

fn replay(data: &Value, scenario: &Value, coverage: &mut Coverage) {
    let name = text(get(scenario, "name"));
    let steps = array(get(scenario, "steps"));
    let keycodes = Arc::new(KeycodeTable::new(6));
    let keymap = array(get(data, "keymap"))
        .iter()
        .map(|e| {
            let n = |i: usize| number(&array(e)[i]) as u32;
            ((n(0), n(1), n(2)), n(3) as u16)
        })
        .collect();
    let history: Vec<TypingTestResult> =
        array(get(scenario, "history")).iter().filter_map(TypingTestResult::from_value).collect();
    let run_logs = get(scenario, "runLogs")
        .as_object()
        .map(|logs| {
            logs.iter()
                .map(|(id, log)| {
                    let log = RunKeystrokeLog::from_value(log).expect("run log");
                    (id.to_string_lossy().into_owned(), log)
                })
                .collect()
        })
        .unwrap_or_default();

    let first = &steps[0];
    let draws = Draws::default();
    {
        let mut replay = draws.0.lock().expect("draws");
        replay.context = format!("{name} init");
        replay.load(get(first, "random"), get(first, "ids"));
    }
    let config = TypingTestConfig::from_value(get(scenario, "config")).expect("config");
    let setup = HostSetup {
        config,
        language: text(get(scenario, "language")).to_owned(),
        library: TextLibrary::new(),
        entropy: Box::new(draws.clone()),
        history: Some(history),
        run_logs,
    };
    let mut run = Run {
        data,
        scenario,
        host: TypingTestHost::new(setup, at(number(get(first, "now")))),
        draws,
        saved_memory: None,
        keycodes: keycodes.clone(),
        keymap,
        memo: Memo::default(),
        out: Outputs::default(),
        memory_romaji: 0,
    };
    let options = HostOptions {
        recording_active: boolean(get(scenario, "recording")),
        consent_accepted: boolean(get(scenario, "consent")),
        save_unnamed: *get(scenario, "saveUnnamed") != Value::Bool(false),
        option_types_characters: false,
        ..HostOptions::default()
    };
    let start = number(get(first, "now"));
    let _ = run.host.handle(Event::Options(options), at(start));
    if boolean(get(scenario, "keyboard")) {
        let keyboard = get(data, "keyboard");
        let keyboard = AnalyticsKeyboard {
            uid: text(get(keyboard, "uid")).to_owned(),
            vendor_id: number(get(keyboard, "vendorId")) as u16,
            product_id: number(get(keyboard, "productId")) as u16,
            product_name: text(get(keyboard, "productName")).to_owned(),
        };
        let _ = run.host.handle(Event::Keyboard(Some((keyboard, keycodes))), at(start));
    }

    let mut expected = Flat::new();
    let mut status = RunStatus::Waiting;
    for (index, step) in steps.iter().enumerate() {
        let now = number(get(step, "now"));
        run.out = Outputs::default();
        if index == 0 {
            run.after_change(now);
        } else {
            {
                let mut replay = run.draws.0.lock().expect("draws");
                replay.context =
                    format!("{name} step {index} {}", pipette_js_json::stringify(get(step, "op")));
                replay.load(get(step, "random"), get(step, "ids"));
            }
            for tick in array(get(step, "ticks")) {
                let time = number(tick);
                run.send(Event::MatrixExpire, time);
                run.memo.ticks += 1;
                run.send(Event::Tick, time);
                run.after_change(time);
            }
            if boolean(get(step, "countdown")) {
                run.send(Event::CountdownDone, now);
                run.after_change(now);
            }
            run.send(Event::MatrixExpire, now);
            run.apply(step, now);
            run.after_change(now);
        }
        run.draws.0.lock().expect("draws").assert_used();

        if let Some(changed) = get(step, "expect").as_object() {
            for (key, value) in changed.iter() {
                expected.insert(key.to_string_lossy().into_owned(), value.clone());
            }
        }
        let actual = run.observe(now);
        let at = format!("{name} step {index} {}", pipette_js_json::stringify(get(step, "op")));
        if finished_on_single_n(&expected, run.host.state()) {
            coverage.differences.finished_early = Some(run.host.state().run_id.clone());
        }
        let early = coverage.differences.finished_early.as_ref() == Some(&run.host.state().run_id);
        let keys: BTreeSet<&String> = expected.keys().chain(actual.keys()).collect();
        for key in keys {
            let (want, got) = (expected.get(key).unwrap_or(&NULL), actual.get(key).unwrap_or(&NULL));
            if want != got {
                if early {
                    coverage.differences.single_n_finish += 1;
                } else {
                    coverage.differences.explain(&at, key, want, got, &run.host);
                }
            }
        }
        let want = get(step, "out");
        let got = run.out.value();
        for key in ["events", "results", "renames", "logs", "flushes", "recKeystrokes", "memoryCleared"] {
            if get(want, key) != get(&got, key) {
                if early {
                    coverage.differences.single_n_finish += 1;
                } else {
                    coverage.differences.explain(&at, key, get(want, key), get(&got, key), &run.host);
                }
            }
        }
        coverage.events += 1;
        coverage.results += run.out.results.len();
        coverage.logs += run.out.logs.len();
        coverage.logged_keystrokes +=
            run.out.logs.iter().map(|(_, l)| l.matches("\"pressMs\"").count()).sum::<usize>();
        coverage.analytics += run.out.events.len();
        coverage.statuses.insert(run.host.state().status.as_str());
        if status != RunStatus::Finished && run.host.state().status == RunStatus::Finished {
            coverage.finished += 1;
        }
        status = run.host.state().status;
    }
    coverage.differences.memory_romaji += run.memory_romaji;
}

#[test]
fn whole_runs_match_the_typescript_hooks() {
    let data = fixture(include_bytes!("fixtures/runs.json.gz"));
    // The zone the runs were recorded in, for the dates of saved results.
    assert!(LocalZone::named(text(get(&data, "tz"))).is_some());
    let mut coverage = Coverage::default();
    for scenario in array(get(&data, "scenarios")) {
        replay(&data, scenario, &mut coverage);
    }
    println!("{:?}", coverage.differences);
    let Differences { own_result, pairing, kana_ime, single_n_guide, single_n_finish, .. } =
        coverage.differences;
    let Differences { single_n_mistake, memory_romaji, .. } = coverage.differences;
    let shown =
        [own_result, pairing, kana_ime, single_n_guide, single_n_finish, single_n_mistake, memory_romaji];
    assert!(shown.iter().all(|&n| n > 0), "every stated difference shows: {shown:?}");
    println!(
        "{} events, {} finished runs, {} results, {} run logs with {} keystrokes, {} analytics events, statuses {:?}",
        coverage.events,
        coverage.finished,
        coverage.results,
        coverage.logs,
        coverage.logged_keystrokes,
        coverage.analytics,
        coverage.statuses
    );
    assert!(coverage.results > 20, "results are saved");
    assert!(coverage.logs > 10, "run logs are saved");
    assert_eq!(coverage.statuses.len(), 5, "every status is reached");
}

/// Every submitted word of direct input ends in the key that submitted it,
/// which the TypeScript counts against the word, and the press that ends the
/// run is seen after it: from such logs it takes nothing.
#[test]
fn recorded_logs_of_direct_input_give_intervals() {
    let data = fixture(include_bytes!("fixtures/runs.json.gz"));
    let scenario = array(get(&data, "scenarios"))
        .iter()
        .find(|s| text(get(s, "name")) == "direct-timing")
        .expect("the run typed for it");
    assert_eq!(*get(scenario, "intervals"), Value::Array(vec![Value::Array(Vec::new())]));
    let saved = array(get(scenario, "steps")).iter().flat_map(|s| array(get(get(s, "out"), "logs")));
    let logs: Vec<RunKeystrokeLog> = saved
        .map(|entry| {
            let log = pipette_js_json::parse(text(&array(entry)[1])).expect("json");
            RunKeystrokeLog::from_value(&log).expect("a run log")
        })
        .collect();
    let [log] = logs.as_slice() else { panic!("one run") };
    let found = extract_token_intervals(log, WeakSpotInputMethod::Direct);
    // Each word gives a gap before each logged letter but its first.
    let letters = log.words.iter().map(|w| w.keystrokes.iter().filter(|k| k.expected_char.is_some()).count());
    let gaps: usize = letters.map(|n| n - 1).sum();
    assert_eq!(found.values().map(Vec::len).sum::<usize>(), gaps);
    assert_eq!(gaps, 24);
    assert_eq!(found.get(&JsString::from("r")).and_then(|v| v.first()), Some(&180.0));
}
