use crate::theme::{BANNER_CORNER, BG, BODY, MICRO};
use crate::Message;
use iced::widget::{column, container, image, row, stack, svg, text, text_input, Space, Svg};
use iced::{Background, Border, Color, Element, Fill, Font, Task};

#[derive(Clone, Copy)]
pub(super) enum Photo {
    Woodland,
    Micro,
    Portrait,
}

pub(super) fn preload_images() -> Task<Message> {
    Task::batch(
        [Photo::Micro, Photo::Woodland, Photo::Portrait]
            .map(|photo| iced_runtime::image::allocate(banner_image(photo))),
    )
    .collect()
    .map(Message::BannersAllocated)
}

pub(super) fn banner(
    title: impl Into<String>,
    description: impl Into<String>,
    wide: bool,
    compact: bool,
    photo: Photo,
) -> Element<'static, Message> {
    let height = if compact {
        180.0
    } else if wide {
        222.0
    } else {
        232.0
    };
    let photograph = image(banner_image(photo));
    let photograph = match photo {
        Photo::Woodland | Photo::Micro => photograph,
        Photo::Portrait => photograph.crop(iced::Rectangle {
            x: 0,
            y: 0,
            width: if wide { 1140 } else { 1000 },
            height: 610,
        }),
    };
    let photograph = photograph
        .width(Fill)
        .height(height)
        .content_fit(iced::ContentFit::Cover);
    let shade = container(Space::new().width(Fill).height(Fill))
        .width(Fill)
        .height(Fill)
        .style(move |_| container::Style {
            background: Some(Background::Gradient(
                iced::gradient::Linear::new(iced::Radians(0.0))
                    .add_stop(0.0, Color::from_rgba(0.02, 0.02, 0.02, 0.6))
                    .add_stop(
                        1.0,
                        Color::from_rgba(0.02, 0.02, 0.02, if wide { 0.08 } else { 0.32 }),
                    )
                    .into(),
            )),
            ..Default::default()
        });
    let introduction = container(
        column![
            text(title.into())
                .font(Font::with_name("Noto Serif Display"))
                .size(if wide { 36 } else { 32 })
                .line_height(1.12)
                .color(Color::from_rgb8(245, 242, 232)),
            Space::new().height(14),
            text(description.into())
                .size(BODY)
                .line_height(1.55)
                .color(Color::from_rgb8(208, 206, 194)),
        ]
        .max_width(420),
    )
    .padding(if wide { 30 } else { 24 })
    .width(Fill)
    .height(height)
    .align_y(iced::Center);
    let corners = banner_corners(height);
    // iced only clips layers above the first one. Give the photograph a
    // bounded layer so Cover cannot spill over the heading on software renderers.
    stack![
        Space::new().width(Fill).height(height),
        photograph,
        shade,
        corners,
        introduction
    ]
    .clip(true)
    .into()
}

pub(super) fn summary_banner(
    words: String,
    comparison: String,
    width: f32,
) -> Element<'static, Message> {
    let wide = width >= 650.0;
    let height = 180.0;
    let photograph = image(banner_image(Photo::Micro))
        .width(Fill)
        .height(height)
        .content_fit(iced::ContentFit::Cover);
    let corners = banner_corners(height);
    let shade = container(Space::new().width(Fill).height(Fill))
        .width(Fill)
        .height(height)
        .style(|_| container::Style {
            background: Some(Background::Gradient(
                iced::gradient::Linear::new(iced::Radians(0.0))
                    .add_stop(0.0, Color::from_rgba(0.02, 0.02, 0.02, 0.48))
                    .add_stop(0.55, Color::from_rgba(0.02, 0.02, 0.02, 0.16))
                    .add_stop(1.0, Color::TRANSPARENT)
                    .into(),
            )),
            ..Default::default()
        });
    let copy = container(column![
        text("Words this week")
            .size(BODY)
            .color(Color::from_rgb8(224, 222, 212)),
        Space::new().height(8),
        text(words)
            .font(Font::with_name("Noto Serif Display"))
            .size(if wide { 48 } else { 42 })
            .line_height(1.1)
            .color(Color::from_rgb8(245, 242, 232)),
        Space::new().height(14),
        text(comparison)
            .size(MICRO)
            .color(Color::from_rgb8(208, 206, 194)),
    ])
    .padding(if wide { 28 } else { 24 })
    .height(height)
    .width(Fill)
    .align_y(iced::Center);
    stack![
        Space::new().width(Fill).height(height),
        photograph,
        shade,
        corners,
        copy
    ]
    .clip(true)
    .into()
}

pub(super) fn input_style(
    _: &iced::Theme,
    _: text_input::Status,
    amount: f32,
) -> text_input::Style {
    use crate::theme::*;
    text_input::Style {
        background: Background::Color(mix(BG, RAISED, 0.24 * amount)),
        border: Border {
            radius: RADIUS.into(),
            width: HAIRLINE,
            color: mix(EDGE, FG, 0.20 * amount),
        },
        icon: MUTED,
        placeholder: MUTED,
        value: FG,
        selection: mix(BG, ACCENT, 0.35),
    }
}

fn banner_image(photo: Photo) -> image::Handle {
    static WOODLAND: std::sync::LazyLock<image::Handle> = std::sync::LazyLock::new(|| {
        image::Handle::from_bytes(
            include_bytes!("../../../../assets/style-woodland.jpg").as_slice(),
        )
    });
    static PORTRAIT: std::sync::LazyLock<image::Handle> = std::sync::LazyLock::new(|| {
        image::Handle::from_bytes(
            include_bytes!("../../../../assets/vocabulary-nick-fancher.jpg").as_slice(),
        )
    });
    static MICRO: std::sync::LazyLock<image::Handle> = std::sync::LazyLock::new(|| {
        image::Handle::from_bytes(
            include_bytes!("../../../../assets/overview-mouthwash-wide.jpg").as_slice(),
        )
    });
    match photo {
        Photo::Micro => MICRO.clone(),
        Photo::Woodland => WOODLAND.clone(),
        Photo::Portrait => PORTRAIT.clone(),
    }
}

fn banner_corners(height: f32) -> Element<'static, Message> {
    use std::sync::LazyLock;

    // The software renderer dropped three corners of a full-width canvas.
    static CORNERS: LazyLock<[svg::Handle; 4]> = LazyLock::new(|| {
        [0, 90, 270, 180].map(|angle| {
            svg::Handle::from_memory(
                format!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24">
                    <path transform="rotate({angle} 12 12)" d="M0 0H24C4 0 0 4 0 24Z"/>
                </svg>"#
                )
                .into_bytes(),
            )
        })
    });
    let [tl, tr, bl, br] = CORNERS.clone().map(|handle| {
        Svg::new(handle)
            .width(BANNER_CORNER)
            .height(BANNER_CORNER)
            .style(|_, _| svg::Style { color: Some(BG) })
    });
    column![
        row![tl, Space::new().width(Fill), tr],
        Space::new().height(Fill),
        row![bl, Space::new().width(Fill), br]
    ]
    .height(height)
    .into()
}
