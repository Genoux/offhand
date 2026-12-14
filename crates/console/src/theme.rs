//! The design tokens the window is drawn from, and the three functions that
//! move between them.
//!
//! Taken from the island in overlay.rs so the window and the overlay read as
//! one product: its ground colour, its restraint, one warm accent that only
//! ever means "live".
//!
//! One module rather than a block at the top of `main.rs`, because these are
//! the values every other module reaches for: a colour that lives beside the
//! screen that happens to use it first is a colour the next screen invents
//! again slightly differently.

use iced::{Color, Font};

// The face the desktop is already wearing: the same family the bar, launcher
// and lock screen name, so the window does not read as a visitor. A family
// name rather than a vendored file because it is not ours to ship; where it
// is missing, iced falls back to the system sans on its own.
pub(crate) const UI_FONT: Font = Font::with_name("SF Pro Text");
pub(crate) const SEMIBOLD: Font = Font {
    weight: iced::font::Weight::Semibold,
    ..UI_FONT
};

pub(crate) const BG: Color = Color {
    r: 0.043,
    g: 0.043,
    b: 0.051,
    a: 1.0,
};
pub(crate) const FG: Color = Color {
    r: 0.929,
    g: 0.929,
    b: 0.937,
    a: 1.0,
};
pub(crate) const MUTED: Color = Color {
    r: 0.667,
    g: 0.667,
    b: 0.690,
    a: 1.0,
};
pub(crate) const FAINT: Color = Color {
    r: 0.565,
    g: 0.565,
    b: 0.592,
    a: 1.0,
};
pub(crate) const LINE: Color = Color {
    r: 0.114,
    g: 0.118,
    b: 0.129,
    a: 1.0,
}; // #1D1E21
/// The lifted surface a card sits on. Half a step off the ground rather than a
/// full one: a card already carries a hairline and a shadow, and three depth
/// cues on one rectangle - repeated down a page of them - is what turned the
/// Overview into a stack of grey plates. The container recedes; the words on
/// it are the thing to see.
pub(crate) const RAISED: Color = Color {
    r: 0.086,
    g: 0.090,
    b: 0.098,
    a: 1.0,
}; // #161719
/// Any line drawn *on* a card - its border, and any rule inside it.
///
/// `LINE` is a page-ground colour and is one value off `RAISED`: a hairline in
/// `LINE` on a card is invisible, which is worse than having no rule at all,
/// because the space it was given to occupy stays behind and reads as two
/// halves of a card drifting apart. The border already knew this; the rule did
/// not, so both now come from here and cannot drift.
///
/// A hairline, not an outline. At #3D3F43 every card was drawn as a box first
/// and read as content second - seven outlined rectangles on one page. This is
/// the lowest value that still separates a card from the ground and still
/// shows up as a rule *on* the card.
pub(crate) const EDGE: Color = Color {
    r: 0.157,
    g: 0.165,
    b: 0.173,
    a: 1.0,
}; // #282A2C
/// The logo's bone, for whatever invites a click or carries emphasis. It was
/// the status green, and green on every toggle, button and heatmap cell made
/// the whole window read as green rather than green reading as "healthy".
pub(crate) const ACCENT: Color = Color {
    r: 0.953,
    g: 0.937,
    b: 0.902,
    a: 1.0,
}; // #F3EFE6
pub(crate) const STARTING: Color = Color {
    r: 0.929,
    g: 0.612,
    b: 0.216,
    a: 1.0,
}; // #ED9C37
pub(crate) const ERR: Color = Color {
    r: 0.831,
    g: 0.451,
    b: 0.420,
    a: 1.0,
}; // #D4736B
/// "Nothing to do", and the only green in the product: one meaning per colour,
/// green is fine, red is not. A muted olive was tried and beside a green accent
/// read as a second, dirtier green.
pub(crate) const OK: Color = Color {
    r: 0.180,
    g: 0.835,
    b: 0.451,
    a: 1.0,
}; // #2ED573
/// "Something needs you" - and the same amber as STARTING, on the same
/// principle as OK above. One meaning per colour: green is fine, amber warns,
/// red is a failure. A broken install is not a failure of Offhand's, it is a job
/// waiting to be done, so it takes the middle one.
pub(crate) const WARN: Color = STARTING;
pub(crate) const ON_ACCENT: Color = Color {
    r: 0.078,
    g: 0.082,
    b: 0.059,
    a: 1.0,
};

