//! The daemon and its devices: `refreshDevices`, `boot`, `chooseDevice`,
//! `selectDevice`, `pairing`, `lookAgain` (state.svelte.js).

use std::time::Duration;

use ewe::prelude::*;
use serde_json::Value;

use super::{Boot, Device, SelfInfo};
use crate::app::Message;
use crate::cx::{Cx, after};

/// `devicesSoon()`'s pause.
const SOON: Duration = Duration::from_millis(200); // ewe-lint: allow — state.svelte.js' 200 ms
/// `boot()`'s pause between looks.
const PAUSE: Duration = Duration::from_millis(400); // ewe-lint: allow — state.svelte.js' 400 ms

/// Where `boot()` is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The first look.
    First,
    /// Waiting for a started daemon to announce itself: the look after the
    /// n-th 400 ms pause (at most 10).
    Wait(u32),
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// `refreshDevices()` (the step of `boot()` it is part of, if any).
    Look(Option<Step>),
    /// Its answer: `status()`, then `devices()` when the daemon runs.
    Looked {
        seq: u64,
        step: Option<Step>,
        /// the status, the devices, and the device remembered as in use
        /// (None in the demo: its memory is the store's)
        r: Result<(Value, Vec<Value>, Option<String>), String>,
    },
    /// `devicesSoon()`'s 200 ms are up (this request, if still the newest).
    Soon(u64),
    /// `boot()`.
    Boot,
    /// `daemonStart()` answered (the result is not shown: the page says
    /// whether it runs).
    Started,
    /// `selectDevice(id)`.
    Select(String),
    /// `pairing(device, action)`.
    Pair(String, String),
    Paired(Result<(), String>),
    /// `lookAgain()`: start the daemon if it is not running, rescan, look.
    LookAgain,
    LookedAgain,
}

fn m(msg: Msg) -> Message {
    Message::Store(super::StoreMsg::Devices(msg))
}

/// `refreshDevices()`, numbered: an older look's answer is dropped.
pub fn refresh(cx: &mut Cx, step: Option<Step>) -> Task<Message> {
    cx.store.devices_seq += 1;
    let seq = cx.store.devices_seq;
    let api = cx.api.clone();
    let demo = cx.demo;
    Task::perform(
        async move {
            let st = api.status().await?;
            let list = if st["running"].as_bool().unwrap_or(false) {
                api.devices().await?
            } else {
                Vec::new()
            };
            let saved = if demo { None } else { Some(saved_device()) };
            Ok((st, list, saved))
        },
        move |r| m(Msg::Looked { seq, step, r }),
    )
}

/// `devicesSoon()`: one look 200 ms after the last ask.
pub fn soon(cx: &mut Cx) -> Task<Message> {
    cx.store.devices_soon += 1;
    after(SOON, m(Msg::Soon(cx.store.devices_soon))) // ewe-lint: allow — state.svelte.js' 200 ms
}

/// The device remembered as in use (`localStorage "ewe-mobile.device"`):
/// the app's state folder (never in the demo), read in the look's job —
/// never on the UI thread.
fn saved_device() -> String {
    ewe::desktop::AppState::new(<crate::Mobile as ewe::app::App>::ID)
        .load::<String>("device.json")
        .unwrap_or_default()
}

/// `chooseDevice()`: the one in use stays while it is paired; else the one
/// remembered, else the paired one in reach, else any paired one.
pub fn choose(cx: &mut Cx) {
    let s = &cx.store;
    if s.devices.iter().any(|d| d.id == s.device_id && d.paired) {
        return;
    }
    let saved = cx.store.remembered.clone();
    let list = &cx.store.devices;
    let pick = list
        .iter()
        .find(|d| d.id == saved && d.paired)
        .or_else(|| list.iter().find(|d| d.paired && d.reachable))
        .or_else(|| list.iter().find(|d| d.paired))
        .map(|d| d.id.clone())
        .unwrap_or_default();
    cx.store.device_id = pick;
}

