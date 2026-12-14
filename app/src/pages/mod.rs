//! The pages, one module each, registered once in [`registry!`] below — all
//! ten are registered already, so a phase-2 slice only fills in its own files
//! (`docs/MOBILE-LIBEWE.md`, "How to add a page").
//!
//! A page module has the same parts:
//!
//! ```ignore
//! #[derive(Default)] pub struct State { … }          // the Svelte component's own variables
//! #[derive(Debug, Clone)] pub enum Msg { … }         // what happens on it
//! pub fn open(st: &mut State, cx: &mut Cx) -> Task<Message>          // shown: its own reads
//! pub fn follow(st: &mut State, cx: &mut Cx) -> Task<Message>        // after every update: its effects
//! pub fn update(st: &mut State, cx: &mut Cx, msg: Msg) -> Task<Message>
//! pub fn view<'a>(st: &'a State, cx: &'a Cx) -> Element<'a, Message>
//! pub fn layers<'a>(st: &'a State, cx: &'a Cx) -> Layers<'a>        // its dialog, its sheet
//! pub fn subscription(st: &State, cx: &Cx) -> Subscription<Message>   // while it is shown
//! pub fn scene(st: &mut State, cx: &mut Cx, scene: &str) -> Task<Message> // --shot=
//! pub fn demo(d: &Demo, cmd: &str, args: &Value) -> Option<Result<Value, String>> // devmock.js' answers it owns
//! pub fn demo_scene(d: &mut Demo, scene: &str)       // a scene's changes to them
//! ```
//!
//! A page shown again starts over (its `State` is the default again, then
//! `open` runs), as a Svelte page mounted afresh; what outlives it lives in
//! `cx.store` (the reading of the daemon). A page's answers carry
//! `cx.shown` and land only on the showing that asked.

use ewe::prelude::*;
use ewe::widget::{Dialog, Sheet};

use crate::app::Message;
use crate::cx::Cx;

pub mod apps;
pub mod contacts;
pub mod devices;
pub mod files;
pub mod media;
pub mod messages;
pub mod notifications;
pub mod phone;
pub mod remote;
pub mod screen;

/// A page, by the id `ewe-mobile --page <id>` names (public: never rename).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Route {
    #[default]
    Phone,
    Messages,
    Contacts,
    Notifications,
    Media,
    Files,
    Screen,
    Apps,
    Remote,
    Devices,
}

/// One entry of state.svelte.js' `PAGES`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageInfo {
    pub id: &'static str,
    pub label: &'static str,
    /// The Lucide glyph (icons.js' name: `crate::icons`).
    pub icon: &'static str,
    /// The features it needs, any one of them (none: always shown).
    pub needs: &'static [&'static str],
}

/// `PAGES`, in order.
pub const PAGES: [PageInfo; 10] = [
    PageInfo {
        id: "phone",
        label: "Phone",
        icon: "smartphone",
        needs: &[],
    },
    PageInfo {
        id: "messages",
        label: "Messages",
        icon: "message-square",
        needs: &["sms"],
    },
    PageInfo {
        id: "contacts",
        label: "Contacts",
        icon: "contact",
        needs: &["contacts"],
    },
    PageInfo {
        id: "notifications",
        label: "Notifications",
        icon: "bell",
        needs: &["notifications"],
    },
    PageInfo {
        id: "media",
        label: "Media",
        icon: "music",
        needs: &["mprisremote"],
    },
    PageInfo {
        id: "files",
        label: "Files",
        icon: "folder",
        needs: &["share", "sftp"],
    },
    PageInfo {
        id: "screen",
        label: "Screen",
        icon: "screen-share",
        needs: &[],
    },
    PageInfo {
        id: "apps",
        label: "Apps",
        icon: "layout-grid",
        needs: &[],
    },
    PageInfo {
        id: "remote",
        label: "Remote",
        icon: "touchpad",
        needs: &["remotecontrol", "remotekeyboard"],
    },
    PageInfo {
        id: "devices",
        label: "Devices",
        icon: "monitor-smartphone",
        needs: &[],
    },
];