pub(crate) fn wayland_blur(wayland: bool, desktop: &str) -> bool {
    wayland
        && desktop
            .split(':')
            .any(|name| name.eq_ignore_ascii_case("Hyprland") || name.eq_ignore_ascii_case("KDE"))
}

pub(crate) fn window_background(glass: bool) -> Color {
    dissolve(BG, if glass { 0.91 } else { 1.0 })
}

pub(crate) const RADIUS: f32 = 8.0;

pub(crate) const CARD_RADIUS: f32 = 12.0;
pub(crate) const BANNER_CORNER: f32 = 24.0;

/// Every border here is a hairline. Nothing is outlined heavier than this:
/// depth comes from surface colour, never from stroke weight - see `EDGE`,
/// which had to be lowered for exactly that reason.
pub(crate) const HAIRLINE: f32 = 1.0;

pub(crate) const CONTROL_HEIGHT: f32 = 32.0;
pub(crate) const ICON_SIZE: f32 = 18.0;
pub(crate) const ICON_BUTTON: f32 = 28.0;

/// The type scale. Five steps, because eleven sizes spread over 4px - which is
/// what this crate had - is not a hierarchy, it is noise: nothing reads as
/// deliberately smaller than anything else, it just reads as inconsistent.
/// MICRO is the floor at 12: below that the timestamps and legend labels were
/// unreadable at normal viewing distance. Nothing above TITLE belongs here -
/// hero numerals and display serif set their own size at the call site because
/// they are art, not text.
pub(crate) const MICRO: f32 = 12.0;
pub(crate) const LABEL: f32 = 13.0;
pub(crate) const BODY: f32 = 14.0;
pub(crate) const HEAD: f32 = 16.0;
pub(crate) const DISPLAY: f32 = 20.0;
pub(crate) const TITLE: f32 = 24.0;

/// The text inside a control. One size, so a row's button and a row's dropdown
/// do not read as two different weights of the same decision.
pub(crate) const CONTROL_TEXT: f32 = LABEL;

pub(crate) const TITLE_BAR_HEIGHT: f32 = 52.0;

/// How far back the Overview keeps daily counts. Not the number of weeks on
/// screen: the calendar draws as many weeks as the pane is wide, so this is
/// the ceiling for a very wide window - two years, past which a dictation
/// habit is better summarised than drawn.
pub(crate) const CALENDAR_WEEKS: usize = 104;
pub(crate) const CALENDAR_DAYS: usize = CALENDAR_WEEKS * 7;

/// One calendar cell, and the gap between two of them. Fixed rather than
/// stretched to the pane: a heat cell is read by colour, and colour on a
/// square is easier to compare than colour on a rectangle that changes shape
/// with the window. The pane's width buys more weeks instead.
pub(crate) const CELL: f32 = 12.0;
pub(crate) const CELL_GAP: f32 = 3.0;
/// The Mon/Wed/Fri gutter down the left of the grid.
pub(crate) const WEEKDAY_GUTTER: f32 = 28.0;

/// The one gap between everything on the Overview - between cards, and
/// between the tiles in a row. A page of cards with three different gaps in it
/// reads as a page of cards that were placed one at a time.
pub(crate) const GAP: f32 = 12.0;

pub(crate) const HEADER_GAP: f32 = 24.0;
/// Where the first thing on a page sits. Padding inside the scroll, so it
/// is room above the heading and below the last row - it moves with them,
/// and at either end of the page there is still air.
pub(crate) const PAGE_TOP: f32 = 32.0;

