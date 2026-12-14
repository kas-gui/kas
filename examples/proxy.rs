// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Asynchronous events using a proxy
//!
//! This is a copy-cat of Druid's async event example, demonstrating usage of
//! `Runner::create_proxy()`. For a more integrated approach to async, see
//! `EventState::send_async()` and `send_spawn()`.

use std::thread;
use std::time::{Duration, Instant};

use kas::prelude::*;
use kas::widgets::Label;

#[derive(Debug)]
struct SetColor(Color);

struct AppData {
    color: Option<Color>,
}

impl kas::runner::AppData for AppData {
    fn handle_message(&mut self, messages: &mut impl kas::runner::ReadMessage) {
        if let Some(SetColor(color)) = messages.try_pop() {
            self.color = Some(color);
        }
    }
}

fn main() -> kas::runner::Result<()> {
    env_logger::init();

    let data = AppData { color: None };
    let app = kas::runner::Runner::new(data)?;

    // We construct a proxy from the app to enable cross-thread communication.
    let proxy = app.create_proxy();
    thread::spawn(move || generate_colors(proxy));

    let ui = Label::new("Loading...")
        .map_any()
        .align(AlignHints::CENTER)
        .draw_if(|_, data: &AppData| data.color.is_none())
        .contain_in_square(100.0)
        .with_background(Color::DEFAULT)
        .on_update(|cx, container, data| {
            if let Some(c) = data.color {
                container.set_background_color(cx, c);
            }
        });

    app.with(ui, "Async event demo", Properties::dialog_defaults())
        .run()
}

fn generate_colors(mut proxy: kas::runner::Proxy) {
    // Loading takes time:
    thread::sleep(Duration::from_secs(1));

    // This function is called in a separate thread, and runs until the program ends.
    let start_time = Instant::now();

    loop {
        let hue = (Instant::now() - start_time).as_secs_f32() / 5.0;

        // convert from HSV, using S=V=1 (see Wikipedia):
        let f = |n| {
            let k: f32 = (n + hue * 6.0) % 6.0;
            let f = 1.0 - k.min(4.0 - k).clamp(0.0, 1.0);
            (f * 255.0).cast_to(kas::cast::Nearest)
        };
        let c = Color::rgb(f(5.0), f(3.0), f(1.0));

        if proxy.push(SetColor(c)).is_err() {
            // Sending failed; we should quit
            break;
        }

        thread::sleep(Duration::from_millis(20));
    }
}
