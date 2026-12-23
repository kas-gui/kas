// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Simple calculator example (lots of buttons, grid layout)

use std::num::ParseFloatError;
use std::str::FromStr;

use kas::event::NamedKey;
use kas::prelude::*;
use kas::theme::FrameStyle;
use kas::widgets::{AccessLabel, Adapt, Button, Frame, TextInput, column, grid};

type Key = kas::event::Key<kas::event::SmolStr>;

#[cfg(feature = "wgpu")]
type Theme = kas_wgpu::ShadedTheme;
#[cfg(not(feature = "wgpu"))]
type Theme = kas::theme::SimpleTheme;

fn key_button(label: &str) -> Button<AccessLabel> {
    let string = AccessString::from(label);
    let key = string.key().unwrap().0.clone();
    Button::label_msg(string, key)
}
fn key_button_with(label: &str, key: Key) -> Button<AccessLabel> {
    Button::label_msg(label, key.clone()).with_access_key(key)
}

fn calc_ui() -> Box<dyn Widget<Data = ()>> {
    // We could use kas::widget::Text, but TextInput looks better.
    let display = TextInput::read_only(|calc: &Calculator| calc.display())
        .with_multi_line(true)
        .with_lines(3.0, 3.0)
        .with_width_em(5.0, 10.0)
        .with_margin_style(kas::theme::MarginStyle::None);

    let buttons = grid! {
        // Key bindings: C, Del
        (0, 0) => Button::label_msg("&clear", Key::Named(NamedKey::Clear))
            .with_access_key(NamedKey::Delete.into()),
        // Widget is hidden but has key binding.
        // TODO(opt): exclude from layout & drawing.
        (0, 0) => key_button_with("", NamedKey::Backspace.into()),
        (1, 0) => key_button_with("&÷", Key::Character("/".into())),
        (2, 0) => key_button_with("&×", Key::Character("*".into())),
        (3, 0) => key_button_with("&−", Key::Character("-".into())),
        (0, 1) => key_button("&7"),
        (1, 1) => key_button("&8"),
        (2, 1) => key_button("&9"),
        (3, 1..=2) => key_button("&+"),
        (0, 2) => key_button("&4"),
        (1, 2) => key_button("&5"),
        (2, 2) => key_button("&6"),
        (0, 3) => key_button("&1"),
        (1, 3) => key_button("&2"),
        (2, 3) => key_button("&3"),
        (3, 3..=4) => key_button_with("&=", NamedKey::Enter.into()),
        (0..=1, 4) => key_button("&0"),
        (2, 4) => key_button("&."),
    };
    // We use map_any to avoid passing input data (not wanted by buttons):
    let buttons = Frame::new(buttons).with_style(FrameStyle::None).map_any();

    Box::new(
        Adapt::new(column![display, buttons], Calculator::new())
            .on_message(|_, calc, key| calc.handle(key)),
    )
}

fn main() -> kas::runner::Result<()> {
    env_logger::init();

    let mut app = kas::runner::Runner::new(())?;
    let _ = app.config_mut().font.set_size(PxSize::from_px(24.0));
    let props = Properties {
        alt_bypass: true,
        disable_nav_focus: true,
        ..Properties::dialog_defaults()
    };
    app.with_boxed(calc_ui(), "Calculator", props)
        .run_with(Theme::default())
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Op {
    None,
    Add,
    Subtract,
    Multiply,
    Divide,
}

#[derive(Clone, Debug)]
struct Calculator {
    state: Result<f64, ParseFloatError>,
    op: Op,
    line_buf: String,
}

impl Calculator {
    fn new() -> Calculator {
        Calculator {
            state: Ok(0.0),
            op: Op::None,
            line_buf: String::new(),
        }
    }

    fn state_str(&self) -> String {
        match &self.state {
            Ok(x) => x.to_string(),
            Err(e) => format!("{e}"),
        }
    }

    fn display(&self) -> String {
        // Single-line display:
        /*if self.line_buf.is_empty() {
            self.state_str()
        } else {
            self.line_buf.clone()
        }*/

        // Multi-line display:
        let op = match self.op {
            Op::None => "",
            Op::Add => "+",
            Op::Subtract => "−",
            Op::Multiply => "×",
            Op::Divide => "÷",
        };
        format!("{}\n{}\n{}", self.state_str(), op, &self.line_buf)
    }

    fn handle(&mut self, key: Key) {
        match key {
            Key::Named(NamedKey::Clear) | Key::Named(NamedKey::Delete) => {
                self.state = Ok(0.0);
                self.op = Op::None;
                self.line_buf.clear();
            }
            Key::Named(NamedKey::Backspace) => {
                self.line_buf.pop();
            }
            Key::Character(s) if s == "/" => self.do_op(Op::Divide),
            Key::Character(s) if s == "*" => self.do_op(Op::Multiply),
            Key::Character(s) if s == "-" => self.do_op(Op::Subtract),
            Key::Character(s) if s == "+" => self.do_op(Op::Add),
            Key::Named(NamedKey::Enter) => self.do_op(Op::None),
            Key::Character(s) if s.len() == 1 => {
                let c = s.chars().next().unwrap();
                if ('0'..='9').contains(&c) || c == '.' {
                    self.line_buf.push(c);
                }
            }
            _ => (),
        }
    }

    fn do_op(&mut self, next_op: Op) {
        if self.line_buf.is_empty() {
            self.op = next_op;
            return;
        }

        let line = f64::from_str(&self.line_buf);
        self.line_buf.clear();

        if self.op == Op::None {
            self.state = line;
        } else if let Ok(x) = self.state {
            self.state = match line {
                Ok(y) => {
                    match self.op {
                        Op::Divide => Ok(x / y),
                        Op::Multiply => Ok(x * y),
                        Op::Subtract => Ok(x - y),
                        Op::Add => Ok(x + y),
                        _ => panic!("unexpected op"), // program error
                    }
                }
                e @ Err(_) => e,
            };
        }

        self.op = next_op;
    }
}
