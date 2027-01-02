// SPDX-License-Identifier: GPL-2.0-or-later
//! The goal editor in the streak's third card: the keystrokes a day and the
//! days in a row. A changed number waits for Confirm; Escape puts the saved
//! ones back.

use gpui_kit::{
    Context, Entity, EventEmitter, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _,
    Render, Styled as _, Subscription, TestSupportExt as _, Window, div,
};
use pipette_analyze::streak::{GoalPair, parse_goal_input};

use crate::components::{
    Button, ButtonVariant, NumberEvent, NumberInput, NumberState, RemStyled as _, new_number_state,
};
use crate::i18n::Translate as _;
use crate::metrics::{RADIUS, TEXT_2XS, TEXT_XS, rem, space};
use crate::theme::{ActivePalette as _, color::with_alpha};

/// The largest number a goal takes.
const MOST: i64 = 1_000_000_000;

/// Asks to save a goal.
pub struct GoalConfirmed(pub GoalPair);

pub struct GoalEditor {
    saved: GoalPair,
    keystrokes: Entity<NumberState>,
    days: Entity<NumberState>,
    _events: [Subscription; 2],
}

impl EventEmitter<GoalConfirmed> for GoalEditor {}

fn whole(value: f64) -> i64 {
    value.round() as i64
}

impl GoalEditor {
    pub fn new(saved: GoalPair, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let keystrokes = new_number_state(window, cx, whole(saved.keystrokes), 1..=MOST);
        let days = new_number_state(window, cx, whole(saved.days), 1..=MOST);
        let watch = |state: &Entity<NumberState>, cx: &mut Context<Self>| {
            cx.subscribe(state, |_, _, _: &NumberEvent, cx| cx.notify())
        };
        let events = [watch(&keystrokes, cx), watch(&days, cx)];
        Self { saved, keystrokes, days, _events: events }
    }

    /// Takes the saved goal; a number the user changed stays.
    pub fn set_saved(&mut self, saved: GoalPair, window: &mut Window, cx: &mut Context<Self>) {
        if saved == self.saved {
            return;
        }
        let previous = self.saved;
        self.saved = saved;
        for (state, before, after) in [
            (self.keystrokes.clone(), previous.keystrokes, saved.keystrokes),
            (self.days.clone(), previous.days, saved.days),
        ] {
            state.update(cx, |state, cx| {
                if state.value() == whole(before) || state.value() == whole(after) {
                    state.set_value(whole(after), window, cx);
                }
            });
        }
        cx.notify();
    }

    fn typed(state: &Entity<NumberState>, saved: f64, cx: &Context<Self>) -> f64 {
        parse_goal_input(&state.read(cx).text(cx), 1.).unwrap_or(saved)
    }

    fn draft(&self, cx: &Context<Self>) -> GoalPair {
        GoalPair {
            keystrokes: Self::typed(&self.keystrokes, self.saved.keystrokes, cx),
            days: Self::typed(&self.days, self.saved.days, cx),
        }
    }

    fn revert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let saved = self.saved;
        self.keystrokes.update(cx, |state, cx| state.set_value(whole(saved.keystrokes), window, cx));
        self.days.update(cx, |state, cx| state.set_value(whole(saved.days), window, cx));
        cx.notify();
    }

    fn field(
        &self,
        id: &'static str,
        state: &Entity<NumberState>,
        (label, unit): (&str, &str),
        pending: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let confirm = pending.then(|| {
            Button::new(format!("{id}-confirm"), cx.t("analyze.streakGoal.confirm"))
                .variant(ButtonVariant::AccentOutlineXs)
                .on_click(cx.listener(|this, _, _, cx| {
                    let draft = this.draft(cx);
                    cx.emit(GoalConfirmed(draft));
                }))
        });
        div()
            .flex()
            // The unit goes below the number where the card is narrow.
            .flex_wrap()
            .items_center()
            .gap(space(1.))
            // Room for five digits beside the arrows, or the first one scrolls away.
            .child(NumberInput::new(id, state, cx.t(label)).align_start().width(rem(104.)))
            .child(
                div()
                    .id(format!("{id}-unit"))
                    .test_support()
                    .text_size(TEXT_XS)
                    .text_color(cx.palette().content_muted)
                    .child(cx.t(unit)),
            )
            .children(confirm)
    }
}

impl Render for GoalEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let draft = self.draft(cx);
        let changed_keys = draft.keystrokes != self.saved.keystrokes;
        let changed_days = draft.days != self.saved.days;
        let keystrokes = self.field(
            "analyze-streak-goal-keystrokes",
            &self.keystrokes,
            ("analyze.streakGoal.goalKeystrokesAria", "analyze.streakGoal.keystrokesUnit"),
            changed_keys,
            cx,
        );
        let days = self.field(
            "analyze-streak-goal-days",
            &self.days,
            ("analyze.streakGoal.goalDaysAria", "analyze.streakGoal.daysUnit"),
            changed_days,
            cx,
        );
        let warning = (changed_keys || changed_days).then(|| {
            div()
                .id("analyze-streak-goal-warning")
                .test_support()
                .mt(space(1.))
                .rounded(RADIUS)
                .border_rem(1.)
                .border_color(with_alpha(palette.accent, 0.4))
                .bg(with_alpha(palette.accent, 0.05))
                .px(space(1.5))
                .py(space(1.))
                .text_size(TEXT_2XS)
                .text_color(palette.content_secondary)
                .child(cx.t("analyze.streakGoal.changeWarning"))
        });
        div()
            .flex()
            .flex_col()
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.revert(window, cx);
                }
            }))
            .child(div().flex().flex_wrap().gap(space(2.)).child(keystrokes).child(days))
            .children(warning)
    }
}
