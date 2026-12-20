// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Gallery of all widgets
//!
//! This is a test-bed to demonstrate most toolkit functionality
//! (excepting custom graphics).

extern crate chrono;

use chrono::Datelike;
use kas::collection;
use kas::config::{ConfigMsg, ThemeConfigMsg};
use kas::dir::{Down, Right};
use kas::image::Svg;
use kas::prelude::*;
use kas::theme::{MarginStyle, TextClass};
use kas::widgets::edit::{AutoEditGuard, Editor, highlight::SyntectHighlighter};
use kas::widgets::{column, *};
use kas::window::Popup;
use kas_widgets::edit::AutoInstantParseGuard;
use std::num::ParseIntError;
use std::ops::Range;
use std::rc::Rc;
use std::str::FromStr;
use thiserror::Error;

#[derive(Debug, Default)]
struct AppData {
    disabled: bool,
}

fn widgets() -> Page<AppData> {
    use kas::text::fonts::FontWeight;
    use kas::widgets::dialog::{TextEdit, TextEditResult};
    use kas::widgets::edit::highlight::{Highlighter, Token};

    // A real app might use async loading of resources here (Svg permits loading
    // from a data slice; DrawShared allows allocation from data slice).
    let svg_light = include_bytes!("../res/contrast-2-line.svg");
    let svg_dark = include_bytes!("../res/contrast-2-fill.svg");
    const SVG_WARNING: &[u8] = include_bytes!("../res/error-warning-line.svg");
    let img_rustacean = match Svg::new_path("res/rustacean-flat-happy.svg") {
        Ok(svg) => svg,
        Err(e) => {
            println!("Failed to load res/rustacean-flat-happy.svg: {e}");
            Svg::new(SVG_WARNING).unwrap()
        }
    };

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    #[impl_default(Entry::One)]
    enum Entry {
        One,
        Two,
        Three,
    }
    let entries = [
        ("&One", Entry::One),
        ("T&wo", Entry::Two),
        ("Th&ree", Entry::Three),
    ];

    #[allow(unused)]
    #[derive(Clone, Debug)]
    enum Item {
        Button,
        Check(bool),
        Combo(Entry),
        Radio(u32),
        Edit(Rc<String>),
        Slider(i32),
        SpinBox(i32),
        Text(Rc<String>),
    }

    impl_scope! {
        #[derive(Debug)]
        #[impl_default]
        struct Data {
            check: bool = true,
            radio: u32 = 1,
            value: i32 = 5,
            entry: Entry,
            ratio: f32 = 0.0,
            text: Rc<String>,
        }
    }
    let data = Data {
        text: Rc::new("Use button to edit →".to_string()),
        ..Default::default()
    };

    struct MagicGuard;
    impl AutoEditGuard for MagicGuard {
        fn activate(&mut self, edit: &mut Editor, cx: &mut EventCx) -> IsUsed {
            cx.push(Item::Edit(edit.clone_text()));
            Used
        }

        fn edit(&mut self, edit: &mut Editor, cx: &mut EventCx) {
            // 7a is the colour of *magic*!
            if edit.as_str().len() % (7 + 1) == 0 {
                edit.set_error(cx, Some("Invalid length: is a multiple of (7 + 1)!".into()));
            }
        }
    }
    struct MagicHighlighter;
    impl Highlighter for MagicHighlighter {
        type Error = std::convert::Infallible;
        type State = ();

        fn new_state(&self) -> Self::State {
            ()
        }

        fn highlight_line(
            &self,
            _: &mut Self::State,
            line: &str,
            mut push_token: impl FnMut(usize, Token),
        ) -> Result<(), Self::Error> {
            let mut i = 0;
            for (j, _) in line
                .char_indices()
                .chain(std::iter::once((line.len(), '\0')))
            {
                if j > 0 && j % 8 == 0 {
                    push_token(i, Token::default().with_weight(FontWeight::BOLD));
                    push_token(j, Token::default());
                }
                i = j;
            }
            Ok(())
        }
    }

    #[derive(Clone, Debug)]
    struct MsgEdit;

    let popup_edit_box = impl_anon! {
        #[widget]
        #[layout(row! [self.text, Button::label_msg("&Edit", MsgEdit)])]
        struct {
            core: widget_core!(),
            #[widget] text: Text<Data> = format_text!(data: &Data, "{}", &data.text),
            #[widget(&())] popup: Popup<TextEdit> = Popup::new(TextEdit::new("", true), Direction::Down),
        }
        impl Events for Self {
            type Data = Data;

            fn handle_messages(&mut self, cx: &mut EventCx, data: &Data) {
                if let Some(MsgEdit) = cx.try_pop() {
                    self.popup.inner.edit(cx, |edit, cx| {
                        edit.clear(cx);
                        edit.set_text(cx, data.text.clone());
                    });
                    // let ed = TextEdit::new(text, true);
                    // cx.add_window::<()>(ed.into_window("Edit text"));
                    // TODO: cx.add_modal(..)
                    self.popup.open(cx, &(), self.id(), true);
                } else if let Some(result) = cx.try_pop() {
                    match result {
                        TextEditResult::Cancel => (),
                        TextEditResult::Ok(text) => {
                            // Translate from TextEdit's output
                            cx.push(Item::Text(text));
                        }
                    }
                    self.popup.close(cx);
                }
            }
        }
    };

    let text = "Example text in multiple languages.
مثال على نص بلغات متعددة.
Пример текста на нескольких языках.
טקסט לדוגמא במספר שפות.";

    let widgets = grid! {
        row!["ScrollLabel", ScrollLabel::new(text).map_any()],
        row![
            "TextInput",
            TextInput::new(MagicGuard)
                .with_highlighter(MagicHighlighter)
                .with_text("length must not be a multiple of 8!")
                .map_any(),
        ],
        row![
            "Button",
            Button::label("&Press me").with(|cx, _| cx.push(Item::Button)).map_any()
        ],
        row![
            "Button row",
            row![
                Button::new_msg(
                    Svg::new(svg_light)
                        .unwrap()
                        .with_margin_style(MarginStyle::Tiny)
                        .with_label(Right, "lig&ht"),
                    ConfigMsg::Theme(ThemeConfigMsg::SwitchScheme("light".to_string()))
                )
                .with_background("#B38DF9".parse().unwrap()),
                Button::new_msg(
                    Svg::new(svg_light)
                        .unwrap()
                        .with_margin_style(MarginStyle::Tiny)
                        .with_label(Right, "&blue"),
                    ConfigMsg::Theme(ThemeConfigMsg::SwitchScheme("blue".to_string()))
                )
                .with_background("#7CDAFF".parse().unwrap()),
                Button::new_msg(
                    Svg::new(svg_dark)
                        .unwrap()
                        .with_margin_style(MarginStyle::Tiny)
                        .with_label(Right, "dar&k"),
                    ConfigMsg::Theme(ThemeConfigMsg::SwitchScheme("dark".to_string()))
                )
                .with_background("#E77346".parse().unwrap()),
            ]
            .map_any(),
        ],
        row!["FontIcon", row![FontIcon::new("🌍"), FontIcon::new("👋"), FontIcon::new("🌔")].map_any()],
        row![
            "CheckButton",
            CheckButton::new_msg("&Check me", |_, data: &Data| data.check, Item::Check)
        ],
        row![
            "RadioButton",
            RadioButton::new_msg(
                "radio button &1",
                |_, data: &Data| data.radio == 1,
                || Item::Radio(1)
            ),
        ],
        row![
            "RadioButton",
            RadioButton::new_msg(
                "radio button &2",
                |_, data: &Data| data.radio == 2,
                || Item::Radio(2)
            ),
        ],
        row![
            "ComboBox",
            ComboBox::new(entries, |_, data: &Data| data.entry).with_msg(|m| Item::Combo(m))
        ],
        row![
            "SpinBox",
            SpinBox::new_msg(0..=10, |_, data: &Data| data.value, Item::SpinBox)
        ],
        row![
            "Slider",
            Slider::right(0..=10, |_, data: &Data| data.value).with_msg(Item::Slider)
        ],
        row![
            "ScrollBar",
            ScrollBar::right().with_limits(100, 20).map_any()
        ],
        row![
            "ProgressBar",
            ProgressBar::right(|_, data: &Data| data.ratio)
        ],
        row!["Separator", Separator::new()],
        row![
            "SVG",
            img_rustacean
                .with_logical_size((300.0, 200.0))
                .with_stretch(Stretch::High)
                .map_any()
        ],
        row!["Child window", popup_edit_box],
    };

    let ui = widgets
        .with_state(data)
        .on_message(|_, data, ScrollBarMsg(value)| {
            println!("ScrollBarMsg({value})");
            data.ratio = value as f32 / 100.0;
        })
        .on_message(|_, data, item| {
            println!("Message: {item:?}");
            match item {
                Item::Check(v) => data.check = v,
                Item::Radio(radio) => data.radio = radio,
                Item::Combo(m) => data.entry = m,
                Item::SpinBox(value) | Item::Slider(value) => {
                    data.value = value;
                }
                Item::Text(text) => data.text = text,
                _ => (),
            }
        })
        .on_message(|cx, _, msg| {
            println!("Message: {msg:?}");
            cx.change_config(msg);
        });

    let ui = adapt::AdaptEvents::new(ui)
        .on_update(|cx, _, data: &AppData| cx.set_disabled(data.disabled));

    Page::new(ScrollRegion::new_clip(ui))
}

