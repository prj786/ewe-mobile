//! What the daemon says by itself (`onEvent` in state.svelte.js): every
//! `{ kind, device, … }` from `mobile_core::events`, into the area that
//! owns it. An event about another phone than the one in use (`mine`) only
//! moves what is shared (the device list, a pairing error, the battery).

use std::time::Duration;

use ewe::prelude::*;
use serde_json::Value;

use super::{Call, devices, files, media, notes, screen, talk};
use crate::app::Message;
use crate::cx::{Cx, Said, after};

/// How long the call banner stays: the daemon never says when a call ends.
const RINGING: Duration = Duration::from_secs(45); // ewe-lint: allow — state.svelte.js' 45 s
const TALKING: Duration = Duration::from_secs(12); // ewe-lint: allow — state.svelte.js' 12 s

pub fn on_event(cx: &mut Cx, ev: &Value) -> Task<Message> {
    let Some(kind) = ev["kind"].as_str() else {
        return Task::none();
    };
    let device = ev["device"].as_str().unwrap_or("");
    let mine = device.is_empty() || device == cx.store.device_id;
    match kind {
        "daemon" => {
            cx.store.running = ev["running"].as_bool().unwrap_or(false);
            devices::soon(cx)
        }
        "devices" | "self" => devices::soon(cx),
        "pairError" => {
            let name = cx
                .store
                .devices
                .iter()
                .find(|d| d.id == device)
                .map_or("that device".to_string(), |d| d.name.clone());
            let why = ev["error"].as_str().filter(|e| !e.is_empty());
            cx.toast(
                format!(
                    "Couldn’t pair with {name}: {}.",
                    why.unwrap_or("it didn’t answer")
                ),
                Said::Danger,
            );
            devices::soon(cx)
        }
        "battery" => {
            let charge = ev["charge"].as_i64().unwrap_or(-1);
            if let (Some(d), true) = (cx.store.device_mut(device), charge >= 0) {
                d.battery = Some(super::Battery {
                    charge,
                    charging: ev["charging"].as_bool().unwrap_or(false),
                });
            }
            Task::none()
        }
        "signal" => {
            if let Some(d) = cx.store.device_mut(device) {
                let kind = ev["type"].as_str().unwrap_or("");
                d.signal = (!kind.is_empty()).then(|| super::Signal {
                    kind: kind.to_string(),
                    strength: ev["strength"].as_i64().unwrap_or(-1),
                });
            }
            Task::none()
        }
        "notifications" if mine => notes::soon(cx),
        "message" if mine => talk::on_message(cx, &ev["msg"]),
        "threadRemoved" if mine => {
            talk::on_thread_removed(cx, ev["thread"].as_i64().unwrap_or(-1));
            Task::none()
        }
        "threadLoaded" if mine => {
            talk::on_thread_loaded(cx, ev["thread"].as_i64().unwrap_or(-1));
            Task::none()
        }
        // the talk slice: open the attachment it asked for (`wanted`)
        "attachment" => Task::none(),
        "contacts" if mine => talk::load_contacts(cx),
        "media" if mine => media::soon(cx),
        "apps" if mine => screen::apps_soon(cx),
        "storage" if mine => {
            files::on_storage(cx, ev["mounted"].as_bool().unwrap_or(false));
            Task::none()
        }
        "keyboard" if mine => {
            cx.store.screen.keyboard = ev["active"].as_bool().unwrap_or(false);
            Task::none()
        }
        "keyEcho" if mine => {
            cx.store.screen.key_acks += 1;
            Task::none()
        }
        "received" => {
            files::on_received(cx, ev["path"].as_str().unwrap_or(""), device);
            Task::none()
        }
        "call" if mine => {
            let event = ev["event"].as_str().unwrap_or("");
            let number = ev["number"].as_str().unwrap_or("").to_string();
            let name = ev["name"].as_str().unwrap_or("").to_string();
            match event {
                "missedCall" => {
                    cx.store.call = None;
                    let who = if !name.is_empty() {
                        name
                    } else if !number.is_empty() {
                        cx.store.name_of(&number)
                    } else {
                        "an unknown number".into()
                    };
                    cx.toast(format!("Missed call from **{who}**"), Said::Warning);
                    Task::none()
                }
                "ringing" | "talking" => {
                    cx.store.calls += 1;
                    let seq = cx.store.calls;
                    cx.store.call = Some(Call {
                        event: event.to_string(),
                        number,
                        name,
                        seq,
                    });
                    let d = if event == "ringing" { RINGING } else { TALKING };
                    after(d, Message::CallOver(seq))
                }
                _ => Task::none(),
            }
        }
        _ => Task::none(),
    }
}
