use iced::widget::canvas::{self, LineCap, LineJoin, Path, Stroke};
use iced::{Color, Element, Length, Point, Size, Theme};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Sidebar,
    PrevPage,
    NextPage,
    ZoomOut,
    ZoomIn,
    FitWidth,
    FitPage,
    Continuous,
    Invert,
    RotateLeft,
    RotateRight,
    SelectText,
    Find,
    Bookmark,
}

pub fn toolbar_icon<'a, Message: 'a>(kind: IconKind, active: bool) -> Element<'a, Message> {
    iced::widget::canvas(ToolbarIcon { kind, active })
        .width(Length::Fixed(18.0))
        .height(Length::Fixed(18.0))
        .into()
}

struct ToolbarIcon {
    kind: IconKind,
    active: bool,
}

impl<Message> canvas::Program<Message> for ToolbarIcon {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        theme: &Theme,
        bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let color = if self.active {
            Color::WHITE
        } else if matches!(theme, Theme::Light) {
            Color::from_rgb(0.14, 0.15, 0.18)
        } else {
            Color::from_rgb(0.92, 0.93, 0.96)
        };
        let stroke = || {
            Stroke::default()
                .with_color(color)
                .with_width(1.75)
                .with_line_cap(LineCap::Round)
                .with_line_join(LineJoin::Round)
        };

        let w = bounds.width;
        let h = bounds.height;
        let p = |x: f32, y: f32| Point::new(x * w, y * h);

        match self.kind {
            IconKind::Sidebar => {
                frame.stroke(&Path::rectangle(p(0.12, 0.16), Size::new(w * 0.76, h * 0.68)), stroke());
                frame.stroke(&Path::line(p(0.40, 0.16), p(0.40, 0.84)), stroke());
                frame.stroke(&Path::line(p(0.21, 0.34), p(0.31, 0.34)), stroke());
                frame.stroke(&Path::line(p(0.21, 0.50), p(0.31, 0.50)), stroke());
                frame.stroke(&Path::line(p(0.21, 0.66), p(0.31, 0.66)), stroke());
            }
            IconKind::PrevPage => {
                frame.stroke(
                    &Path::new(|b| {
                        b.move_to(p(0.64, 0.22));
                        b.line_to(p(0.34, 0.50));
                        b.line_to(p(0.64, 0.78));
                    }),
                    stroke(),
                );
            }
            IconKind::NextPage => {
                frame.stroke(
                    &Path::new(|b| {
                        b.move_to(p(0.36, 0.22));
                        b.line_to(p(0.66, 0.50));
                        b.line_to(p(0.36, 0.78));
                    }),
                    stroke(),
                );
            }
            IconKind::ZoomOut => {
                frame.stroke(&Path::line(p(0.24, 0.50), p(0.76, 0.50)), stroke());
            }
            IconKind::ZoomIn => {
                frame.stroke(&Path::line(p(0.24, 0.50), p(0.76, 0.50)), stroke());
                frame.stroke(&Path::line(p(0.50, 0.24), p(0.50, 0.76)), stroke());
            }
            IconKind::FitWidth => {
                frame.stroke(&Path::rectangle(p(0.14, 0.20), Size::new(w * 0.72, h * 0.60)), stroke());
                frame.stroke(&Path::line(p(0.26, 0.50), p(0.74, 0.50)), stroke());
                frame.stroke(
                    &Path::new(|b| {
                        b.move_to(p(0.36, 0.38));
                        b.line_to(p(0.24, 0.50));
                        b.line_to(p(0.36, 0.62));
                        b.move_to(p(0.64, 0.38));
                        b.line_to(p(0.76, 0.50));
                        b.line_to(p(0.64, 0.62));
                    }),
                    stroke(),
                );
            }
            IconKind::FitPage => {
                frame.stroke(&Path::rectangle(p(0.20, 0.14), Size::new(w * 0.60, h * 0.72)), stroke());
                frame.stroke(
                    &Path::new(|b| {
                        b.move_to(p(0.36, 0.30));
                        b.line_to(p(0.64, 0.30));
                        b.line_to(p(0.64, 0.54));
                        b.move_to(p(0.64, 0.70));
                        b.line_to(p(0.36, 0.70));
                        b.line_to(p(0.36, 0.46));
                    }),
                    stroke(),
                );
            }
            IconKind::Continuous => {
                frame.stroke(&Path::rectangle(p(0.24, 0.10), Size::new(w * 0.52, h * 0.32)), stroke());
                frame.stroke(&Path::rectangle(p(0.24, 0.58), Size::new(w * 0.52, h * 0.32)), stroke());
            }
            IconKind::Invert => {
                frame.stroke(&Path::circle(p(0.50, 0.50), w * 0.34), stroke());
                frame.fill(
                    &Path::new(|b| {
                        b.arc(canvas::path::Arc {
                            center: p(0.50, 0.50),
                            radius: w * 0.34,
                            start_angle: iced::Radians(-std::f32::consts::FRAC_PI_2),
                            end_angle: iced::Radians(std::f32::consts::FRAC_PI_2),
                        });
                        b.close();
                    }),
                    color,
                );
            }
            IconKind::RotateLeft => {
                frame.stroke(
                    &Path::new(|b| {
                        b.arc(canvas::path::Arc {
                            center: p(0.52, 0.54),
                            radius: w * 0.30,
                            start_angle: iced::Radians(-std::f32::consts::FRAC_PI_2),
                            end_angle: iced::Radians(std::f32::consts::PI * 0.95),
                        });
                    }),
                    stroke(),
                );
                frame.stroke(
                    &Path::new(|b| {
                        b.move_to(p(0.46, 0.12));
                        b.line_to(p(0.32, 0.25));
                        b.line_to(p(0.48, 0.35));
                    }),
                    stroke(),
                );
            }
            IconKind::RotateRight => {
                frame.stroke(
                    &Path::new(|b| {
                        b.arc(canvas::path::Arc {
                            center: p(0.48, 0.54),
                            radius: w * 0.30,
                            start_angle: iced::Radians(-std::f32::consts::FRAC_PI_2),
                            end_angle: iced::Radians(-std::f32::consts::PI * 1.95),
                        });
                    }),
                    stroke(),
                );
                frame.stroke(
                    &Path::new(|b| {
                        b.move_to(p(0.54, 0.12));
                        b.line_to(p(0.68, 0.25));
                        b.line_to(p(0.52, 0.35));
                    }),
                    stroke(),
                );
            }
            IconKind::SelectText => {
                frame.stroke(&Path::line(p(0.34, 0.18), p(0.66, 0.18)), stroke());
                frame.stroke(&Path::line(p(0.50, 0.18), p(0.50, 0.82)), stroke());
                frame.stroke(&Path::line(p(0.34, 0.82), p(0.66, 0.82)), stroke());
            }
            IconKind::Find => {
                frame.stroke(&Path::circle(p(0.43, 0.43), w * 0.25), stroke());
                frame.stroke(&Path::line(p(0.62, 0.62), p(0.84, 0.84)), stroke());
            }
            IconKind::Bookmark => {
                frame.stroke(
                    &Path::new(|b| {
                        b.move_to(p(0.28, 0.16));
                        b.line_to(p(0.72, 0.16));
                        b.line_to(p(0.72, 0.84));
                        b.line_to(p(0.50, 0.66));
                        b.line_to(p(0.28, 0.84));
                        b.close();
                    }),
                    stroke(),
                );
            }
        }

        vec![frame.into_geometry()]
    }
}