fn editor() -> Page<AppData> {
    use kas::text::Markdown;

    #[derive(Clone, Debug)]
    struct MsgDirection;

    #[derive(Clone, Debug)]
    struct SetLabelId(Id);

    #[derive(Clone, Debug)]
    struct UpdateContents(String);

    impl_scope! {
        #[derive(Debug)]
        #[impl_default]
        struct Data {
            dir: Direction = Direction::Up,
            disabled: bool,
            label_id: Id,
        }
    }

    const DOC: &'static str = r"# Formatted text editing

Demonstration of *as-you-type* formatting from **Markdown**.

1. Edit below
2. View the ~~result~~ _result_
3. In case of error, be informed

### Not all Markdown supported
```
> Block quotations

<h3>HTML</h3>

-----------------
```
";

    let ui = float![
        Button::label_msg("↻", MsgDirection)
            .with_hidden_label("rotate")
            .map_any()
            .pack(AlignHints::TOP_RIGHT),
        Splitter::new(collection![
            MultiPartEditor::new(DOC)
                .with_highlighter(SyntectHighlighter::new_by_name("Markdown"))
                .after_edit(|cx, editor| {
                    cx.push(UpdateContents(editor.text_to_string()));
                })
                .map_any(),
            ScrollLabel::new(Markdown::new(DOC).unwrap())
                .on_configure(|cx, label| {
                    cx.send(label.id(), SetLabelId(label.id()));
                })
                .on_message(|cx, label, text| {
                    label.set_text(cx, text);
                })
                .map_any()
        ])
        .on_update(|cx, list, data: &Data| {
            list.set_direction(cx, data.dir);
            cx.set_disabled(data.disabled);
        }),
    ];

    let ui = ui
        .with_state(Data::default())
        .on_update(|_, _, data, app_data: &AppData| data.disabled = app_data.disabled)
        .on_message(|_, data, MsgDirection| {
            data.dir = match data.dir {
                Direction::Up => Direction::Right,
                _ => Direction::Up,
            };
        })
        .on_message(|cx, data, UpdateContents(text)| match Markdown::new(text) {
            Ok(text) => cx.send(data.label_id.clone(), text),
            Err(err) => {
                let msg = format!("{err}");
                if let Ok(text) = Markdown::new(msg) {
                    cx.send(data.label_id.clone(), text);
                }
            }
        })
        .on_message(|_, data, SetLabelId(id)| data.label_id = id);

    Page::new(ui)
}

