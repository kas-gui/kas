// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Counter example (simple button)

use std::time::{Duration, Instant};

use kas::config::FontClass;
use kas::event::TimerId;
use kas::prelude::*;
use kas::widgets::{Button, format_label, row};

#[cfg(feature = "wgpu")]
type Theme = kas_wgpu::ShadedTheme;
#[cfg(not(feature = "wgpu"))]
type Theme = kas::theme::SimpleTheme;

#[derive(Clone, Debug)]
struct MsgReset;
#[derive(Clone, Debug)]
struct MsgStart;

#[derive(Debug, Default)]
struct Timer {
    elapsed: Duration,
    last: Option<Instant>,
}

const L: TextClass = TextClass::from_str("large").unwrap();
const XL: TextClass = TextClass::from_str("x-large").unwrap();

const TIMER: TimerId = TimerId::new(0, true);

fn make_ui() -> impl Widget<Data = ()> {
    let ui = row![
        format_label!(timer: &Timer, "{}.{:03}", timer.elapsed.as_secs(), timer.elapsed.subsec_millis()).with_class(XL),
        Button::label_msg("&reset", MsgReset)
            .with_class(L)
            .map_any(),
        Button::label_msg("&start / &stop", MsgStart)
            .with_class(L)
            .map_any(),
    ];

    ui.with_state(Timer::default())
        .on_message(|_, timer, MsgReset| *timer = Timer::default())
        .on_message(|cx, timer, MsgStart| {
            let now = Instant::now();
            if let Some(last) = timer.last.take() {
                timer.elapsed += now - last;
            } else {
                timer.last = Some(now);
                cx.request_frame_timer(TIMER);
            }
        })
        .on_timer(TIMER, |cx, _, timer, _| {
            if let Some(last) = timer.last {
                let now = Instant::now();
                timer.elapsed += now - last;
                timer.last = Some(now);
                cx.request_frame_timer(TIMER);
            }
        })
}

fn main() -> kas::runner::Result<()> {
    env_logger::init();

    let props = Properties {
        escapable: true,
        alt_bypass: true,
        decorations: Some(kas::window::Decorations::Border),
        transparent: true,
        ..Properties::dialog_defaults()
    };

    let mut app = kas::runner::Runner::new(())?;
    let _ = app.config_mut().font.add_class(L, FontClass {
        size: PxSize::from_px(24.0).into(),
        ..Default::default()
    });
    let _ = app.config_mut().font.add_class(XL, FontClass {
        size: PxSize::from_px(32.0).into(),
        ..Default::default()
    });
    let _ = app.config_mut().theme.set_active_scheme("dark");
    app.with(make_ui(), "Stopwatch", props)
        .run_with(Theme::new())
}