/// The pane's left margin, and the base for the content's right margin. One
/// constant so the page reads as evenly framed even though the two sides get
/// there differently - the left is a pane pad, the right is the same room
/// plus the scrollbar's own footprint.
pub(crate) const PANE_INSET: f32 = 32.0;
/// Where the text stops on the right: the left margin plus clearance for the
/// scrollbar (width 4, margin 2 on each side of its track), so a visible
/// scroller never sits on top of a letter.
pub(crate) const CONTENT_RIGHT: f32 = PANE_INSET;
/// History keeps its text on the page grid while the hover surface reaches
/// past it. The same value is the row's inner inset and the surface's bleed.
pub(crate) const ENTRY_INSET: f32 = 12.0;
/// Between a row's label and the line under it - a description, a filename, a
/// version note. One value because it is one relationship: the second line
/// belongs to the label above it, and three rows that each guessed at that gap
/// are three rows that eventually disagree.
pub(crate) const LABEL_GAP: f32 = 4.0;
pub(crate) const ROW_PAD: f32 = 8.0;
pub(crate) const GROUP_PAD: f32 = 24.0;
pub(crate) const GROUP_GAP: f32 = 6.0;

pub(crate) const FADE: u64 = 200;
pub(crate) const COPIED: u64 = 1600;

pub(crate) fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(4)
}

/// 0.0 at `since`, 1.0 once `ms` has passed.
pub(crate) fn progress(since: std::time::Instant, now: std::time::Instant, ms: u64) -> f32 {
    crate::motion::ease(now.saturating_duration_since(since).as_millis() as f32 / ms as f32)
}

/// Blend two colours, for hover states and the settling of a fade.
pub(crate) fn mix(from: Color, to: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::from_rgba(
        from.r + (to.r - from.r) * t,
        from.g + (to.g - from.g) * t,
        from.b + (to.b - from.b) * t,
        from.a + (to.a - from.a) * t,
    )
}

/// A colour arriving from the page ground. Iced paints text and buttons at
/// full opacity regardless of `Color.a`, so a fade has to walk the RGB or
/// the label pops in already painted.
pub(crate) fn emerge(colour: Color, t: f32) -> Color {
    mix(BG, colour, t)
}

/// A colour at `t` opacity, for anything that has to leave rather than arrive.
///
/// The counterpart to [`emerge`], and the two are not interchangeable. `emerge`
/// walks RGB toward `BG`, which is right for a thing appearing on a page whose
/// ground is `BG`: the colour it fades from is the colour already there. It is
/// wrong for a thing that has to stop existing. A panel walked to `BG` is still
/// an opaque rectangle, and over a page with words on it that rectangle is a
/// hole punched through them - which is exactly what the microphone dialog left
/// behind on its way out, a `BG` plate sitting over the settings rows for as
/// long as the fade lasted.
///
/// Alpha is the only fade that ends in nothing. It works on text too, despite
/// what `emerge` says above: `iced_graphics::text::to_color` takes the colour
/// through `into_rgba8` and hands all four channels to cosmic-text.
pub(crate) fn dissolve(colour: Color, t: f32) -> Color {
    Color {
        a: colour.a * t.clamp(0.0, 1.0),
        ..colour
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blur_requires_a_known_wayland_desktop_on_linux() {
        assert!(wayland_blur(true, "Hyprland"));
        assert!(wayland_blur(true, "KDE:Plasma"));
        assert!(!wayland_blur(false, "KDE"));
        assert!(!wayland_blur(true, ""));
        assert!(!wayland_blur(true, "unknown"));
    }

    #[test]
    fn glass_keeps_secondary_text_readable_over_white() {
        let bg = window_background(true);
        let over_white = mix(Color::WHITE, bg, bg.a);
        let luminance = |c: Color| {
            let linear = |v: f32| ((v + 0.055) / 1.055).powf(2.4);
            0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
        };
        assert!(bg.a < 1.0);
        assert!((luminance(FAINT) + 0.05) / (luminance(over_white) + 0.05) >= 4.5);
        assert_eq!(window_background(false), BG);
    }
}