fn filter_list() -> Page<AppData> {
    use kas::view::clerk::{Clerk, GeneratorChanges, KeyedGenerator, Len};
    use kas::view::{ListView, SelectionMode, SelectionMsg, driver};

    const MONTHS: &[&str] = &[
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];

    let now = chrono::Local::now();
    let years = 0..now.year() as u32; // range of complete years
    let end_month = now.month() as u8; // month after current month of final (incomplete) year

    #[derive(Debug)]
    struct Data {
        mode: SelectionMode,
    }
    let data = Data {
        mode: SelectionMode::None,
    };

    #[derive(Debug)]
    struct FilterUpdate(MonthYearFilter);

    struct FilteredRange {
        start: u32,
        end: u32,
        tail: u32,
        denom: u32,
    }

    impl FilteredRange {
        fn new(Range { start, end }: Range<u32>) -> Self {
            Self {
                start,
                end,
                tail: 0,
                denom: 1,
            }
        }

        fn len(&self) -> usize {
            (self.end - self.start).cast()
        }

        fn get(&self, index: usize) -> usize {
            debug_assert!(index <= self.len(), "FilteredRange::get({index})");
            usize::conv(self.denom) * (usize::conv(self.start) + index) + usize::conv(self.tail)
        }

        fn end_year(&self) -> u32 {
            self.end * self.denom + self.tail
        }
    }

    impl_scope! {
        #[derive(Debug, Clone, PartialEq, Eq)]
        #[impl_default]
        struct MonthYearFilter {
            text: String,
            month_end: usize,
            year_tail: u32,
            year_denom: u32 = 1,
        }
    }

    impl MonthYearFilter {
        fn matches_month(&self, item: &str) -> bool {
            item.to_string()
                .to_uppercase()
                .contains(&self.text[..self.month_end])
        }

        fn years_filtered(&self, Range { start, end }: Range<u32>) -> FilteredRange {
            let (tail, denom) = (self.year_tail, self.year_denom);
            let (mut start1, mut end1) = (start / denom, end / denom);
            if start > tail {
                start1 += 1;
            }
            if end1 * denom + tail < end {
                end1 += 1
            }
            let (start, end) = (start1, end1);
            FilteredRange {
                start,
                end,
                tail,
                denom,
            }
        }
    }

    #[derive(Error, Debug)]
    pub enum ParseMonthYearFilterError {
        #[error("bad separator (expected space)")]
        BadSeparator,
        #[error(transparent)]
        ParseIntError(#[from] ParseIntError),
    }

    impl FromStr for MonthYearFilter {
        type Err = ParseMonthYearFilterError;

        fn from_str(s: &str) -> Result<Self, Self::Err> {
            let mut filter = MonthYearFilter {
                text: s.to_uppercase(),
                month_end: s.len(),
                year_tail: 0,
                year_denom: 1,
            };
            if let Some(i) = filter.text.find(|c: char| c.is_digit(10)) {
                if i == 0 {
                    filter.month_end = 0;
                } else {
                    if filter.text.as_bytes()[i - 1] != b' ' {
                        return Err(ParseMonthYearFilterError::BadSeparator);
                    }
                    filter.month_end = i - 1;
                }

                let text = filter.text.split_at(i).1;
                filter.year_tail = text.parse()?;
                filter.year_denom = 10u32.pow((filter.text.len() - i).cast());
            }

            Ok(filter)
        }
    }

    struct Generator {
        months: Vec<u8>,
        end: usize,
        years: Range<u32>,
        filtered_years: FilteredRange,
        end_month: u8,
        filter: MonthYearFilter,
    }

    impl Generator {
        fn text(&self, key: usize) -> String {
            let year = key / 12;
            let month = key % 12;
            format!("{} {year}", &MONTHS[month])
        }
    }

    impl Clerk<usize> for Generator {
        type Data = MonthYearFilter;
        type Item = String;

        fn len(&self, _: &Self::Data, _: usize) -> Len<usize> {
            Len::Known(self.end)
        }
    }

    impl KeyedGenerator<usize> for Generator {
        type Key = usize;

        fn update(&mut self, filter: &Self::Data) -> GeneratorChanges<usize> {
            if self.filter == *filter && self.end != usize::MAX {
                return GeneratorChanges::None;
            }
            self.filter = filter.clone();

            self.filtered_years = filter.years_filtered(self.years.clone());

            let mut months = Vec::with_capacity(12);
            months.extend(
                MONTHS
                    .iter()
                    .enumerate()
                    .filter_map(|(i, month)| filter.matches_month(month).then_some(i as u8)),
            );

            let end_month_filtered = if self.filtered_years.end_year() == self.years.end {
                months.iter().filter(|i| **i < self.end_month).count()
            } else {
                0
            };

            self.end = self.filtered_years.len() * months.len() + end_month_filtered;
            self.months = months;

            GeneratorChanges::Any
        }

        fn key(&self, _: &Self::Data, index: usize) -> Option<usize> {
            if index >= self.end {
                return None;
            }

            let i = self.end - index - 1;
            let m = self.months.len(); // number of months (filtered)
            let year = self.filtered_years.get(i / m);
            let month = self.months[i % m] as usize;
            Some(year * 12 + month)
        }

        #[inline]
        fn generate(&self, _: &Self::Data, key: &Self::Key) -> Self::Item {
            self.text(*key)
        }
    }

    let clerk = Generator {
        months: Vec::new(),
        end: usize::MAX,
        years: years.clone(),
        filtered_years: FilteredRange::new(years),
        end_month,
        filter: MonthYearFilter::default(),
    };

    let list_view = impl_anon! {
        #[widget]
        #[layout(column! [self.filter_field, self.list])]
        struct {
            core: widget_core!(),
            filter: MonthYearFilter,
            #[widget(&())] filter_field: TextInput<AutoInstantParseGuard<MonthYearFilter>> =
                TextInput::auto_instant_parser(FilterUpdate),
            #[widget(&self.filter)] list: ScrollRegion<ListView<Generator, driver::View, Down>>
                =
                ScrollRegion::new_viewport(ListView::new(clerk, driver::View).with_num_visible(24)),
        }

        impl Layout for Self {}

        impl Events for Self {
            type Data = Data;

            fn update(&mut self, cx: &mut ConfigCx, data: &Data) {
                self.list.inner_mut().set_selection_mode(cx, data.mode);
            }

            fn handle_messages(&mut self, cx: &mut EventCx, data: &Data) {
                if let Some(FilterUpdate(filter)) = cx.try_pop() {
                    self.filter = filter;
                    cx.update(self.as_node(data));
                } else if let Some(SelectionMsg::Select(key)) = cx.try_pop() {
                    println!("Selected: {}", &self.list.inner().clerk().text(key))
                }
            }
        }
    };

    let sel_buttons = row![
        "Selection:",
        RadioButton::new_value("&n&one", SelectionMode::None),
        RadioButton::new_value("s&ingle", SelectionMode::Single),
        RadioButton::new_value("&multiple", SelectionMode::Multiple),
    ];
    let ui = column![sel_buttons.map(|data: &Data| &data.mode), list_view,];
    let ui = ui
        .with_state(data)
        .on_message(|_, data, mode| data.mode = mode);
    let ui = adapt::AdaptEvents::new(ui)
        .on_update(|cx, _, data: &AppData| cx.set_disabled(data.disabled));
    Page::new(ui)
}

fn canvas() -> Page<AppData> {
    use kas::geom::Vec2;
    use kas::image::{Canvas, CanvasProgram, tiny_skia::*};
    use std::time::Instant;

    #[derive(Debug)]
    struct Program(Instant);
    impl CanvasProgram for Program {
        fn draw(&self, pixmap: &mut Pixmap) {
            let size = (200.0, 200.0);
            let scale = Transform::from_scale(
                f32::conv(pixmap.width()) / size.0,
                f32::conv(pixmap.height()) / size.1,
            );

            let paint = Paint {
                shader: LinearGradient::new(
                    Point::from_xy(0.0, 0.0),
                    Point::from_xy(size.0, size.1),
                    vec![
                        GradientStop::new(0.0, Color::BLACK),
                        GradientStop::new(1.0, Color::from_rgba8(0, 255, 200, 255)),
                    ],
                    SpreadMode::Pad,
                    Transform::identity(),
                )
                .unwrap(),
                ..Default::default()
            };

            let p = Vec2(110.0, 90.0);
            let t = self.0.elapsed().as_secs_f32();
            let c = t.cos();
            let s = t.sin();

            let mut vv = [
                Vec2(-90.0, -40.0),
                Vec2(-50.0, -30.0),
                Vec2(-30.0, 20.0),
                Vec2(-30.0, -5.0),
                Vec2(-10.0, -30.0),
                Vec2(-50.0, -50.0),
            ];
            for v in &mut vv {
                *v = p + Vec2(c * v.0 - s * v.1, s * v.0 + c * v.1);
            }

            let mut path = PathBuilder::new();
            path.push_circle(p.0 + 10.0, p.1, 100.0);
            path.push_circle(p.0, p.1, 50.0);
            let path = path.finish().unwrap();
            pixmap.fill_path(&path, &paint, FillRule::EvenOdd, scale, None);

            let path = PathBuilder::from_circle(30.0, 180.0, 20.0).unwrap();
            pixmap.fill_path(&path, &paint, FillRule::Winding, scale, None);

            let mut paint = Paint::default();
            paint.set_color_rgba8(230, 90, 50, 255);
            let mut path = PathBuilder::new();
            path.move_to(vv[0].0, vv[0].1);
            path.quad_to(vv[1].0, vv[1].1, vv[2].0, vv[2].1);
            path.quad_to(vv[3].0, vv[3].1, vv[4].0, vv[4].1);
            path.quad_to(vv[5].0, vv[5].1, vv[0].0, vv[0].1);
            let path = path.finish().unwrap();
            pixmap.fill_path(&path, &paint, FillRule::Winding, scale, None);
        }

        fn need_redraw(&mut self) -> bool {
            // Set false to disable animation
            true
        }
    }

    let ui = column![
        Label::new(
            "Animated canvas demo (CPU-rendered, async). Note: scheduling is broken on X11."
        )
        .with_class(TextClass::Standard),
        Canvas::new(Program(Instant::now())),
    ];
    Page::new(ui.map_any())
}

fn config() -> Page<AppData> {
    let desc = kas::text::Markdown::new(
        "\
Event configuration editor
================

Updated items should have immediate effect.

To persist configuration set `KAS_CONFIG`:
```
export KAS_CONFIG=config.toml
cargo run --example gallery --features toml
```
",
    )
    .unwrap();

    let ui = column![
        ScrollLabel::new(desc).with_class(TextClass::Small),
        Separator::new(),
        ScrollRegion::new_clip(EventConfig::new())
    ];
    Page::new(
        ui.map_any()
            .on_update(|cx, _, data: &AppData| cx.set_disabled(data.disabled)),
    )
}

fn main() -> kas::runner::Result<()> {
    env_logger::init();

    let mut runner = kas::runner::Runner::new(())?;

    // TODO: use as logo of tab
    // let img_gallery = Svg::new(include_bytes!("../res/gallery-line.svg"));

    #[derive(Clone, Debug)]
    enum Menu {
        Theme(&'static str),
        Colour(String),
        Disabled(bool),
        Quit,
    }

    let menubar = menu::MenuBar::<AppData, Right>::builder()
        .menu("&App", |menu| {
            menu.entry("&Quit", Menu::Quit);
        })
        .menu("&Theme", |menu| {
            #[allow(unused)]
            let menu = menu.entry("&Simple", Menu::Theme("simple"));
            #[cfg(feature = "wgpu")]
            {
                menu.entry("&Flat", Menu::Theme("flat"))
                    .entry("S&haded", Menu::Theme("shaded"));
            }
        })
        .menu("&Style", |menu| {
            menu.submenu("&Colours", |mut menu| {
                for (name, _) in runner.config().theme.iter_schemes() {
                    let mut title = String::with_capacity(name.len() + 1);
                    match name {
                        "dark" => title.push_str("Dar&k"),
                        name => {
                            let mut iter = name.char_indices();
                            if let Some((_, c)) = iter.next() {
                                title.push('&');
                                for c in c.to_uppercase() {
                                    title.push(c);
                                }
                                if let Some((i, _)) = iter.next() {
                                    title.push_str(&name[i..]);
                                }
                            }
                        }
                    }
                    menu.push_entry(title, Menu::Colour(name.to_string()));
                }
            })
            .separator()
            .toggle(
                "&Disabled",
                |_, data| data.disabled,
                |state| Menu::Disabled(state),
            );
        })
        .build();

    let ui = column![
        menubar,
        Separator::new(),
        TabStack::from([
            ("&Widgets", widgets()), //TODO: use img_gallery as logo
            ("Te&xt editor", editor()),
            ("&List", filter_list()),
            ("Can&vas", canvas()),
            ("Confi&g", config()),
        ])
        .with(|cx, _, _, title| cx.top_window().set_title(format!("Gallery — {}", title))),
    ];

    let ui = ui
        .with_state(AppData::default())
        .on_message(|cx, state, msg| match msg {
            Menu::Theme(name) => {
                println!("Theme: {name:?}");
                cx.with_config(|config| config.update_theme(|theme| theme.switch_theme(name)));
            }
            Menu::Colour(name) => {
                println!("Colour scheme: {name:?}");
                cx.with_config(|config| config.update_theme(|theme| theme.switch_scheme(name)));
            }
            Menu::Disabled(disabled) => {
                state.disabled = disabled;
            }
            Menu::Quit => {
                cx.exit();
            }
        });

    runner.add(ui, "Gallery — Widgets", Properties::dialog_defaults());

    let mut theme = kas::theme::MultiTheme::new();
    theme.add("simple", kas::theme::SimpleTheme::default());
    #[cfg(feature = "wgpu")]
    {
        let index = theme.add("flat", kas::theme::FlatTheme::default());
        theme.add("shaded", kas_wgpu::ShadedTheme::default());
        theme.set_active(index);
    }
    runner.run_with(theme)
}
