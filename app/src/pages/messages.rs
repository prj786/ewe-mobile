//! Messages (`src/lib/screens/Messages.svelte, Composer.svelte, NewMessage.svelte`) — a placeholder until the **talk**
//! slice ports it (`docs/MOBILE-LIBEWE.md`, "Phase 2: the split"). Opening
//! it sends nothing to the phone.

use ewe::prelude::*;
use serde_json::Value;

use crate::app::Message;
use crate::cx::Cx;
use crate::demo::Demo;
use crate::pages::{Layers, Route};

#[derive(Debug, Default)]
pub struct State {}

#[derive(Debug, Clone)]
pub enum Msg {}

pub fn open(_st: &mut State, _cx: &mut Cx) -> Task<Message> {
    Task::none()
}

pub fn follow(_st: &mut State, _cx: &mut Cx) -> Task<Message> {
    Task::none()
}

pub fn update(_st: &mut State, _cx: &mut Cx, msg: Msg) -> Task<Message> {
    match msg {}
}

pub fn view<'a>(_st: &'a State, _cx: &'a Cx) -> Element<'a, Message> {
    crate::parts::placeholder(Route::Messages)
}

pub fn layers<'a>(_st: &'a State, _cx: &'a Cx) -> Layers<'a> {
    Layers::default()
}

pub fn subscription(_st: &State, _cx: &Cx) -> Subscription<Message> {
    Subscription::none()
}

pub fn scene(_st: &mut State, _cx: &mut Cx, _scene: &str) -> Task<Message> {
    Task::none()
}

pub fn demo(_d: &Demo, _cmd: &str, _args: &Value) -> Option<Result<Value, String>> {
    None
}

pub fn demo_scene(_d: &mut Demo, _scene: &str) {}