pub fn update(cx: &mut Cx, msg: Msg) -> Task<Message> {
    match msg {
        Msg::Look(step) => refresh(cx, step),
        Msg::Looked { seq, step, r } => {
            // a later look has already answered: this one changes nothing,
            // but the boot it belongs to goes on
            if seq == cx.store.devices_seq {
                match r {
                    Ok((st, list, saved)) => {
                        let s = &mut cx.store;
                        if let Some(saved) = saved {
                            s.remembered = saved;
                        }
                        s.installed = st["installed"].as_bool().unwrap_or(false);
                        s.running = st["running"].as_bool().unwrap_or(false);
                        s.me = SelfInfo {
                            name: st["name"].as_str().unwrap_or("").to_string(),
                            id: st["id"].as_str().unwrap_or("").to_string(),
                        };
                        s.devices = list.iter().filter_map(Device::parse).collect();
                        choose(cx);
                    }
                    Err(e) => {
                        cx.store.error = e;
                        if cx.store.boot == Boot::Starting {
                            cx.store.boot = Boot::Failed;
                        }
                    }
                }
            }
            match step {
                None => Task::none(),
                Some(step) => booting(cx, step),
            }
        }
        Msg::Soon(n) if n == cx.store.devices_soon => refresh(cx, None),
        Msg::Soon(_) => Task::none(),
        Msg::Boot => {
            cx.store.boot = Boot::Starting;
            cx.store.error.clear();
            refresh(cx, Some(Step::First))
        }
        Msg::Started => {
            after(PAUSE, m(Msg::Look(Some(Step::Wait(0))))) // ewe-lint: allow — boot()'s 400 ms
        }
        Msg::Select(id) => {
            if !cx.store.devices.iter().any(|d| d.id == id) {
                return Task::none();
            }
            cx.store.device_id = id.clone();
            cx.store.remembered = id.clone();
            if cx.demo {
                return Task::none();
            }
            // a private window kept the choice for the session; a write that
            // fails does the same
            Task::future(async move {
                let _ = ewe::desktop::AppState::new(<crate::Mobile as ewe::app::App>::ID)
                    .save("device.json", &id);
                Message::Nothing
            })
        }
        Msg::Pair(device, action) => {
            let api = cx.api.clone();
            Task::perform(async move { api.pair(&device, &action).await }, |r| {
                m(Msg::Paired(r))
            })
        }
        Msg::Paired(r) => {
            if let Err(e) = r {
                cx.fail(
                    &e,
                    "The phone didn’t answer. Check that it is on the same network.",
                );
            }
            soon(cx)
        }
        Msg::LookAgain => {
            let api = cx.api.clone();
            let running = cx.store.running;
            Task::perform(
                async move {
                    // refreshDevices reports what is there
                    if !running {
                        let _ = api.daemon_start().await;
                    }
                    let _ = api.rescan().await;
                },
                |_| m(Msg::LookedAgain),
            )
        }
        Msg::LookedAgain => refresh(cx, None),
    }
}

/// `boot()`, after each look: start the daemon when it is installed and not
/// running, then look again every 400 ms (ten times at most) until it
/// announces itself; a bus that failed meanwhile stays the thing the page
/// says.
fn booting(cx: &mut Cx, step: Step) -> Task<Message> {
    if cx.store.boot == Boot::Failed {
        return Task::none();
    }
    match step {
        Step::First if cx.store.installed && !cx.store.running => {
            let api = cx.api.clone();
            Task::perform(
                async move {
                    // the page says it is not running and offers to try again
                    let _ = api.daemon_start().await;
                },
                |_| m(Msg::Started),
            )
        }
        Step::Wait(i) if !cx.store.running && i + 1 < 10 => {
            after(PAUSE, m(Msg::Look(Some(Step::Wait(i + 1))))) // ewe-lint: allow — boot()'s 400 ms
        }
        _ => {
            cx.store.boot = Boot::Ready;
            Task::none()
        }
    }
}
