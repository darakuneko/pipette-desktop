// SPDX-License-Identifier: GPL-2.0-or-later
//! The claim on a private bus.

use std::time::Duration;

use super::super::super::test_bus::TestBus;
use super::*;

fn bus_of(daemon: &TestBus) -> Bus {
    Bus::Address(daemon.address.clone())
}

fn first(claim: Claim) -> (SingleInstance, UnboundedReceiver<()>) {
    match claim {
        Claim::First(instance, launches) => (instance, launches),
        Claim::Second => panic!("another instance holds the name"),
        Claim::Unavailable(reason) => panic!("{reason}"),
    }
}

fn arrived(launches: &mut UnboundedReceiver<()>) -> bool {
    for _ in 0..500 {
        if launches.try_recv().is_ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

#[test]
fn a_second_claim_hands_over_to_the_first() {
    let daemon = TestBus::start();
    let (instance, mut launches) = first(claim(&bus_of(&daemon)));
    assert!(launches.try_recv().is_err());
    assert!(matches!(claim(&bus_of(&daemon)), Claim::Second));
    assert!(arrived(&mut launches));
    assert!(matches!(claim(&bus_of(&daemon)), Claim::Second));
    assert!(arrived(&mut launches));

    // The name is free again once the instance ends.
    drop(instance);
    let _next = first(claim(&bus_of(&daemon)));
}

#[test]
fn without_a_bus_the_claim_is_unavailable() {
    let claim = claim(&Bus::Address("unix:path=/nonexistent".to_owned()));
    assert!(matches!(claim, Claim::Unavailable(_)));
}
