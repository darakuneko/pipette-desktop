// SPDX-License-Identifier: GPL-2.0-or-later
// The choices after a pick, which the renderer keeps inside its selection
// hook so that nothing of them is recorded, and the tickets. The other
// decisions are compared with the renderer in recorded.rs.

#![allow(clippy::unwrap_used)]

use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use pipette_keycodes::KeycodeTable;
use pipette_layout::MatrixPos;
use pipette_session::*;

fn pos(row: u32, col: u32) -> MatrixPos {
    MatrixPos::new(row, col)
}

#[test]
fn a_pick_moves_on_or_selects_the_inner_part() {
    let walk = [pos(0, 0), pos(0, 1)];
    assert_eq!(after_pick(&walk, pos(0, 0), true, false, true), AfterPick::SelectInnerPart);
    assert_eq!(after_pick(&walk, pos(0, 0), true, false, false), AfterPick::MoveTo(pos(0, 1)));
    assert_eq!(after_pick(&walk, pos(0, 0), true, true, true), AfterPick::MoveTo(pos(0, 1)));
    assert_eq!(after_pick(&walk, pos(0, 0), false, false, true), AfterPick::Stay);
    assert_eq!(after_pick(&walk, pos(0, 1), true, false, false), AfterPick::Stay);

    let drawn = |_| true;
    let step = |key, auto, stay| after_popover_confirm(&walk, key, auto, stay, drawn);
    assert_eq!(step(Some(pos(0, 0)), true, false), PopoverStep::MoveTo(pos(0, 1)));
    assert_eq!(step(Some(pos(0, 0)), true, true), PopoverStep::Keep);
    assert_eq!(step(Some(pos(0, 0)), false, false), PopoverStep::Close);
    assert_eq!(step(Some(pos(0, 1)), true, false), PopoverStep::Close);
    assert_eq!(step(None, true, false), PopoverStep::Close);
    assert_eq!(after_popover_confirm(&walk, Some(pos(0, 0)), true, false, |_| false), PopoverStep::Close);

    let mut epoch = SelectionEpoch::default();
    let at_write = epoch.bump();
    assert_eq!(at_write, epoch);
    epoch.bump();
    assert_ne!(at_write, epoch);
}

#[test]
fn a_pick_on_the_inner_part_keeps_the_outer_one() {
    let table = KeycodeTable::new(6);
    // LT(1, KC_A) with KC_B picked for the tapped key.
    assert_eq!(resolve_keycode(&table, 0x4104, 0x0005, true), 0x4105);
    assert_eq!(resolve_keycode(&table, 0x4104, 0x0005, false), 0x0005);
    let lm = table.build_lm_keycode(1, 0x02);
    let picked = 0x04;
    let mask = table.resolve("QMK_LM_MASK").unwrap();
    assert_eq!(resolve_keycode(&table, lm, picked, true), (lm & !mask) | (picked & mask));
}

#[test]
fn a_ticket_answers_a_future_and_reports_a_dropped_reply() {
    let mut context = Context::from_waker(Waker::noop());
    let (reply, result) = ticket::<u8>();
    let mut future = pin!(result);
    assert_eq!(future.as_mut().poll(&mut context), Poll::Pending);
    reply.send(7);
    assert_eq!(future.as_mut().poll(&mut context), Poll::Ready(Ok(7)));

    let (reply, result) = ticket::<u8>();
    let waiter = std::thread::spawn(move || result.wait());
    drop(reply);
    assert_eq!(waiter.join().unwrap(), Err(Closed));
}
