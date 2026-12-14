//! The looks of ewe Mobile's stylesheet (`app.css`) no design-system card
//! has, from tokens only: each a `Button::custom` / `Container::custom` over
//! the theme's colours and shapes.

use ewe::iced::widget::{button, container};
use ewe::iced::{Border, Shadow};
use ewe::theme::{Button, Container, Rgba, Theme, Tone, bg, color, outline, rounded};

/// `.plate`: the phone in use at the top of the rail — `surface-raised` with
/// a `border-subtle` edge, `primary` corners; `surface-hover` under the
/// pointer; `accent-subtle` without an edge when Devices is open. In the
/// narrow rail it has no fill and no edge of its own.
pub fn plate(selected: bool, compact: bool) -> Button<'static> {
    Button::custom(move |t: &Theme, status| {
        let tk = t.tokens();
        let c = &tk.color;
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let fill = if selected {
            Some(c.accent_subtle)
        } else if hovered {
            Some(c.surface_hover)
        } else if compact {
            None
        } else {
            Some(c.surface_raised)
        };
        let edge = if selected || compact {
            Rgba::TRANSPARENT
        } else {
            c.border_subtle
        };
        button::Style {
            background: fill.map(bg),
            text_color: color(c.text_primary),
            border: outline(edge, tk.shape.border_1, tk.shape.primary),
            shadow: Shadow::default(),
            snap: true,
        }
    })
}

/// `.plate__glyph`: `surface-hover`, `secondary` corners.
pub fn plate_glyph() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        container::Style {
            background: Some(bg(tk.color.surface_hover)),
            border: rounded(tk.shape.secondary),
            ..Default::default()
        }
    })
}

/// `.ewe-avatar__status`: a dot in `success` (or `text-disabled` when
/// offline) with a 2px `surface-base` ring.
pub fn status_dot(online: bool) -> Container<'static> {
    Container::custom(move |t: &Theme| {
        let tk = t.tokens();
        let c = &tk.color;
        container::Style {
            background: Some(bg(if online { c.success } else { c.text_disabled })),
            border: Border {
                color: color(c.surface_base),
                width: tk.shape.border_2,
                radius: tk.shape.full.into(),
            },
            ..Default::default()
        }
    })
}

/// `.hero__glyph`: the accent wash, `rounded` corners.
pub fn hero_glyph() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        container::Style {
            background: Some(bg(tk.color.accent_subtle)),
            border: rounded(tk.shape.rounded),
            ..Default::default()
        }
    })
}

/// `.ewe-appwin__pane .ewe-card.ewe-card--interactive` (the Phone page's
/// tiles): `surface-overlay` in the pane with a `border-subtle` edge and
/// `rounded` corners, `surface-hover` under the pointer, `surface-pressed`
/// while pressed; a disabled one keeps its fill (`.tile:disabled`).
pub fn tile() -> Button<'static> {
    Button::custom(|t: &Theme, status| {
        let tk = t.tokens();
        let c = &tk.color;
        let fill = match status {
            button::Status::Hovered => c.surface_hover,
            button::Status::Pressed => c.surface_pressed,
            _ => c.surface_overlay,
        };
        button::Style {
            background: Some(bg(fill)),
            text_color: color(if status == button::Status::Disabled {
                c.text_disabled
            } else {
                c.text_primary
            }),
            border: outline(c.border_subtle, tk.shape.border_1, tk.shape.rounded),
            shadow: Shadow::default(),
            snap: true,
        }
    })
}

/// `.ewe-card__icon`: `surface-hover`, `primary` corners.
pub fn card_icon() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        container::Style {
            background: Some(bg(tk.color.surface_hover)),
            border: rounded(tk.shape.primary),
            ..Default::default()
        }
    })
}

/// `.pairkey`: the verification key — `surface-hover`, `slight` corners.
pub fn pairkey() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        container::Style {
            background: Some(bg(tk.color.surface_hover)),
            text_color: Some(color(tk.color.text_primary)),
            border: rounded(tk.shape.slight),
            ..Default::default()
        }
    })
}

/// `.ewe-step.is-current .ewe-step__dot`: the solid accent, round (the
/// welcome's own `accent-subtle` rule sits in a lower cascade layer and
/// never applies — the reference shows the solid dots).
pub fn step_dot() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        container::Style {
            background: Some(bg(tk.color.accent)),
            text_color: Some(color(tk.color.on_accent)),
            border: rounded(tk.shape.full),
            ..Default::default()
        }
    })
}

/// `.cover--none` / an app icon that is not there: `surface-hover`,
/// `primary` corners.
pub fn placeholder(radius: f32) -> Container<'static> {
    Container::custom(move |t: &Theme| {
        let tk = t.tokens();
        container::Style {
            background: Some(bg(tk.color.surface_hover)),
            text_color: Some(color(tk.color.text_muted)),
            border: rounded(radius),
            ..Default::default()
        }
    })
}

/// `.apphead__icon--none`: `surface-sunken`, `slight` corners.
pub fn apphead_none() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        container::Style {
            background: Some(bg(tk.color.surface_sunken)),
            text_color: Some(color(tk.color.text_muted)),
            border: rounded(tk.shape.slight),
            ..Default::default()
        }
    })
}

/// `.ewe-alert--banner`: the tone's wash (neutral: `surface-raised`) edge to
/// edge, no corners; the 1px bottom edge is drawn by the caller.
pub fn banner(tone: Tone) -> Container<'static> {
    Container::custom(move |t: &Theme| {
        let tk = t.tokens();
        let c = &tk.color;
        container::Style {
            background: Some(bg(if tone == Tone::Neutral {
                c.surface_raised
            } else {
                tone.subtle(c)
            })),
            text_color: Some(color(c.text_primary)),
            ..Default::default()
        }
    })
}

/// A 1px line in `border-subtle` (a banner's bottom edge).
pub fn edge() -> Container<'static> {
    Container::custom(|t: &Theme| container::Style {
        background: Some(bg(t.tokens().color.border_subtle)),
        ..Default::default()
    })
}

/// `.dropveil`: the scrim over the pane while files are dragged over it.
pub fn scrim() -> Container<'static> {
    Container::Scrim
}
