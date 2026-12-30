// SPDX-License-Identifier: GPL-2.0-or-later
// Replay of recorded report exchanges.

#![allow(dead_code)]

use std::cell::Cell;

use pipette_vial::{HidError, MSG_LEN, Report, Transport};
use serde::Deserialize;

/// One recorded report: a response, or the message the request failed with.
#[derive(Debug, Deserialize)]
pub struct Exchange {
    pub request: String,
    pub response: Option<String>,
    pub error: Option<String>,
}

pub struct Replay {
    exchanges: Vec<Exchange>,
    next: Cell<usize>,
}

impl Replay {
    pub fn new(exchanges: Vec<Exchange>) -> Self {
        Self { exchanges, next: Cell::new(0) }
    }

    pub fn used(&self) -> usize {
        self.next.get()
    }

    pub fn assert_used_up(&self, name: &str) {
        assert_eq!(self.used(), self.exchanges.len(), "{name}: reports sent");
    }
}

pub fn report(hex_report: &str) -> Report {
    let bytes = hex::decode(hex_report).expect("hex report");
    let mut report = [0; MSG_LEN];
    report.copy_from_slice(&bytes);
    report
}

impl Transport for Replay {
    fn send_receive(&self, data: &[u8]) -> Result<Report, HidError> {
        let index = self.next.get();
        let mut padded = [0; MSG_LEN];
        padded[..data.len()].copy_from_slice(data);
        let request = hex::encode(padded);
        let exchange = self.exchanges.get(index).unwrap_or_else(|| panic!("no report left for {request}"));
        assert_eq!(request, exchange.request, "report {index}");
        self.next.set(index + 1);
        match (&exchange.response, &exchange.error) {
            (Some(response), _) => Ok(report(response)),
            (None, error) => Err(HidError::Backend(error.clone().expect("response or error"))),
        }
    }
}