macro_rules! registry {
    ($($var:ident => $module:ident),* $(,)?) => {
        impl Route {
            /// Every page in nav order (`PAGES`).
            pub const ALL: [Route; 10] = [$(Route::$var),*];
        }

        /// Every page's state.
        #[derive(Default)]
        pub struct Pages {
            $(pub $module: $module::State,)*
        }

        /// A page's own message.
        #[derive(Debug, Clone)]
        pub enum PageMsg {
            $($var($module::Msg),)*
        }

        impl Pages {
            /// The page was shown: its own reads.
            pub fn open(&mut self, r: Route, cx: &mut Cx) -> Task<Message> {
                match r {
                    $(Route::$var => $module::open(&mut self.$module, cx),)*
                }
            }

            /// After every update: the page's effects (what it reads again
            /// when what it is keyed on changed).
            pub fn follow(&mut self, r: Route, cx: &mut Cx) -> Task<Message> {
                match r {
                    $(Route::$var => $module::follow(&mut self.$module, cx),)*
                }
            }

            pub fn update(&mut self, msg: PageMsg, cx: &mut Cx) -> Task<Message> {
                match msg {
                    $(PageMsg::$var(m) => $module::update(&mut self.$module, cx, m),)*
                }
            }

            pub fn view<'a>(&'a self, r: Route, cx: &'a Cx) -> Element<'a, Message> {
                match r {
                    $(Route::$var => $module::view(&self.$module, cx),)*
                }
            }

            /// The page's dialog and sheet, over the window.
            pub fn layers<'a>(&'a self, r: Route, cx: &'a Cx) -> Layers<'a> {
                match r {
                    $(Route::$var => $module::layers(&self.$module, cx),)*
                }
            }

            /// `--shot=<scene>`: set the page up as the reference shot shows it.
            pub fn scene(&mut self, r: Route, cx: &mut Cx, scene: &str) -> Task<Message> {
                match r {
                    $(Route::$var => $module::scene(&mut self.$module, cx, scene),)*
                }
            }

            /// The page starts over (it is shown again).
            pub fn reset(&mut self, r: Route) {
                match r {
                    $(Route::$var => self.$module = $module::State::default(),)*
                }
            }

            /// The page on screen's subscription (a page off screen runs none).
            pub fn subscription(&self, r: Route, cx: &Cx) -> Subscription<Message> {
                match r {
                    $(Route::$var => $module::subscription(&self.$module, cx),)*
                }
            }
        }

        /// The demo's answer to `cmd` from the page that owns it (devmock.js'
        /// answers live with their page, so the slices never share a match).
        pub fn demo(d: &crate::demo::Demo, cmd: &str, args: &serde_json::Value) -> Option<Result<serde_json::Value, String>> {
            None$(.or_else(|| $module::demo(d, cmd, args)))*
        }

        /// A scene's changes to the demo's answers, page by page.
        pub fn demo_scene(d: &mut crate::demo::Demo, scene: &str) {
            $($module::demo_scene(d, scene);)*
        }
    };
}

registry! {
    Phone => phone,
    Messages => messages,
    Contacts => contacts,
    Notifications => notifications,
    Media => media,
    Files => files,
    Screen => screen,
    Apps => apps,
    Remote => remote,
    Devices => devices,
}

/// What a page shows over the window: a sheet and a dialog (a modal, centred).
#[derive(Default)]
pub struct Layers<'a> {
    pub sheet: Option<Sheet<'a, Message>>,
    pub dialog: Option<Dialog<'a, Message>>,
}

impl Route {
    pub fn index(self) -> usize {
        Route::ALL.iter().position(|r| *r == self).unwrap_or(0)
    }

    pub fn info(self) -> &'static PageInfo {
        &PAGES[self.index()]
    }

    /// The public id (`phone`, `messages` …).
    pub fn id(self) -> &'static str {
        self.info().id
    }

    pub fn label(self) -> &'static str {
        self.info().label
    }

    pub fn from_id(id: &str) -> Option<Route> {
        Route::ALL.iter().copied().find(|r| r.id() == id)
    }
}

/// App.svelte's `pages`: the pages the rail shows. A page shows when the
/// phone offers what it needs (what it offered last time, while it is out of
/// reach); with no phone paired at all the welcome (Devices) is all there is.
pub fn visible(store: &crate::store::Store) -> Vec<Route> {
    if !store.paired() {
        return vec![Route::Devices];
    }
    let d = store.device();
    Route::ALL
        .iter()
        .copied()
        .filter(|r| {
            let needs = r.info().needs;
            let Some(d) = d else { return true };
            if needs.is_empty() {
                return true;
            }
            let have = if store.usable() {
                &d.loaded
            } else {
                &d.supported
            };
            have.is_empty() || needs.iter().any(|n| have.iter().any(|h| h == n))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_registry_is_pages_in_order_and_the_public_ids() {
        assert_eq!(
            Route::ALL.map(Route::id),
            mobile_core::launch::PAGES,
            "the ids are `--page`'s (public API)"
        );
        for r in Route::ALL {
            assert_eq!(Route::from_id(r.id()), Some(r));
            assert!(ewe::icon::exists(r.info().icon), "{}", r.info().icon);
        }
        // icons.js' names for the rail
        for (r, key) in Route::ALL.iter().zip([
            "phone",
            "messages",
            "contacts",
            "bell",
            "music",
            "folder",
            "screenShare",
            "grid",
            "touchpad",
            "devices",
        ]) {
            assert_eq!(r.info().icon, crate::icons::lucide(key));
        }
    }
}
