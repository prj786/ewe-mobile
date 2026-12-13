//! Avatar.svelte at every size the pages use (Phone, Messages, Contacts): the contact's photo,
//! else their initials, else a person; a group shows people. A photo is
//! asked for once, when the face first comes on screen (an iced `sensor`,
//! the page's IntersectionObserver) — a long address book never asks for
//! all of them.

use ewe::iced::widget::{sensor, svg};
use ewe::prelude::*;
use ewe::widget::{AvatarSize, avatar};

use crate::app::Message;
use crate::cx::Cx;
use crate::format::initials;
use crate::pic::Pic;
use crate::store::StoreMsg;
use crate::store::talk::{self, Contact};

/// Who a face is: a contact (as given, or found by a number), or no one.
pub fn of<'a>(cx: &'a Cx, address: &str) -> Option<&'a Contact> {
    if address.is_empty() {
        None
    } else {
        cx.store.contact(address)
    }
}

/// The face of `who` (or of `name` when no one), `size` big; `group` shows
/// people.
pub fn face<'a>(
    cx: &'a Cx,
    who: Option<&'a Contact>,
    name: &str,
    group: bool,
    size: AvatarSize,
) -> Element<'a, Message> {
    let (side, _) = size.metrics();
    let who = who.filter(|_| !group);
    let photo = who
        .and_then(|c| cx.store.talk.photos.get(&c.uid))
        .and_then(Option::as_ref);
    let el: Element<'a, Message> = match photo {
        Some(Pic::Raster(h)) => avatar("").image(h.clone()).size(size).into(),
        // the demo's made-up faces: drawn round in their SVG
        Some(Pic::Vector(h)) => svg(h.clone()).width(side).height(side).into(),
        None if group => avatar("").icon("users").size(size).into(),
        None => {
            let name = who.map_or(name, |c| c.name.as_str());
            let letters = initials(name);
            if letters.is_empty() {
                avatar("").icon("user").neutral().size(size).into()
            } else {
                avatar(name).label(letters).size(size).into()
            }
        }
    };
    // a photo not asked for yet: when the face comes on screen
    match who {
        Some(c) if c.has_photo && !cx.store.talk.photos.contains_key(&c.uid) => {
            let uid = c.uid.clone();
            sensor(el)
                .on_show(move |_| Message::Store(StoreMsg::Talk(talk::Msg::NeedPhoto(uid.clone()))))
                .into()
        }
        _ => el,
    }
}
